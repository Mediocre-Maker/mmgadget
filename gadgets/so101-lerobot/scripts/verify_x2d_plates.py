#!/usr/bin/env python3
"""Programmatic verifier for SO-101 Bambu Lab X2D + AMS plated 3MF deliverables.

Independently parses all 6 generated `.3mf` OPC/ZIP archives and 5 preview PNGs,
verifying:
  1. 3MF OPC/ZIP & XML schema structure (Core 1.2.3 + Production Extension)
  2. Lossless mesh integrity against all 20 vendored binary STLs (vertex count,
     triangle count, volume, surface area, and outward triangle normal alignment)
  3. Bed adhesion (`|min_z| <= 1e-4 mm`) after applying full 3MF transforms
  4. Zero 2D/3D collisions and `>= 5.0 mm` true 2D silhouette XY clearance
  5. Strict containment inside X2D dual-nozzle safe envelope (`235.5 x 256.0 x 256.0 mm`)
     with `>= 5.0 mm` outer bed margins
  6. Bambu Studio `Metadata/model_settings.config` multi-plate metadata, AMS slot
     assignments (1/2), `SO-ARM101_camera_wrist_mount` 40% infill + Tree support
     override, consistent 307.2 mm grid transforms, and zero brittle preset hashes
  7. Preview PNG header/dimension integrity and optional `mmcad inspect` validation

License: MIT
"""

from __future__ import annotations

import argparse
import json
import math
import pathlib
import struct
import subprocess
import sys
import xml.etree.ElementTree as ET
import zipfile
from typing import Any, Dict, List, Optional, Sequence, Tuple

import numpy as np

# Reuse geometry/spec constants from sibling generator module
SCRIPT_DIR = pathlib.Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

from generate_x2d_plates import (  # noqa: E402
    BAMBU_PLATE_STRIDE_MM,
    BED_DEPTH_MM,
    BED_HEIGHT_MM,
    BED_WIDTH_MM,
    COMBINED_FILENAME,
    MIN_INTER_PART_CLEARANCE_MM,
    MIN_OUTER_MARGIN_MM,
    PART_ORIENTATIONS,
    PLATES_SPEC,
    X2D_CENTERED_X_MAX,
    X2D_CENTERED_X_MIN,
    X2D_SAFE_DEPTH_MM,
    X2D_SAFE_HEIGHT_MM,
    X2D_SAFE_WIDTH_MM,
    IndexedMesh,
    exact_2d_silhouette_distance,
    load_binary_stl_indexed,
    parse_3mf_transform,
    plate_grid_origin,
)

FORBIDDEN_PRESET_KEYS = (
    "setting_id",
    "print_settings_id",
    "printer_settings_id",
    "filament_settings_id",
)

MIN_Z_TOL_MM = 1e-4
NORMAL_DOT_MIN = 0.9999
VOL_REL_TOL = 1e-4
AREA_REL_TOL = 1e-4


def _local_tag(tag: str) -> str:
    return tag.rsplit("}", 1)[-1] if "}" in tag else tag


def _attr_ci(elem: ET.Element, name: str) -> Optional[str]:
    for k, v in elem.attrib.items():
        if _local_tag(k).lower() == name.lower():
            return v
    return None


def _parse_model_objects(xml_bytes: bytes) -> Tuple[str, Dict[str, Dict[str, Any]], List[Dict[str, Any]]]:
    """Parse a 3MF .model XML into (unit, objects_by_id, build_items)."""
    root = ET.fromstring(xml_bytes)
    if _local_tag(root.tag) != "model":
        raise ValueError(f"Expected <model> root, got <{root.tag}>")
    unit = _attr_ci(root, "unit") or "millimeter"

    objects: Dict[str, Dict[str, Any]] = {}
    build_items: List[Dict[str, Any]] = []

    for child in root:
        ctag = _local_tag(child.tag)
        if ctag == "resources":
            for obj in child:
                if _local_tag(obj.tag) != "object":
                    continue
                oid = _attr_ci(obj, "id")
                if not oid:
                    raise ValueError("<object> missing id")
                name = _attr_ci(obj, "name") or ""
                uuid_val = _attr_ci(obj, "uuid")
                verts: List[Tuple[float, float, float]] = []
                tris: List[Tuple[int, int, int]] = []
                components: List[Dict[str, Any]] = []
                for sub in obj:
                    stag = _local_tag(sub.tag)
                    if stag == "mesh":
                        for msub in sub:
                            mtag = _local_tag(msub.tag)
                            if mtag == "vertices":
                                for v in msub:
                                    if _local_tag(v.tag) == "vertex":
                                        verts.append(
                                            (float(v.attrib["x"]), float(v.attrib["y"]), float(v.attrib["z"]))
                                        )
                            elif mtag == "triangles":
                                for t in msub:
                                    if _local_tag(t.tag) == "triangle":
                                        tris.append(
                                            (int(t.attrib["v1"]), int(t.attrib["v2"]), int(t.attrib["v3"]))
                                        )
                    elif stag == "components":
                        for comp in sub:
                            if _local_tag(comp.tag) == "component":
                                components.append(
                                    {
                                        "objectid": _attr_ci(comp, "objectid"),
                                        "path": _attr_ci(comp, "path"),
                                        "uuid": _attr_ci(comp, "uuid"),
                                        "transform": _attr_ci(comp, "transform") or "1 0 0 0 1 0 0 0 1 0 0 0",
                                    }
                                )
                objects[oid] = {
                    "id": oid,
                    "name": name,
                    "uuid": uuid_val,
                    "vertices": np.array(verts, dtype=np.float64) if verts else np.zeros((0, 3), dtype=np.float64),
                    "triangles": np.array(tris, dtype=np.int32) if tris else np.zeros((0, 3), dtype=np.int32),
                    "components": components,
                }
        elif ctag == "build":
            for item in child:
                if _local_tag(item.tag) == "item":
                    build_items.append(
                        {
                            "objectid": _attr_ci(item, "objectid"),
                            "uuid": _attr_ci(item, "uuid"),
                            "transform": _attr_ci(item, "transform") or "1 0 0 0 1 0 0 0 1 0 0 0",
                            "printable": _attr_ci(item, "printable"),
                        }
                    )

    return unit, objects, build_items


def _parse_model_settings(xml_bytes: bytes) -> Dict[str, Any]:
    """Parse Metadata/model_settings.config XML into structured dicts."""
    root = ET.fromstring(xml_bytes)
    if _local_tag(root.tag) != "config":
        raise ValueError(f"model_settings.config root expected <config>, got <{root.tag}>")

    objects: Dict[str, Dict[str, Any]] = {}
    plates: List[Dict[str, Any]] = []
    assemble: Dict[str, str] = {}

    for child in root:
        tag = _local_tag(child.tag)
        if tag == "object":
            oid = child.attrib["id"]
            meta: Dict[str, str] = {}
            parts: List[Dict[str, Any]] = []
            for sub in child:
                stag = _local_tag(sub.tag)
                if stag == "metadata":
                    meta[sub.attrib["key"]] = sub.attrib["value"]
                elif stag == "part":
                    pmeta = {
                        m.attrib["key"]: m.attrib["value"]
                        for m in sub
                        if _local_tag(m.tag) == "metadata"
                    }
                    parts.append(
                        {
                            "id": sub.attrib.get("id"),
                            "subtype": sub.attrib.get("subtype"),
                            "metadata": pmeta,
                        }
                    )
            objects[oid] = {"metadata": meta, "parts": parts}
        elif tag == "plate":
            pmeta: Dict[str, str] = {}
            instances: List[Dict[str, str]] = []
            for sub in child:
                stag = _local_tag(sub.tag)
                if stag == "metadata":
                    pmeta[sub.attrib["key"]] = sub.attrib["value"]
                elif stag == "model_instance":
                    imeta = {
                        m.attrib["key"]: m.attrib["value"]
                        for m in sub
                        if _local_tag(m.tag) == "metadata"
                    }
                    instances.append(imeta)
            plates.append({"metadata": pmeta, "instances": instances})
        elif tag == "assemble":
            for sub in child:
                if _local_tag(sub.tag) == "assemble_item":
                    assemble[sub.attrib["object_id"]] = sub.attrib["transform"]

    return {"objects": objects, "plates": plates, "assemble": assemble}


def _check_mesh_lossless(
    src: IndexedMesh,
    verts_local: np.ndarray,
    tris: np.ndarray,
    R: np.ndarray,
    t: np.ndarray,
    label: str,
    violations: List[str],
) -> Tuple[np.ndarray, Dict[str, Any]]:
    """Verify lossless vertex/triangle counts, orthonormal R, volume/area, and outward normals."""
    if len(verts_local) != len(src.vertices):
        violations.append(
            f"{label}: vertex count mismatch (3mf={len(verts_local)}, stl={len(src.vertices)})"
        )
    if len(tris) != len(src.triangles):
        violations.append(
            f"{label}: triangle count mismatch (3mf={len(tris)}, stl={len(src.triangles)})"
        )

    # Check proper orthonormal rotation (det == +1)
    ortho_err = float(np.max(np.abs(R.T @ R - np.eye(3))))
    det_val = float(np.linalg.det(R))
    if ortho_err > 1e-5 or abs(det_val - 1.0) > 1e-5:
        violations.append(
            f"{label}: rotation not proper orthonormal (ortho_err={ortho_err:.2e}, det={det_val:.6f})"
        )

    v_world = verts_local @ R.T + t
    v0, v1, v2 = v_world[tris[:, 0]], v_world[tris[:, 1]], v_world[tris[:, 2]]
    cross = np.cross(v1 - v0, v2 - v0)
    area = float(0.5 * np.linalg.norm(cross, axis=1).sum())
    vol = float(np.einsum("ij,ij->i", v0, cross).sum() / 6.0)

    vol_rel = abs(vol - src.volume_mm3) / max(abs(src.volume_mm3), 1e-6)
    area_rel = abs(area - src.area_mm2) / max(abs(src.area_mm2), 1e-6)
    if vol_rel > VOL_REL_TOL:
        violations.append(
            f"{label}: volume drift {vol_rel:.3e} (3mf={vol:.4f}, stl={src.volume_mm3:.4f})"
        )
    if area_rel > AREA_REL_TOL:
        violations.append(
            f"{label}: surface area drift {area_rel:.3e} (3mf={area:.4f}, stl={src.area_mm2:.4f})"
        )

    # Check outward triangle normal alignment on every non-degenerate triangle
    min_dot = 1.0
    if len(tris) == len(src.triangles):
        sv0 = src.vertices[src.triangles[:, 0]]
        sv1 = src.vertices[src.triangles[:, 1]]
        sv2 = src.vertices[src.triangles[:, 2]]
        scross = np.cross(sv1 - sv0, sv2 - sv0)
        snlen = np.linalg.norm(scross, axis=1)
        cnlen = np.linalg.norm(cross, axis=1)
        valid = (snlen > 1e-9) & (cnlen > 1e-9)
        if np.any(valid):
            sn_rot = (scross[valid] / snlen[valid, None]) @ R.T
            cn = cross[valid] / cnlen[valid, None]
            dots = np.einsum("ij,ij->i", sn_rot, cn)
            min_dot = float(np.min(dots))
            if min_dot < NORMAL_DOT_MIN:
                violations.append(
                    f"{label}: outward normal dot product {min_dot:.6f} < {NORMAL_DOT_MIN}"
                )

    info = {
        "vertices": int(len(verts_local)),
        "triangles": int(len(tris)),
        "volume_mm3": round(vol, 4),
        "area_mm2": round(area, 4),
        "min_normal_dot": round(min_dot, 6),
        "det_r": round(det_val, 6),
    }
    return v_world, info


def _check_no_brittle_presets(zf: zipfile.ZipFile, filename: str, violations: List[str]) -> None:
    for info in zf.infolist():
        if info.filename.endswith((".config", ".xml", ".model", ".json")):
            text = zf.read(info.filename).decode("utf-8", errors="replace")
            for bad_key in FORBIDDEN_PRESET_KEYS:
                if bad_key in text:
                    violations.append(
                        f"{filename}:{info.filename}: contains forbidden brittle preset key '{bad_key}'"
                    )


def _verify_png(path: pathlib.Path, violations: List[str]) -> Dict[str, Any]:
    if not path.is_file():
        violations.append(f"Missing preview PNG: {path.name}")
        return {"exists": False}
    data = path.read_bytes()
    if len(data) < 24 or data[:8] != b"\x89PNG\r\n\x1a\n" or data[12:16] != b"IHDR":
        violations.append(f"{path.name}: invalid PNG signature or IHDR header")
        return {"exists": True, "valid": False, "bytes": len(data)}
    width, height = struct.unpack(">II", data[16:24])
    if width < 1000 or height < 600:
        violations.append(f"{path.name}: resolution too small ({width}x{height})")
    return {"exists": True, "valid": True, "width": width, "height": height, "bytes": len(data)}


def verify_all(
    gadget_dir: pathlib.Path,
    plates_dir: Optional[pathlib.Path] = None,
    mmcad_bin: Optional[pathlib.Path] = None,
    check_previews: bool = True,
) -> Dict[str, Any]:
    pdir = plates_dir if plates_dir is not None else (gadget_dir / "cad" / "plates")
    violations: List[str] = []

    # Load all 20 reference vendored STLs
    src_meshes: Dict[str, IndexedMesh] = {}
    for rel in sorted(PART_ORIENTATIONS.keys()):
        stl_path = gadget_dir / rel
        if not stl_path.is_file():
            violations.append(f"Missing vendored reference STL: {rel}")
            continue
        src_meshes[rel] = load_binary_stl_indexed(stl_path, rel)

    plate_reports: List[Dict[str, Any]] = []
    preview_reports: Dict[str, Any] = {}

    # 1. Verify all 5 individual plate 3MF files
    for spec in PLATES_SPEC:
        fname = spec["filename"]
        fpath = pdir / fname
        p_violations: List[str] = []
        if not fpath.is_file():
            violations.append(f"Missing individual plate 3MF: {fname}")
            continue

        with zipfile.ZipFile(fpath, "r") as zf:
            names = set(zf.namelist())
            for req in ("[Content_Types].xml", "_rels/.rels", "3D/3dmodel.model", "Metadata/model_settings.config"):
                if req not in names:
                    p_violations.append(f"{fname}: missing required ZIP entry '{req}'")
            if p_violations:
                violations.extend(p_violations)
                continue

            # Validate XML well-formedness on OPC parts
            ET.fromstring(zf.read("[Content_Types].xml"))
            ET.fromstring(zf.read("_rels/.rels"))
            _check_no_brittle_presets(zf, fname, p_violations)

            unit, objects, build_items = _parse_model_objects(zf.read("3D/3dmodel.model"))
            if unit != "millimeter":
                p_violations.append(f"{fname}: unit expected 'millimeter', got '{unit}'")

            settings = _parse_model_settings(zf.read("Metadata/model_settings.config"))

            expected_parts = spec["parts"]
            if len(objects) != len(expected_parts) or len(build_items) != len(expected_parts):
                p_violations.append(
                    f"{fname}: expected {len(expected_parts)} objects/items, got {len(objects)}/{len(build_items)}"
                )

            world_meshes: List[Tuple[str, np.ndarray, np.ndarray]] = []
            part_min_zs: List[float] = []
            part_max_zs: List[float] = []
            mesh_checks: List[Dict[str, Any]] = []

            for idx, (entry, item) in enumerate(zip(expected_parts, build_items), start=1):
                rel = entry["rel_path"]
                src = src_meshes[rel]
                oid = item["objectid"]
                obj = objects.get(oid)
                if obj is None:
                    p_violations.append(f"{fname}: build item references unknown objectid '{oid}'")
                    continue
                if obj["name"] != src.stem:
                    p_violations.append(f"{fname}: object {oid} name '{obj['name']}' != '{src.stem}'")

                # Check settings match
                sobj = settings["objects"].get(oid)
                if sobj is None:
                    p_violations.append(f"{fname}: model_settings missing object id='{oid}'")
                else:
                    if sobj["metadata"].get("extruder") != str(spec["ams_slot"]):
                        p_violations.append(
                            f"{fname}: object {oid} extruder '{sobj['metadata'].get('extruder')}' != '{spec['ams_slot']}'"
                        )
                    for ok, ov in entry.get("overrides", {}).items():
                        if sobj["metadata"].get(ok) != ov:
                            p_violations.append(
                                f"{fname}: object {oid} override {ok}='{sobj['metadata'].get(ok)}' != '{ov}'"
                            )
                if settings["assemble"].get(oid) != item["transform"]:
                    p_violations.append(f"{fname}: assemble transform mismatch on object {oid}")

                R, t = parse_3mf_transform(item["transform"])
                v_world, m_info = _check_mesh_lossless(
                    src, obj["vertices"], obj["triangles"], R, t, f"{fname}:{src.filename}", p_violations
                )
                min_z = float(v_world[:, 2].min())
                max_z = float(v_world[:, 2].max())
                if abs(min_z) > MIN_Z_TOL_MM:
                    p_violations.append(f"{fname}:{src.filename}: min_z={min_z:.6f} mm exceeds tol {MIN_Z_TOL_MM}")
                if max_z > X2D_SAFE_HEIGHT_MM + 1e-4:
                    p_violations.append(f"{fname}:{src.filename}: max_z={max_z:.4f} mm exceeds {X2D_SAFE_HEIGHT_MM}")

                part_min_zs.append(min_z)
                part_max_zs.append(max_z)
                world_meshes.append((src.filename, v_world, obj["triangles"]))
                mesh_checks.append(m_info)

            # Pairwise exact 2D silhouette clearance & collision check
            min_clr = float("inf")
            closest_pair = ["", ""]
            collision = False
            for i in range(len(world_meshes)):
                for j in range(i + 1, len(world_meshes)):
                    d, col = exact_2d_silhouette_distance(
                        world_meshes[i][1], world_meshes[i][2], world_meshes[j][1], world_meshes[j][2]
                    )
                    if col:
                        collision = True
                        p_violations.append(
                            f"{fname}: 2D/3D collision between {world_meshes[i][0]} and {world_meshes[j][0]}"
                        )
                    if d < min_clr:
                        min_clr = d
                        closest_pair = [world_meshes[i][0], world_meshes[j][0]]

            if min_clr < MIN_INTER_PART_CLEARANCE_MM - 1e-6:
                p_violations.append(
                    f"{fname}: min XY clearance {min_clr:.4f} mm < {MIN_INTER_PART_CLEARANCE_MM} mm ({closest_pair})"
                )

            all_pts = np.vstack([m[1] for m in world_meshes])
            bmin = all_pts.min(axis=0)
            bmax = all_pts.max(axis=0)
            span = bmax - bmin

            # Check strict containment inside X2D safe bounds with >= 5 mm margin
            c_left = float(bmin[0] - X2D_CENTERED_X_MIN)
            c_right = float(X2D_CENTERED_X_MAX - bmax[0])
            o_left = float(bmin[0])
            o_right = float(X2D_SAFE_WIDTH_MM - bmax[0])
            front = float(bmin[1])
            back = float(X2D_SAFE_DEPTH_MM - bmax[1])

            if c_left < MIN_OUTER_MARGIN_MM - 1e-4 or c_right < MIN_OUTER_MARGIN_MM - 1e-4:
                p_violations.append(
                    f"{fname}: centered X2D X margin below {MIN_OUTER_MARGIN_MM} mm (L={c_left:.2f}, R={c_right:.2f})"
                )
            if span[0] <= 205.0 + 1e-4 and (o_left < MIN_OUTER_MARGIN_MM - 1e-4 or o_right < MIN_OUTER_MARGIN_MM - 1e-4):
                p_violations.append(
                    f"{fname}: 0-origin X2D X margin below {MIN_OUTER_MARGIN_MM} mm (L={o_left:.2f}, R={o_right:.2f})"
                )
            if front < MIN_OUTER_MARGIN_MM - 1e-4 or back < MIN_OUTER_MARGIN_MM - 1e-4:
                p_violations.append(
                    f"{fname}: Y margin below {MIN_OUTER_MARGIN_MM} mm (front={front:.2f}, back={back:.2f})"
                )
            if span[0] > X2D_SAFE_WIDTH_MM - 2 * MIN_OUTER_MARGIN_MM + 1e-4:
                p_violations.append(f"{fname}: X span {span[0]:.2f} exceeds safe span")
            if span[1] > X2D_SAFE_DEPTH_MM - 2 * MIN_OUTER_MARGIN_MM + 1e-4:
                p_violations.append(f"{fname}: Y span {span[1]:.2f} exceeds safe span")

            # Optional mmcad inspect verification on individual plate
            mmcad_info: Optional[Dict[str, Any]] = None
            if mmcad_bin is not None:
                cmd = [
                    str(mmcad_bin),
                    "inspect",
                    str(fpath),
                    "--unit",
                    "mm",
                    "--bed",
                    "235.5x256x256",
                    "--json",
                ]
                proc = subprocess.run(cmd, capture_output=True, text=True)
                if proc.returncode not in (0, 2):
                    p_violations.append(f"{fname}: mmcad inspect error (exit={proc.returncode}): {proc.stderr.strip()}")
                else:
                    mdata = json.loads(proc.stdout)
                    expected_tris = sum(len(src_meshes[e["rel_path"]].triangles) for e in expected_parts)
                    mmcad_info = {
                        "exit_code": proc.returncode,
                        "tris": mdata.get("tris"),
                        "expected_tris": expected_tris,
                        "watertight": mdata.get("watertight"),
                        "manifold": mdata.get("manifold"),
                        "positive_volume": mdata.get("positive_volume"),
                        "size_mm": [round(float(x), 3) for x in mdata.get("size_mm", [])],
                    }
                    if not mdata.get("watertight") or not mdata.get("manifold") or not mdata.get("positive_volume"):
                        p_violations.append(f"{fname}: mmcad inspect failed topology check: {mmcad_info}")
                    if mdata.get("tris") != expected_tris:
                        p_violations.append(
                            f"{fname}: mmcad inspect tris={mdata.get('tris')} != expected {expected_tris}"
                        )

        violations.extend(p_violations)
        min_z_clean = None
        if part_min_zs:
            mz = float(min(part_min_zs))
            min_z_clean = 0.0 if abs(mz) < 1e-9 else round(mz, 6)
        bmin_clean = [0.0 if abs(float(x)) < 1e-9 else round(float(x), 4) for x in bmin]

        plate_reports.append(
            {
                "plate_index": spec["plate_index"],
                "filename": fname,
                "pass": len(p_violations) == 0,
                "part_count": len(world_meshes),
                "ams_slot": spec["ams_slot"],
                "min_z_mm": min_z_clean,
                "max_z_mm": round(float(max(part_max_zs)), 4) if part_max_zs else None,
                "bbox_min_mm": bmin_clean,
                "bbox_max_mm": [round(float(x), 4) for x in bmax],
                "span_mm": [round(float(x), 4) for x in span],
                "margins_centered_x2d_mm": {
                    "left": round(c_left, 4),
                    "right": round(c_right, 4),
                    "front": round(front, 4),
                    "back": round(back, 4),
                },
                "margins_origin_x2d_mm": {
                    "left": round(o_left, 4),
                    "right": round(o_right, 4),
                    "front": round(front, 4),
                    "back": round(back, 4),
                },
                "min_inter_part_xy_clearance_mm": round(float(min_clr), 4),
                "closest_pair": closest_pair,
                "collision_detected": collision,
                "lossless_mesh_ok": all(m["min_normal_dot"] >= NORMAL_DOT_MIN for m in mesh_checks),
                "min_normal_dot": round(min(m["min_normal_dot"] for m in mesh_checks), 6),
                "mmcad_inspect": mmcad_info,
                "violations": p_violations,
            }
        )

        if check_previews:
            prev_path = pdir / "previews" / spec["preview_filename"]
            preview_reports[spec["preview_filename"]] = _verify_png(prev_path, violations)

    # 2. Verify combined multi-plate 3MF (`SO101_X2D_AllPlates.3mf`)
    combined_path = pdir / COMBINED_FILENAME
    comb_violations: List[str] = []
    combined_report: Dict[str, Any] = {"filename": COMBINED_FILENAME, "exists": combined_path.is_file()}
    if not combined_path.is_file():
        comb_violations.append(f"Missing combined multi-plate 3MF: {COMBINED_FILENAME}")
    else:
        with zipfile.ZipFile(combined_path, "r") as zf:
            names = set(zf.namelist())
            for req in (
                "[Content_Types].xml",
                "_rels/.rels",
                "3D/3dmodel.model",
                "3D/_rels/3dmodel.model.rels",
                "Metadata/model_settings.config",
            ):
                if req not in names:
                    comb_violations.append(f"{COMBINED_FILENAME}: missing required ZIP entry '{req}'")

            if not comb_violations:
                ET.fromstring(zf.read("[Content_Types].xml"))
                ET.fromstring(zf.read("_rels/.rels"))
                rels_root = ET.fromstring(zf.read("3D/_rels/3dmodel.model.rels"))
                _check_no_brittle_presets(zf, COMBINED_FILENAME, comb_violations)

                unit, root_objs, build_items = _parse_model_objects(zf.read("3D/3dmodel.model"))
                if unit != "millimeter":
                    comb_violations.append(f"{COMBINED_FILENAME}: unit expected 'millimeter', got '{unit}'")

                settings = _parse_model_settings(zf.read("Metadata/model_settings.config"))
                total_expected = sum(len(s["parts"]) for s in PLATES_SPEC)
                if len(root_objs) != total_expected or len(build_items) != total_expected:
                    comb_violations.append(
                        f"{COMBINED_FILENAME}: expected {total_expected} objects/items, got {len(root_objs)}/{len(build_items)}"
                    )
                if len(settings["plates"]) != len(PLATES_SPEC):
                    comb_violations.append(
                        f"{COMBINED_FILENAME}: expected {len(PLATES_SPEC)} plates in model_settings.config, got {len(settings['plates'])}"
                    )

                rel_targets = {
                    el.attrib.get("Target", "").lstrip("/")
                    for el in rels_root
                    if _local_tag(el.tag) == "Relationship"
                }

                # Check every object 1..29, plate grid coordinates, overrides, lossless mesh, min_z, and inter-part clearance
                seen_identify_ids = set()
                seen_unique_stls = set()
                build_by_oid = {it["objectid"]: it for it in build_items}
                plate_world_bboxes: List[Tuple[int, np.ndarray, np.ndarray]] = []
                cam_override_verified = False

                expected_oid = 1
                for p_idx, (spec, s_plate) in enumerate(zip(PLATES_SPEC, settings["plates"])):
                    if s_plate["metadata"].get("plater_id") != str(spec["plater_id"]):
                        comb_violations.append(
                            f"{COMBINED_FILENAME}: plate {p_idx} plater_id mismatch"
                        )
                    ox, oy = plate_grid_origin(p_idx)
                    plate_local_meshes: List[Tuple[str, np.ndarray, np.ndarray]] = []

                    if len(s_plate["instances"]) != len(spec["parts"]):
                        comb_violations.append(
                            f"{COMBINED_FILENAME}: plate {p_idx} instance count mismatch"
                        )

                    for entry, inst in zip(spec["parts"], s_plate["instances"]):
                        oid = str(expected_oid)
                        expected_oid += 1
                        rel = entry["rel_path"]
                        src = src_meshes[rel]
                        seen_unique_stls.add(rel)

                        if inst.get("object_id") != oid:
                            comb_violations.append(
                                f"{COMBINED_FILENAME}: plate {p_idx} expected object_id={oid}, got {inst.get('object_id')}"
                            )
                        iid = inst.get("identify_id")
                        if not iid or iid in seen_identify_ids:
                            comb_violations.append(f"{COMBINED_FILENAME}: duplicate/missing identify_id '{iid}'")
                        seen_identify_ids.add(iid)

                        sobj = settings["objects"].get(oid)
                        if sobj is None:
                            comb_violations.append(f"{COMBINED_FILENAME}: model_settings missing object {oid}")
                            continue
                        if sobj["metadata"].get("extruder") != str(spec["ams_slot"]):
                            comb_violations.append(
                                f"{COMBINED_FILENAME}: object {oid} extruder '{sobj['metadata'].get('extruder')}' != '{spec['ams_slot']}'"
                            )
                        for ok, ov in entry.get("overrides", {}).items():
                            if sobj["metadata"].get(ok) != ov:
                                comb_violations.append(
                                    f"{COMBINED_FILENAME}: object {oid} override {ok} mismatch"
                                )
                        if src.filename == "SO-ARM101_camera_wrist_mount.stl":
                            if (
                                sobj["metadata"].get("sparse_infill_density") == "40%"
                                and sobj["metadata"].get("enable_support") == "1"
                                and sobj["metadata"].get("support_type") == "tree(auto)"
                            ):
                                cam_override_verified = True

                        robj = root_objs.get(oid)
                        bitem = build_by_oid.get(oid)
                        if robj is None or bitem is None:
                            comb_violations.append(f"{COMBINED_FILENAME}: missing root object or build item {oid}")
                            continue
                        if not robj.get("uuid") or not bitem.get("uuid"):
                            comb_violations.append(f"{COMBINED_FILENAME}: missing p:UUID on object/item {oid}")
                        if settings["assemble"].get(oid) != bitem["transform"]:
                            comb_violations.append(
                                f"{COMBINED_FILENAME}: build/assemble transform mismatch on object {oid}"
                            )
                        if len(robj["components"]) != 1:
                            comb_violations.append(f"{COMBINED_FILENAME}: object {oid} expected 1 external component")
                            continue

                        comp = robj["components"][0]
                        cpath = (comp["path"] or "").lstrip("/")
                        if cpath not in names or cpath not in rel_targets:
                            comb_violations.append(
                                f"{COMBINED_FILENAME}: external model '{cpath}' missing in archive or .rels"
                            )
                            continue
                        _, ext_objs, _ = _parse_model_objects(zf.read(cpath))
                        ext_obj = ext_objs.get(comp["objectid"])
                        if ext_obj is None:
                            comb_violations.append(f"{COMBINED_FILENAME}: external model '{cpath}' missing objectid")
                            continue

                        R_item, t_item = parse_3mf_transform(bitem["transform"])
                        R_comp, t_comp = parse_3mf_transform(comp["transform"])
                        R_tot = R_item @ R_comp
                        t_tot = R_item @ t_comp + t_item

                        v_world, _ = _check_mesh_lossless(
                            src,
                            ext_obj["vertices"],
                            ext_obj["triangles"],
                            R_tot,
                            t_tot,
                            f"{COMBINED_FILENAME}:obj{oid}:{src.filename}",
                            comb_violations,
                        )
                        min_z = float(v_world[:, 2].min())
                        if abs(min_z) > MIN_Z_TOL_MM:
                            comb_violations.append(
                                f"{COMBINED_FILENAME}:obj{oid}: min_z={min_z:.6f} exceeds {MIN_Z_TOL_MM}"
                            )

                        # Subtract plate grid origin to check local plate bounds & clearance
                        v_local_plate = v_world - np.array([ox, oy, 0.0], dtype=np.float64)
                        lmin = v_local_plate.min(axis=0)
                        lmax = v_local_plate.max(axis=0)
                        if (
                            lmin[0] < X2D_CENTERED_X_MIN + MIN_OUTER_MARGIN_MM - 1e-4
                            or lmax[0] > X2D_CENTERED_X_MAX - MIN_OUTER_MARGIN_MM + 1e-4
                            or lmin[1] < MIN_OUTER_MARGIN_MM - 1e-4
                            or lmax[1] > X2D_SAFE_DEPTH_MM - MIN_OUTER_MARGIN_MM + 1e-4
                            or lmax[2] > X2D_SAFE_HEIGHT_MM + 1e-4
                        ):
                            comb_violations.append(
                                f"{COMBINED_FILENAME}:obj{oid} outside plate {p_idx} local X2D safe bounds"
                            )
                        plate_local_meshes.append((src.filename, v_local_plate, ext_obj["triangles"]))

                    # Verify pairwise clearance on this plate inside combined 3MF
                    for i in range(len(plate_local_meshes)):
                        for j in range(i + 1, len(plate_local_meshes)):
                            d, col = exact_2d_silhouette_distance(
                                plate_local_meshes[i][1],
                                plate_local_meshes[i][2],
                                plate_local_meshes[j][1],
                                plate_local_meshes[j][2],
                            )
                            if col or d < MIN_INTER_PART_CLEARANCE_MM - 1e-6:
                                comb_violations.append(
                                    f"{COMBINED_FILENAME}: plate {p_idx} clearance failure ({d:.3f} mm)"
                                )

                    p_all_world = np.vstack(
                        [m[1] + np.array([ox, oy, 0.0], dtype=np.float64) for m in plate_local_meshes]
                    )
                    plate_world_bboxes.append((p_idx, p_all_world.min(axis=0), p_all_world.max(axis=0)))

                # Verify none of the 5 plates overlap in global workspace coordinates
                for i in range(len(plate_world_bboxes)):
                    for j in range(i + 1, len(plate_world_bboxes)):
                        pi, amin, amax = plate_world_bboxes[i]
                        pj, bmin, bmax = plate_world_bboxes[j]
                        ov = (
                            amin[0] <= bmax[0]
                            and bmin[0] <= amax[0]
                            and amin[1] <= bmax[1]
                            and bmin[1] <= amax[1]
                        )
                        if ov:
                            comb_violations.append(
                                f"{COMBINED_FILENAME}: plates {pi} and {pj} overlap in global coordinates"
                            )

                if len(seen_unique_stls) != 20:
                    comb_violations.append(
                        f"{COMBINED_FILENAME}: expected 20 unique STLs covered, got {len(seen_unique_stls)}"
                    )
                if not cam_override_verified:
                    comb_violations.append(
                        f"{COMBINED_FILENAME}: missing verified 40% infill + Tree support override on camera wrist mount"
                    )

                combined_report.update(
                    {
                        "pass": len(comb_violations) == 0,
                        "plate_count": len(settings["plates"]),
                        "object_count": len(root_objs),
                        "unique_stl_count": len(seen_unique_stls),
                        "plate_stride_mm": BAMBU_PLATE_STRIDE_MM,
                        "camera_mount_override_verified": cam_override_verified,
                        "bytes": combined_path.stat().st_size,
                        "violations": comb_violations,
                    }
                )
    violations.extend(comb_violations)

    return {
        "schema_version": "1.0.0",
        "ok": len(violations) == 0,
        "pass": len(violations) == 0,
        "gadget": "so101-lerobot",
        "unique_stl_count": len(src_meshes),
        "plate_count": len(plate_reports),
        "total_part_instances": sum(r["part_count"] for r in plate_reports),
        "plates": plate_reports,
        "combined_3mf": combined_report,
        "previews": preview_reports,
        "violation_count": len(violations),
        "violations": violations,
    }


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = argparse.ArgumentParser(
        description="Verify SO-101 Bambu Lab X2D + AMS plated 3MF files and preview PNGs."
    )
    parser.add_argument(
        "--gadget-dir",
        type=pathlib.Path,
        default=pathlib.Path(__file__).resolve().parent.parent,
        help="Path to gadgets/so101-lerobot directory",
    )
    parser.add_argument(
        "--plates-dir",
        type=pathlib.Path,
        default=None,
        help="Optional plates directory (default: <gadget-dir>/cad/plates)",
    )
    parser.add_argument(
        "--mmcad-bin",
        type=pathlib.Path,
        default=None,
        help="Optional path to mmcad binary for additional inspect verification on individual plates",
    )
    parser.add_argument(
        "--skip-previews",
        action="store_true",
        help="Skip preview PNG checks",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit compact JSON report to stdout",
    )
    args = parser.parse_args(argv)

    report = verify_all(
        gadget_dir=args.gadget_dir.resolve(),
        plates_dir=args.plates_dir.resolve() if args.plates_dir else None,
        mmcad_bin=args.mmcad_bin.resolve() if args.mmcad_bin else None,
        check_previews=not args.skip_previews,
    )
    if args.json:
        print(json.dumps(report, indent=2))
    else:
        status = "PASS" if report["pass"] else "FAIL"
        print(
            f"verify_x2d_plates: {status} ({report['plate_count']} plates, "
            f"{report['total_part_instances']} instances, {report['violation_count']} violations)"
        )
        for v in report["violations"]:
            print(f"  - {v}", file=sys.stderr)
    return 0 if report["pass"] else 2


if __name__ == "__main__":
    raise SystemExit(main())
