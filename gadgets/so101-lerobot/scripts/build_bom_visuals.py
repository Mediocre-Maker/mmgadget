#!/usr/bin/env python3
"""Standalone Blender 5.x headless PBR asset pipeline for SO-101 non-printed BOM visuals.

Authoring Contract:
- Coordinate frame: Blender Z-up meters during authoring; exported to glTF 2.0 (.glb)
  with `export_yup=True` (mapping Blender (x, y, z) -> glTF Y-up meters (x, z, -y)).
- Grounding: Every BOM asset rests flush on Y = 0 (`y_min == 0.0` in exported glTF)
  and is centered cleanly in X and Z (except `sts3215_servo_*`, whose X/Z origin
  matches the SO-ARM100 URDF servo body center so its brass output spline sits at
  exactly X = +0.0125 m, Y = +0.0396 m).
- Materials: Strictly named Principled BSDF materials (`Mat_*`) with matching
  `diffuse_color` for Workbench preview parity. Default names (`Material`,
  `Material.001`, etc.) are rejected during post-export verification.
- Verification: Every exported `.glb` is re-read directly from binary glTF JSON/accessors
  (never trusting bare `{'FINISHED'}`) to assert non-zero size, Y-up bounds in meters,
  triangle count, and clean material names.

Usage (headless, factory startup, never mutates user preferences):
    blender --background --factory-startup --python-exit-code 1 \
      --python gadgets/so101-lerobot/scripts/build_bom_visuals.py -- \
      --mmcad-dir /tmp/so101-bom-intermediate/mmcad \
      --cadquery-dir /tmp/so101-bom-intermediate/cadquery \
      --out-dir gadgets/so101-lerobot/web-app/web/assets/meshes/bom \
      --sheet /tmp/so101-screenshots/blender_bom_sheet.png
"""

from __future__ import annotations

import argparse
import json
import math
import pathlib
import struct
import sys
from typing import Any

import bmesh
import bpy
from mathutils import Euler, Matrix, Vector


# ==============================================================================
# 1. Calibrated Named Principled BSDF Material Library
# ==============================================================================

MATERIAL_SPECS: dict[str, dict[str, Any]] = {
    "Mat_ServoBody": {"color": (0.09, 0.10, 0.12), "metallic": 0.28, "roughness": 0.38},
    "Mat_ServoCollar": {"color": (0.16, 0.17, 0.20), "metallic": 0.55, "roughness": 0.32},
    "Mat_BrassSpline": {"color": (0.85, 0.66, 0.22), "metallic": 0.90, "roughness": 0.24},
    "Mat_Red12V": {"color": (0.84, 0.10, 0.10), "metallic": 0.04, "roughness": 0.36},
    "Mat_Blue5V": {"color": (0.09, 0.40, 0.88), "metallic": 0.04, "roughness": 0.36},
    "Mat_SeeedPCB": {"color": (0.04, 0.36, 0.15), "metallic": 0.12, "roughness": 0.34},
    "Mat_CameraPCB": {"color": (0.05, 0.06, 0.07), "metallic": 0.10, "roughness": 0.36},
    "Mat_UsbCMetal": {"color": (0.78, 0.80, 0.84), "metallic": 0.92, "roughness": 0.22},
    "Mat_SteelShaft": {"color": (0.76, 0.79, 0.84), "metallic": 0.90, "roughness": 0.22},
    "Mat_SteelDark": {"color": (0.28, 0.30, 0.34), "metallic": 0.82, "roughness": 0.34},
    "Mat_BlackOxide": {"color": (0.09, 0.10, 0.11), "metallic": 0.78, "roughness": 0.36},
    "Mat_ConnectorWhite": {"color": (0.90, 0.90, 0.87), "metallic": 0.0, "roughness": 0.50},
    "Mat_ConnectorBlack": {"color": (0.06, 0.06, 0.07), "metallic": 0.04, "roughness": 0.48},
    "Mat_IcPackage": {"color": (0.08, 0.08, 0.10), "metallic": 0.08, "roughness": 0.42},
    "Mat_PsuBody": {"color": (0.08, 0.09, 0.11), "metallic": 0.06, "roughness": 0.46},
    "Mat_RubberDark": {"color": (0.10, 0.11, 0.12), "metallic": 0.0, "roughness": 0.78},
    "Mat_LedGreen": {
        "color": (0.12, 0.92, 0.30),
        "metallic": 0.0,
        "roughness": 0.20,
        "emission": (0.12, 0.92, 0.30),
        "emission_strength": 1.4,
    },
    "Mat_SpoolFrameDark": {"color": (0.16, 0.17, 0.20), "metallic": 0.06, "roughness": 0.52},
    "Mat_SpoolFrameSilver": {"color": (0.44, 0.46, 0.50), "metallic": 0.14, "roughness": 0.48},
    "Mat_PLAWhite": {"color": (0.92, 0.93, 0.95), "metallic": 0.02, "roughness": 0.42},
    "Mat_PLABlack": {"color": (0.07, 0.08, 0.10), "metallic": 0.04, "roughness": 0.44},
    "Mat_PLASupport": {"color": (0.86, 0.78, 0.58), "metallic": 0.02, "roughness": 0.38},
    "Mat_StripBody": {"color": (0.88, 0.89, 0.91), "metallic": 0.02, "roughness": 0.42},
    "Mat_RockerRed": {
        "color": (0.86, 0.12, 0.12),
        "metallic": 0.04,
        "roughness": 0.30,
        "emission": (0.40, 0.03, 0.03),
        "emission_strength": 0.4,
    },
    "Mat_ScraperHandle": {"color": (0.09, 0.50, 0.78), "metallic": 0.02, "roughness": 0.42},
    "Mat_ScraperBlade": {"color": (0.92, 0.46, 0.06), "metallic": 0.0, "roughness": 0.36},
    "Mat_TrayAnodized": {"color": (0.18, 0.21, 0.26), "metallic": 0.62, "roughness": 0.34},
    "Mat_HandleCyan": {"color": (0.06, 0.58, 0.76), "metallic": 0.02, "roughness": 0.42},
    "Mat_HandleRed": {"color": (0.80, 0.13, 0.14), "metallic": 0.02, "roughness": 0.42},
    "Mat_HandleOrange": {"color": (0.90, 0.38, 0.06), "metallic": 0.02, "roughness": 0.45},
    "Mat_ClampBody": {"color": (0.76, 0.14, 0.12), "metallic": 0.32, "roughness": 0.36},
    "Mat_MeterYellow": {"color": (0.94, 0.72, 0.06), "metallic": 0.02, "roughness": 0.50},
    "Mat_MeterBody": {"color": (0.12, 0.13, 0.15), "metallic": 0.06, "roughness": 0.44},
    "Mat_MeterLCD": {"color": (0.48, 0.58, 0.46), "metallic": 0.05, "roughness": 0.14},
    "Mat_CableJacket": {"color": (0.09, 0.10, 0.12), "metallic": 0.02, "roughness": 0.62},
    "Mat_WireRed": {"color": (0.82, 0.12, 0.12), "metallic": 0.0, "roughness": 0.52},
    "Mat_WireWhite": {"color": (0.88, 0.88, 0.85), "metallic": 0.0, "roughness": 0.52},
    "Mat_SandpaperCoarse": {"color": (0.46, 0.24, 0.14), "metallic": 0.0, "roughness": 0.90},
    "Mat_SandpaperFine": {"color": (0.28, 0.30, 0.34), "metallic": 0.0, "roughness": 0.85},
    "Mat_ClothCyan": {"color": (0.16, 0.68, 0.80), "metallic": 0.0, "roughness": 0.88},
    "Mat_BottleWhite": {"color": (0.86, 0.90, 0.94), "metallic": 0.0, "roughness": 0.24},
    "Mat_ZipBagFrosted": {"color": (0.78, 0.85, 0.90), "metallic": 0.02, "roughness": 0.26},
    "Mat_SilicaPack": {"color": (0.94, 0.92, 0.86), "metallic": 0.0, "roughness": 0.72},
    "Mat_LensGlass": {"color": (0.04, 0.16, 0.32), "metallic": 0.20, "roughness": 0.05},
    "Mat_EvaFoam": {"color": (0.14, 0.15, 0.17), "metallic": 0.0, "roughness": 0.86},
    "Mat_HornAluminum": {"color": (0.80, 0.82, 0.86), "metallic": 0.84, "roughness": 0.26},
    "Mat_AdapterWhite": {"color": (0.91, 0.91, 0.92), "metallic": 0.02, "roughness": 0.38},
    "Mat_YellowTip": {"color": (0.95, 0.76, 0.08), "metallic": 0.0, "roughness": 0.42},
}


def srgb_to_linear(c: float) -> float:
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def get_material(name: str) -> bpy.types.Material:
    mat = bpy.data.materials.get(name)
    if mat is not None:
        return mat
    spec = MATERIAL_SPECS[name]
    mat = bpy.data.materials.new(name=name)
    if not mat.node_tree:
        mat.use_nodes = True
    r, g, b = spec["color"]
    lin = (srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b), 1.0)
    mat.diffuse_color = lin
    bsdf = mat.node_tree.nodes.get("Principled BSDF")
    if bsdf is not None:
        bsdf.inputs["Base Color"].default_value = lin
        bsdf.inputs["Metallic"].default_value = spec.get("metallic", 0.0)
        bsdf.inputs["Roughness"].default_value = spec.get("roughness", 0.5)
        if "emission" in spec:
            er, eg, eb = spec["emission"]
            bsdf.inputs["Emission Color"].default_value = (
                srgb_to_linear(er),
                srgb_to_linear(eg),
                srgb_to_linear(eb),
                1.0,
            )
            bsdf.inputs["Emission Strength"].default_value = spec.get("emission_strength", 1.0)
    return mat


# ==============================================================================
# 2. Scene & Mesh Helpers
# ==============================================================================

def reset_scene() -> None:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.unit_settings.system = "METRIC"
    bpy.context.scene.unit_settings.scale_length = 1.0


def set_material(obj: bpy.types.Object, mat_name: str) -> None:
    mat = get_material(mat_name)
    obj.data.materials.clear()
    obj.data.materials.append(mat)


def shade_with_crease(obj: bpy.types.Object, angle_deg: float = 36.0) -> None:
    if obj.type != "MESH":
        return
    mesh = obj.data
    mesh.polygons.foreach_set("use_smooth", [True] * len(mesh.polygons))
    mod = obj.modifiers.new(name="EdgeSplit", type="EDGE_SPLIT")
    mod.use_edge_angle = True
    mod.split_angle = math.radians(angle_deg)
    mod.use_edge_sharp = False
    mesh.update()


def apply_all_modifiers_and_transforms(objs: list[bpy.types.Object]) -> None:
    bpy.ops.object.select_all(action="DESELECT")
    for obj in objs:
        if obj.type != "MESH":
            continue
        bpy.context.view_layer.objects.active = obj
        obj.select_set(True)
        bpy.ops.object.transform_apply(location=False, rotation=True, scale=True)
        for mod in list(obj.modifiers):
            bpy.ops.object.modifier_apply(modifier=mod.name)
        obj.select_set(False)


def get_world_bbox(objs: list[bpy.types.Object]) -> tuple[Vector, Vector]:
    bpy.context.view_layer.update()
    mins = Vector((1e9, 1e9, 1e9))
    maxs = Vector((-1e9, -1e9, -1e9))
    for obj in objs:
        if obj.type != "MESH":
            continue
        for corner in obj.bound_box:
            w = obj.matrix_world @ Vector(corner)
            mins.x = min(mins.x, w.x)
            mins.y = min(mins.y, w.y)
            mins.z = min(mins.z, w.z)
            maxs.x = max(maxs.x, w.x)
            maxs.y = max(maxs.y, w.y)
            maxs.z = max(maxs.z, w.z)
    return mins, maxs


def normalize_ground(
    objs: list[bpy.types.Object],
    center_xy: bool = True,
    ground_z: bool = True,
) -> None:
    """Shifts a group of objects so bottom touches z=0 (and optionally centers X/Y at 0)."""
    mins, maxs = get_world_bbox(objs)
    dx = -0.5 * (mins.x + maxs.x) if center_xy else 0.0
    dy = -0.5 * (mins.y + maxs.y) if center_xy else 0.0
    dz = -mins.z if ground_z else 0.0
    shift = Vector((dx, dy, dz))
    for obj in objs:
        if obj.parent is None:
            obj.location += shift
    bpy.context.view_layer.update()


def import_mmcad_glb(glb_path: pathlib.Path) -> list[bpy.types.Object]:
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(glb_path))
    added = [o for o in bpy.data.objects if o not in before]
    # Unparent any root empties cleanly, baking world transforms into mesh objects
    meshes: list[bpy.types.Object] = []
    for o in added:
        if o.type == "MESH":
            mw = o.matrix_world.copy()
            o.parent = None
            o.matrix_world = mw
            meshes.append(o)
    for o in added:
        if o.type != "MESH":
            bpy.data.objects.remove(o, do_unlink=True)
    # Remove any imported auto-named materials; we'll assign clean Mat_* explicitly
    for m in list(bpy.data.materials):
        if m.name not in MATERIAL_SPECS:
            bpy.data.materials.remove(m, do_unlink=True)
    return meshes


def import_cadquery_stl(stl_path: pathlib.Path, mat_name: str, name: str) -> bpy.types.Object:
    before = set(bpy.data.objects)
    bpy.ops.wm.stl_import(filepath=str(stl_path), global_scale=0.001)
    added = [o for o in bpy.data.objects if o not in before and o.type == "MESH"]
    if len(added) != 1:
        raise RuntimeError(f"Expected 1 mesh importing {stl_path}, got {len(added)}")
    obj = added[0]
    obj.name = name
    obj.data.name = f"{name}_mesh"
    set_material(obj, mat_name)
    shade_with_crease(obj, 38.0)
    return obj


def make_bmesh_obj(name: str, bm: bmesh.types.BMesh, mat_name: str, smooth_deg: float = 38.0) -> bpy.types.Object:
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(f"{name}_mesh")
    bm.to_mesh(mesh)
    bm.free()
    mesh.update()
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    set_material(obj, mat_name)
    shade_with_crease(obj, smooth_deg)
    return obj


def add_box(
    name: str,
    size: tuple[float, float, float],
    center: tuple[float, float, float],
    mat_name: str,
    bevel: float = 0.0,
    bevel_segs: int = 2,
    rot_deg: tuple[float, float, float] = (0.0, 0.0, 0.0),
) -> bpy.types.Object:
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0)
    bmesh.ops.scale(bm, vec=Vector(size), verts=bm.verts)
    if bevel > 0.0:
        bmesh.ops.bevel(
            bm,
            geom=list(bm.edges),
            offset=bevel,
            offset_type="OFFSET",
            segments=bevel_segs,
            profile=0.5,
            affect="EDGES",
            clamp_overlap=True,
        )
    obj = make_bmesh_obj(name, bm, mat_name)
    obj.location = Vector(center)
    obj.rotation_euler = Euler(tuple(math.radians(a) for a in rot_deg), "XYZ")
    return obj


def add_cyl(
    name: str,
    radius1: float,
    radius2: float,
    depth: float,
    center: tuple[float, float, float],
    mat_name: str,
    segments: int = 24,
    rot_deg: tuple[float, float, float] = (0.0, 0.0, 0.0),
    bevel_cap: float = 0.0,
) -> bpy.types.Object:
    bm = bmesh.new()
    bmesh.ops.create_cone(
        bm,
        cap_ends=True,
        cap_tris=False,
        segments=segments,
        radius1=radius1,
        radius2=radius2,
        depth=depth,
    )
    if bevel_cap > 0.0:
        cap_edges = [e for e in bm.edges if abs(e.verts[0].co.z - e.verts[1].co.z) < 1e-6]
        if cap_edges:
            bmesh.ops.bevel(
                bm,
                geom=cap_edges,
                offset=bevel_cap,
                offset_type="OFFSET",
                segments=2,
                profile=0.5,
                affect="EDGES",
                clamp_overlap=True,
            )
    obj = make_bmesh_obj(name, bm, mat_name)
    obj.location = Vector(center)
    obj.rotation_euler = Euler(tuple(math.radians(a) for a in rot_deg), "XYZ")
    return obj


def add_tube_curve(
    name: str,
    points: list[tuple[float, float, float]],
    radius: float,
    mat_name: str,
    bevel_res: int = 4,
    curve_res: int = 10,
    cyclic: bool = False,
) -> bpy.types.Object:
    curve = bpy.data.curves.new(name=f"{name}_curve", type="CURVE")
    curve.dimensions = "3D"
    curve.resolution_u = curve_res
    curve.bevel_depth = radius
    curve.bevel_resolution = bevel_res
    curve.use_fill_caps = True
    spline = curve.splines.new("POLY")
    spline.points.add(len(points) - 1)
    for i, (x, y, z) in enumerate(points):
        spline.points[i].co = (x, y, z, 1.0)
    spline.use_cyclic_u = cyclic
    cobj = bpy.data.objects.new(name, curve)
    bpy.context.collection.objects.link(cobj)
    bpy.ops.object.select_all(action="DESELECT")
    cobj.select_set(True)
    bpy.context.view_layer.objects.active = cobj
    bpy.ops.object.convert(target="MESH")
    mesh_obj = bpy.context.active_object
    mesh_obj.name = name
    set_material(mesh_obj, mat_name)
    shade_with_crease(mesh_obj, 45.0)
    return mesh_obj


def add_torus(
    name: str,
    major_r: float,
    minor_r: float,
    center: tuple[float, float, float],
    mat_name: str,
    major_segs: int = 28,
    minor_segs: int = 12,
    rot_deg: tuple[float, float, float] = (0.0, 0.0, 0.0),
) -> bpy.types.Object:
    bm = bmesh.new()
    rings: list[list[bmesh.types.BMVert]] = []
    for i in range(major_segs):
        theta = 2.0 * math.pi * i / major_segs
        ct, st = math.cos(theta), math.sin(theta)
        ring = []
        for j in range(minor_segs):
            phi = 2.0 * math.pi * j / minor_segs
            cp, sp = math.cos(phi), math.sin(phi)
            r = major_r + minor_r * cp
            ring.append(bm.verts.new((r * ct, r * st, minor_r * sp)))
        rings.append(ring)
    for i in range(major_segs):
        r0 = rings[i]
        r1 = rings[(i + 1) % major_segs]
        for j in range(minor_segs):
            jn = (j + 1) % minor_segs
            bm.faces.new((r0[j], r1[j], r1[jn], r0[jn]))
    obj = make_bmesh_obj(name, bm, mat_name, 50.0)
    obj.location = Vector(center)
    obj.rotation_euler = Euler(tuple(math.radians(a) for a in rot_deg), "XYZ")
    return obj


# ==============================================================================
# 3. Export + Direct Binary GLB Re-Read Verification
# ==============================================================================

def inspect_glb_file(glb_path: pathlib.Path) -> dict[str, Any]:
    """Reads binary .glb directly (never trusting Blender's {'FINISHED'}) to verify
    bounds in Y-up meters, triangle count, material names, and extensions."""
    data = glb_path.read_bytes()
    if len(data) < 20 or data[:4] != b"glTF":
        raise RuntimeError(f"{glb_path}: invalid glTF magic header")
    json_len, json_type = struct.unpack_from("<II", data, 12)
    if json_type != 0x4E4F534A:
        raise RuntimeError(f"{glb_path}: missing JSON chunk")
    gltf = json.loads(data[20 : 20 + json_len].decode("utf-8"))

    materials = [m.get("name", "") for m in gltf.get("materials", [])]
    if not materials:
        raise RuntimeError(f"{glb_path}: exported with 0 materials")
    for mname in materials:
        if not mname or mname == "Material" or mname.startswith("Material.") or ".00" in mname:
            raise RuntimeError(f"{glb_path}: forbidden/default material name '{mname}'")

    # Compute exact world-space Y-up AABB across all scene nodes (applying node TRS)
    accessors = gltf.get("accessors", [])
    meshes = gltf.get("meshes", [])
    nodes = gltf.get("nodes", [])

    def node_matrix(n: dict[str, Any]) -> Matrix:
        if "matrix" in n:
            m = n["matrix"]
            return Matrix([m[0:4], m[4:8], m[8:12], m[12:16]]).transposed()
        t = n.get("translation", [0.0, 0.0, 0.0])
        r = n.get("rotation", [0.0, 0.0, 0.0, 1.0])  # glTF xyzw
        s = n.get("scale", [1.0, 1.0, 1.0])
        # mathutils Quaternion takes (w, x, y, z)
        from mathutils import Quaternion
        return (
            Matrix.Translation(Vector(t))
            @ Quaternion((r[3], r[0], r[1], r[2])).to_matrix().to_4x4()
            @ Matrix.Diagonal((s[0], s[1], s[2], 1.0))
        )

    bmin = Vector((1e9, 1e9, 1e9))
    bmax = Vector((-1e9, -1e9, -1e9))
    total_tris = 0

    def walk(node_idx: int, parent_m: Matrix) -> None:
        nonlocal total_tris
        n = nodes[node_idx]
        wm = parent_m @ node_matrix(n)
        if "mesh" in n:
            mesh = meshes[n["mesh"]]
            for prim in mesh.get("primitives", []):
                if "indices" in prim:
                    total_tris += accessors[prim["indices"]]["count"] // 3
                else:
                    total_tris += accessors[prim["attributes"]["POSITION"]]["count"] // 3
                pos_acc = accessors[prim["attributes"]["POSITION"]]
                pmin = pos_acc["min"]
                pmax = pos_acc["max"]
                for x in (pmin[0], pmax[0]):
                    for y in (pmin[1], pmax[1]):
                        for z in (pmin[2], pmax[2]):
                            wp = wm @ Vector((x, y, z))
                            bmin.x = min(bmin.x, wp.x)
                            bmin.y = min(bmin.y, wp.y)
                            bmin.z = min(bmin.z, wp.z)
                            bmax.x = max(bmax.x, wp.x)
                            bmax.y = max(bmax.y, wp.y)
                            bmax.z = max(bmax.z, wp.z)
        for child_idx in n.get("children", []):
            walk(child_idx, wm)

    scene_idx = gltf.get("scene", 0)
    for root_idx in gltf["scenes"][scene_idx].get("nodes", []):
        walk(root_idx, Matrix.Identity(4))

    size = [round(bmax[i] - bmin[i], 5) for i in range(3)]
    if any(s <= 0.0 or s > 1.0 for s in size):
        raise RuntimeError(f"{glb_path}: suspicious Y-up meter dimensions {size}")
    if total_tris == 0:
        raise RuntimeError(f"{glb_path}: 0 triangles exported")

    return {
        "file": glb_path.name,
        "bytes": len(data),
        "tris": total_tris,
        "nodes": len(nodes),
        "materials": materials,
        "min_m": [round(bmin.x, 5), round(bmin.y, 5), round(bmin.z, 5)],
        "max_m": [round(bmax.x, 5), round(bmax.y, 5), round(bmax.z, 5)],
        "size_m": size,
    }


def export_selected_glb(objs: list[bpy.types.Object], out_path: pathlib.Path) -> dict[str, Any]:
    out_path.parent.mkdir(parents=True, exist_ok=True)
    # Remove any orphaned materials before export
    for m in list(bpy.data.materials):
        if m.users == 0:
            bpy.data.materials.remove(m)
    bpy.ops.object.select_all(action="DESELECT")
    for o in objs:
        o.select_set(True)
    if objs:
        bpy.context.view_layer.objects.active = objs[0]
    res = bpy.ops.export_scene.gltf(
        filepath=str(out_path),
        export_format="GLB",
        use_selection=True,
        export_yup=True,
        export_apply=True,
        export_materials="EXPORT",
        export_normals=True,
        export_texcoords=False,
        export_attributes=False,
        export_cameras=False,
        export_lights=False,
    )
    if res != {"FINISHED"}:
        raise RuntimeError(f"glTF export failed for {out_path.name}: {res}")
    return inspect_glb_file(out_path)


# ==============================================================================
# 4. Asset Builders — Track 1 (mmcad), Track 2 (CadQuery), Track 3 (Blender bpy)
# ==============================================================================

def build_mmcad_asset(
    mmcad_glb: pathlib.Path,
    mat_by_node: dict[str, str],
    out_path: pathlib.Path,
    center_xy: bool = True,
    ground_z: bool = True,
    scale_factor: float = 1.0,
) -> dict[str, Any]:
    reset_scene()
    objs = import_mmcad_glb(mmcad_glb)
    for o in objs:
        key = o.name.split(".")[0]
        if key not in mat_by_node:
            raise RuntimeError(f"{mmcad_glb.name}: unmapped node '{o.name}' (keys: {list(mat_by_node)})")
        set_material(o, mat_by_node[key])
        shade_with_crease(o, 36.0)
        if scale_factor != 1.0:
            o.scale *= scale_factor
            o.location *= scale_factor
    normalize_ground(objs, center_xy=center_xy, ground_z=ground_z)
    return export_selected_glb(objs, out_path)


def build_cadquery_tool(
    cq_dir: pathlib.Path,
    parts: list[tuple[str, str]],
    out_path: pathlib.Path,
    rot_z_deg: float = 0.0,
) -> dict[str, Any]:
    reset_scene()
    objs = []
    for stem, mat_name in parts:
        obj = import_cadquery_stl(cq_dir / f"{stem}.stl", mat_name, stem)
        if rot_z_deg != 0.0:
            obj.rotation_euler = Euler((0.0, 0.0, math.radians(rot_z_deg)), "XYZ")
        objs.append(obj)
    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


def build_fastener_tray_kit(
    mmcad_dir: pathlib.Path,
    cq_dir: pathlib.Path,
    out_path: pathlib.Path,
    tray_scale: tuple[float, float, float],
    tray_mat: str,
    fastener_specs: list[tuple[str, str, list[tuple[float, float, float, float, float, float]]]],
) -> dict[str, Any]:
    """Combines the mmcad magnetic organizer tray with shared-mesh-instanced CadQuery fasteners."""
    reset_scene()
    tray_objs = import_mmcad_glb(mmcad_dir / "fastener_tray.glb")
    for o in tray_objs:
        key = o.name.split(".")[0]
        set_material(o, tray_mat if key == "tray_body" else "Mat_RubberDark")
        shade_with_crease(o, 36.0)
        o.scale = Vector(tray_scale)
        o.location = Vector((
            o.location.x * tray_scale[0],
            o.location.y * tray_scale[1],
            o.location.z * tray_scale[2],
        ))
    normalize_ground(tray_objs, center_xy=True, ground_z=True)
    apply_all_modifiers_and_transforms(tray_objs)

    all_objs = list(tray_objs)
    for stl_stem, mat_name, placements in fastener_specs:
        proto = import_cadquery_stl(cq_dir / f"{stl_stem}.stl", mat_name, f"{stl_stem}_proto")
        apply_all_modifiers_and_transforms([proto])
        shared_mesh = proto.data
        bpy.data.objects.remove(proto, do_unlink=True)
        for idx, (px, py, pz, rx, ry, rz) in enumerate(placements):
            inst = bpy.data.objects.new(f"{stl_stem}_{idx:02d}", shared_mesh)
            bpy.context.collection.objects.link(inst)
            inst.location = Vector((px, py, pz))
            inst.rotation_euler = Euler(
                (math.radians(rx), math.radians(ry), math.radians(rz)), "XYZ"
            )
            all_objs.append(inst)

    return export_selected_glb(all_objs, out_path)


def build_fastener_cluster(
    cq_dir: pathlib.Path,
    out_path: pathlib.Path,
    stl_stem: str,
    mat_name: str,
    placements: list[tuple[float, float, float, float, float, float]],
    pad_size: tuple[float, float, float] = (0.042, 0.032, 0.0022),
    pad_mat: str = "Mat_TrayAnodized",
) -> dict[str, Any]:
    """Stages a small precision fastener set (e.g. 6x M3x8 or 6x M3 hex nuts) on a magnetic dish."""
    reset_scene()
    dish = add_box("magnetic_dish", pad_size, (0.0, 0.0, pad_size[2] * 0.5), pad_mat, bevel=0.0007, bevel_segs=1)
    rim_t = 0.0020
    rim_h = 0.0042
    sx, sy, _ = pad_size
    rims = [
        add_box("rim_n", (sx, rim_t, rim_h), (0.0, sy * 0.5 - rim_t * 0.5, rim_h * 0.5), pad_mat, bevel=0.0004, bevel_segs=1),
        add_box("rim_s", (sx, rim_t, rim_h), (0.0, -sy * 0.5 + rim_t * 0.5, rim_h * 0.5), pad_mat, bevel=0.0004, bevel_segs=1),
        add_box("rim_e", (rim_t, sy - 2 * rim_t, rim_h), (sx * 0.5 - rim_t * 0.5, 0.0, rim_h * 0.5), pad_mat, bevel=0.0004, bevel_segs=1),
        add_box("rim_w", (rim_t, sy - 2 * rim_t, rim_h), (-sx * 0.5 + rim_t * 0.5, 0.0, rim_h * 0.5), pad_mat, bevel=0.0004, bevel_segs=1),
    ]
    base_objs = [dish, *rims]
    apply_all_modifiers_and_transforms(base_objs)

    proto = import_cadquery_stl(cq_dir / f"{stl_stem}.stl", mat_name, f"{stl_stem}_proto")
    apply_all_modifiers_and_transforms([proto])
    shared_mesh = proto.data
    bpy.data.objects.remove(proto, do_unlink=True)

    all_objs = list(base_objs)
    for idx, (px, py, pz, rx, ry, rz) in enumerate(placements):
        inst = bpy.data.objects.new(f"{stl_stem}_{idx:02d}", shared_mesh)
        bpy.context.collection.objects.link(inst)
        inst.location = Vector((px, py, pz))
        inst.rotation_euler = Euler((math.radians(rx), math.radians(ry), math.radians(rz)), "XYZ")
        all_objs.append(inst)

    normalize_ground(all_objs, center_xy=True, ground_z=True)
    return export_selected_glb(all_objs, out_path)


# ---- Track 3: Pure Blender bpy multi-material flexible / accessory BOM assets ----

def build_usb_c_cable(out_path: pathlib.Path) -> dict[str, Any]:
    reset_scene()
    objs = []
    # 3-loop neatly coiled braided black USB-C data cable
    pts = []
    n_pts = 84
    for i in range(n_pts):
        t = i / (n_pts - 1)
        ang = t * 2.5 * 2.0 * math.pi
        rx = 0.044 + 0.004 * math.sin(t * math.pi)
        ry = 0.026 + 0.003 * math.cos(t * math.pi)
        z = 0.0028 + 0.0042 * (i // 28)
        pts.append((rx * math.cos(ang), ry * math.sin(ang), z))
    objs.append(add_tube_curve("usb_coil", pts, 0.0022, "Mat_CableJacket", bevel_res=3, curve_res=6))

    # Molded black cable strap holding the coil
    objs.append(add_box("coil_strap", (0.012, 0.015, 0.016), (0.044, 0.0, 0.008), "Mat_Blue5V", bevel=0.0015, bevel_segs=1))

    # Dual USB-C connector boots + brushed metallic Type-C plugs extending cleanly from coil
    for sign, label in ((-1.0, "end_a"), (1.0, "end_b")):
        px = sign * 0.056
        py = sign * 0.018
        objs.append(add_box(f"boot_{label}", (0.018, 0.011, 0.0068), (px, py, 0.0045), "Mat_RubberDark", bevel=0.0014, bevel_segs=1))
        objs.append(add_box(f"plug_{label}", (0.009, 0.0084, 0.0028), (px + sign * 0.0125, py, 0.0045), "Mat_UsbCMetal", bevel=0.0007, bevel_segs=1))

    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


def build_dc_pigtail_cable(out_path: pathlib.Path) -> dict[str, Any]:
    reset_scene()
    objs = []
    # Twin parallel red (+V) & black (GND) curved DC pigtail wires
    red_pts = [(-0.048, -0.004, 0.003), (-0.018, 0.016, 0.004), (0.018, 0.018, 0.004), (0.044, 0.002, 0.004)]
    blk_pts = [(-0.048, -0.009, 0.003), (-0.016, 0.011, 0.004), (0.020, 0.013, 0.004), (0.044, -0.003, 0.004)]
    objs.append(add_tube_curve("wire_pos_red", red_pts, 0.0018, "Mat_WireRed", bevel_res=3, curve_res=8))
    objs.append(add_tube_curve("wire_gnd_blk", blk_pts, 0.0018, "Mat_CableJacket", bevel_res=3, curve_res=8))

    # 5.5x2.1mm molded DC barrel plug on +X end
    objs.append(add_cyl("barrel_grip", 0.0052, 0.0044, 0.022, (0.054, -0.0005, 0.0052), "Mat_ConnectorBlack", segments=16, rot_deg=(0, 90, 0), bevel_cap=0.0006))
    objs.append(add_cyl("barrel_sleeve", 0.00275, 0.00275, 0.011, (0.070, -0.0005, 0.0052), "Mat_SteelShaft", segments=16, rot_deg=(0, 90, 0)))
    objs.append(add_cyl("barrel_tip_ring", 0.0028, 0.0028, 0.0018, (0.0755, -0.0005, 0.0052), "Mat_YellowTip", segments=14, rot_deg=(0, 90, 0)))

    # Female DC barrel jack / terminal block on -X end
    objs.append(add_box("terminal_block", (0.018, 0.014, 0.012), (-0.055, -0.006, 0.006), "Mat_ConnectorBlack", bevel=0.001, bevel_segs=1))
    objs.append(add_cyl("term_screw_1", 0.0022, 0.0022, 0.002, (-0.055, -0.002, 0.0125), "Mat_SteelShaft", segments=10))
    objs.append(add_cyl("term_screw_2", 0.0022, 0.0022, 0.002, (-0.055, -0.010, 0.0125), "Mat_SteelShaft", segments=10))

    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


def build_servo_3pin_cable(out_path: pathlib.Path) -> dict[str, Any]:
    reset_scene()
    objs = []
    # Graceful S-curved 3-wire flat ribbon harness (GND charcoal, VDD red, DATA white)
    specs = [
        ("wire_gnd", -0.0024, "Mat_CableJacket"),
        ("wire_vdd", 0.0000, "Mat_WireRed"),
        ("wire_data", 0.0024, "Mat_WireWhite"),
    ]
    for wname, dy, mat_name in specs:
        pts = []
        for i in range(18):
            t = i / 17.0
            x = -0.058 + 0.116 * t
            y = 0.014 * math.sin(t * 2.0 * math.pi) + dy
            z = 0.0022 + 0.0015 * math.sin(t * math.pi)
            pts.append((x, y, z))
        objs.append(add_tube_curve(wname, pts, 0.0010, mat_name, bevel_res=3, curve_res=6))

    # Twin white JST-5264-3P connector housings + brass crimp contacts
    for sign, label in ((-1.0, "a"), (1.0, "b")):
        cx = sign * 0.064
        objs.append(add_box(f"jst_{label}", (0.011, 0.0096, 0.0052), (cx, 0.0, 0.0028), "Mat_ConnectorWhite", bevel=0.0005, bevel_segs=1))
        for pin_y in (-0.0025, 0.0, 0.0025):
            objs.append(add_box(f"pin_{label}_{pin_y:+.4f}", (0.003, 0.0011, 0.0014), (cx + sign * 0.005, pin_y, 0.0028), "Mat_BrassSpline"))

    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


def build_cable_ties(out_path: pathlib.Path) -> dict[str, Any]:
    reset_scene()
    objs = []
    # Fan of 7 black 100mm nylon zip ties with ratcheting locking heads
    for i in range(7):
        off = (i - 3) * 0.0038
        ang = (i - 3) * 2.8
        objs.append(add_box(f"tie_strap_{i}", (0.098, 0.0026, 0.0013), (0.0, off, 0.0008 + (i % 2) * 0.0014), "Mat_RubberDark", rot_deg=(0, 0, ang)))
        hx = -0.049 * math.cos(math.radians(ang))
        hy = off - 0.049 * math.sin(math.radians(ang))
        objs.append(add_box(f"tie_head_{i}", (0.0055, 0.0050, 0.0044), (hx, hy, 0.0025), "Mat_ConnectorBlack", bevel=0.0005, bevel_segs=1, rot_deg=(0, 0, ang)))

    # 2 coiled hook-and-loop velcro straps sitting beside the ties
    objs.append(add_torus("velcro_roll_blue", 0.011, 0.0042, (0.024, 0.026, 0.0042), "Mat_Blue5V", major_segs=22, minor_segs=10))
    objs.append(add_torus("velcro_roll_red", 0.011, 0.0042, (-0.010, 0.026, 0.0042), "Mat_Red12V", major_segs=22, minor_segs=10))

    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


def build_flathead_screwdriver(out_path: pathlib.Path) -> dict[str, Any]:
    reset_scene()
    objs = []
    # Precision 2.5mm crimson-red handle + black swivel cap + slim steel shaft + flat chisel blade
    objs.append(add_cyl("handle_main", 0.0062, 0.0052, 0.068, (-0.042, 0.0, 0.0065), "Mat_HandleRed", segments=18, rot_deg=(0, 90, 0), bevel_cap=0.0012))
    objs.append(add_cyl("swivel_cap", 0.0054, 0.0058, 0.014, (-0.082, 0.0, 0.0065), "Mat_RubberDark", segments=16, rot_deg=(0, 90, 0), bevel_cap=0.0012))
    objs.append(add_cyl("bolster", 0.0045, 0.0036, 0.009, (-0.005, 0.0, 0.0065), "Mat_RubberDark", segments=16, rot_deg=(0, 90, 0)))
    objs.append(add_cyl("steel_shaft", 0.0014, 0.0014, 0.064, (0.031, 0.0, 0.0065), "Mat_SteelShaft", segments=14, rot_deg=(0, 90, 0)))
    objs.append(add_box("flat_blade", (0.011, 0.0028, 0.0008), (0.068, 0.0, 0.0065), "Mat_SteelShaft", bevel=0.0002, bevel_segs=1))

    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


def build_needle_nose_pliers(out_path: pathlib.Path) -> dict[str, Any]:
    reset_scene()
    objs = []
    # Slim long-nose pliers (~135 mm) with tapered steel needle jaws + pivot + safety-orange dipped handles
    for sign, tag in ((-1.0, "l"), (1.0, "r")):
        # Tapered needle jaw along +X
        bm = bmesh.new()
        v0 = bm.verts.new((0.008, sign * 0.0012, 0.0015))
        v1 = bm.verts.new((0.008, sign * 0.0075, 0.0015))
        v2 = bm.verts.new((0.056, sign * 0.0024, 0.0022))
        v3 = bm.verts.new((0.056, sign * 0.0008, 0.0022))
        v4 = bm.verts.new((0.008, sign * 0.0012, 0.0075))
        v5 = bm.verts.new((0.008, sign * 0.0075, 0.0075))
        v6 = bm.verts.new((0.056, sign * 0.0024, 0.0066))
        v7 = bm.verts.new((0.056, sign * 0.0008, 0.0066))
        bm.faces.new((v0, v1, v2, v3))
        bm.faces.new((v7, v6, v5, v4))
        bm.faces.new((v0, v3, v7, v4))
        bm.faces.new((v1, v5, v6, v2))
        bm.faces.new((v0, v4, v5, v1))
        bm.faces.new((v3, v2, v6, v7))
        objs.append(make_bmesh_obj(f"needle_jaw_{tag}", bm, "Mat_SteelShaft", 36.0))

        # Curved ergonomic orange dipped handle along -X
        h_pts = [
            (0.002, sign * 0.005, 0.0045),
            (-0.022, sign * 0.011, 0.0045),
            (-0.052, sign * 0.018, 0.0045),
            (-0.078, sign * 0.022, 0.0045),
        ]
        objs.append(add_tube_curve(f"plier_grip_{tag}", h_pts, 0.0046, "Mat_HandleOrange", bevel_res=4, curve_res=8))

    objs.append(add_cyl("pivot_joint", 0.0068, 0.0068, 0.0072, (0.006, 0.0, 0.0045), "Mat_SteelDark", segments=18, bevel_cap=0.0008))
    objs.append(add_cyl("pivot_pin", 0.0026, 0.0026, 0.0082, (0.006, 0.0, 0.0045), "Mat_SteelShaft", segments=14))

    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


def build_precision_tweezers(out_path: pathlib.Path) -> dict[str, Any]:
    reset_scene()
    objs = []
    # Curved fine-tip ESD stainless tweezers (~120 mm): matte black ESD shanks + polished curved silver tips
    for sign, tag in ((-1.0, "a"), (1.0, "b")):
        shank_pts = [
            (-0.060, 0.0, 0.003),
            (-0.030, sign * 0.0042, 0.003),
            (0.012, sign * 0.0045, 0.003),
            (0.036, sign * 0.0022, 0.003),
        ]
        objs.append(add_tube_curve(f"tweezer_esd_{tag}", shank_pts, 0.0018, "Mat_RubberDark", bevel_res=3, curve_res=8))
        tip_pts = [
            (0.035, sign * 0.0022, 0.003),
            (0.048, sign * 0.0014, 0.0038),
            (0.058, sign * 0.0006, 0.0068),
        ]
        objs.append(add_tube_curve(f"tweezer_tip_{tag}", tip_pts, 0.0009, "Mat_SteelShaft", bevel_res=3, curve_res=6))

    objs.append(add_box("tweezer_weld", (0.014, 0.0036, 0.0042), (-0.056, 0.0, 0.003), "Mat_RubberDark", bevel=0.0005, bevel_segs=1))

    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


def build_deburr_sandpaper(out_path: pathlib.Path) -> dict[str, Any]:
    reset_scene()
    objs = []
    # Layered #220 brown + #400 slate sandpaper sheets on bench
    objs.append(add_box("sandpaper_220", (0.088, 0.058, 0.0018), (0.0, 0.004, 0.0009), "Mat_SandpaperCoarse", rot_deg=(0, 0, -4)))
    objs.append(add_box("sandpaper_400", (0.082, 0.052, 0.0018), (0.006, -0.004, 0.0028), "Mat_SandpaperFine", rot_deg=(0, 0, 7)))

    # Blue anodized hexagonal swivel deburring knife resting across the sandpaper
    objs.append(add_cyl("deburr_hex_handle", 0.0062, 0.0062, 0.092, (-0.012, 0.002, 0.0098), "Mat_HandleCyan", segments=6, rot_deg=(0, 90, 12), bevel_cap=0.0008))
    objs.append(add_cyl("deburr_collar", 0.0044, 0.0034, 0.012, (0.039, 0.0125, 0.0098), "Mat_SteelShaft", segments=14, rot_deg=(0, 90, 12)))
    blade_pts = [(0.044, 0.0135, 0.0098), (0.056, 0.016, 0.0098), (0.062, 0.010, 0.0098)]
    objs.append(add_tube_curve("deburr_blade", blade_pts, 0.0012, "Mat_SteelDark", bevel_res=3, curve_res=6))

    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


def build_safety_tape_marker(out_path: pathlib.Path) -> dict[str, Any]:
    reset_scene()
    objs = []
    # Red (12V Follower) + Blue (5V Leader) electrical tape rolls (hollow cylinders)
    for cx, name, mat_name in ((-0.030, "tape_red_12v", "Mat_Red12V"), (0.024, "tape_blue_5v", "Mat_Blue5V")):
        # Outer tape ring via torus/cylinder stack
        outer_r, inner_r, h = 0.024, 0.013, 0.018
        bm = bmesh.new()
        segs = 28
        top_o, top_i, bot_o, bot_i = [], [], [], []
        for s in range(segs):
            a = 2.0 * math.pi * s / segs
            ca, sa = math.cos(a), math.sin(a)
            bot_o.append(bm.verts.new((cx + outer_r * ca, 0.006 + outer_r * sa, 0.0)))
            top_o.append(bm.verts.new((cx + outer_r * ca, 0.006 + outer_r * sa, h)))
            bot_i.append(bm.verts.new((cx + inner_r * ca, 0.006 + inner_r * sa, 0.0)))
            top_i.append(bm.verts.new((cx + inner_r * ca, 0.006 + inner_r * sa, h)))
        for s in range(segs):
            sn = (s + 1) % segs
            bm.faces.new((bot_o[s], bot_o[sn], top_o[sn], top_o[s]))
            bm.faces.new((top_i[s], top_i[sn], bot_i[sn], bot_i[s]))
            bm.faces.new((top_o[s], top_o[sn], top_i[sn], top_i[s]))
            bm.faces.new((bot_i[s], bot_i[sn], bot_o[sn], bot_o[s]))
        objs.append(make_bmesh_obj(name, bm, mat_name, 40.0))
        # Cardboard core inside roll
        bm_c = bmesh.new()
        cr_o, cr_i = 0.0132, 0.0114
        to, ti, bo, bi = [], [], [], []
        for s in range(24):
            a = 2.0 * math.pi * s / 24
            ca, sa = math.cos(a), math.sin(a)
            bo.append(bm_c.verts.new((cx + cr_o * ca, 0.006 + cr_o * sa, 0.0)))
            to.append(bm_c.verts.new((cx + cr_o * ca, 0.006 + cr_o * sa, h)))
            bi.append(bm_c.verts.new((cx + cr_i * ca, 0.006 + cr_i * sa, 0.0)))
            ti.append(bm_c.verts.new((cx + cr_i * ca, 0.006 + cr_i * sa, h)))
        for s in range(24):
            sn = (s + 1) % 24
            bm_c.faces.new((bo[s], bo[sn], to[sn], to[s]))
            bm_c.faces.new((ti[s], ti[sn], bi[sn], bi[s]))
            bm_c.faces.new((to[s], to[sn], ti[sn], ti[s]))
            bm_c.faces.new((bi[s], bi[sn], bo[sn], bo[s]))
        objs.append(make_bmesh_obj(f"{name}_core", bm_c, "Mat_SilicaPack", 40.0))

    # Permanent marker pen lying in front of tape rolls
    objs.append(add_cyl("marker_barrel", 0.0060, 0.0056, 0.088, (-0.008, -0.026, 0.006), "Mat_AdapterWhite", segments=16, rot_deg=(0, 90, 6), bevel_cap=0.0008))
    objs.append(add_cyl("marker_cap", 0.0064, 0.0060, 0.036, (0.046, -0.020, 0.006), "Mat_ConnectorBlack", segments=16, rot_deg=(0, 90, 6), bevel_cap=0.0008))
    objs.append(add_box("marker_clip", (0.028, 0.0024, 0.0024), (0.044, -0.0265, 0.0095), "Mat_ConnectorBlack", rot_deg=(0, 0, 6)))

    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


def build_ipa_cleaning_kit(out_path: pathlib.Path) -> dict[str, Any]:
    reset_scene()
    objs = []
    # 99% IPA spray/pump bottle (translucent white bottle + blue label + spray trigger nozzle)
    objs.append(add_cyl("ipa_bottle", 0.022, 0.022, 0.068, (-0.028, 0.0, 0.034), "Mat_BottleWhite", segments=24, bevel_cap=0.003))
    objs.append(add_cyl("ipa_shoulder", 0.021, 0.009, 0.018, (-0.028, 0.0, 0.076), "Mat_BottleWhite", segments=22))
    objs.append(add_cyl("ipa_label", 0.0226, 0.0226, 0.034, (-0.028, 0.0, 0.036), "Mat_Blue5V", segments=24))
    objs.append(add_cyl("ipa_neck", 0.0095, 0.0095, 0.012, (-0.028, 0.0, 0.089), "Mat_HandleCyan", segments=16))
    objs.append(add_box("ipa_spray_head", (0.032, 0.014, 0.015), (-0.020, 0.0, 0.100), "Mat_HandleCyan", bevel=0.002, bevel_segs=1))
    objs.append(add_box("ipa_trigger", (0.006, 0.006, 0.016), (-0.009, 0.0, 0.088), "Mat_AdapterWhite", rot_deg=(0, -18, 0)))

    # Neatly folded cyan microfiber cloth stack beside bottle
    objs.append(add_box("cloth_layer_1", (0.064, 0.056, 0.008), (0.032, 0.0, 0.004), "Mat_ClothCyan", bevel=0.0025, bevel_segs=2))
    objs.append(add_box("cloth_layer_2", (0.060, 0.052, 0.007), (0.033, 0.001, 0.011), "Mat_ClothCyan", bevel=0.0025, bevel_segs=2, rot_deg=(0, 0, 3)))

    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


def build_filament_storage_bag(out_path: pathlib.Path) -> dict[str, Any]:
    reset_scene()
    objs = []
    # Resealable vacuum filament zip bag folded neatly (135 x 105 x 7 mm) + blue zip slider + silica gel sachet
    objs.append(add_box("zip_bag_body", (0.128, 0.098, 0.0065), (0.0, 0.0, 0.0033), "Mat_ZipBagFrosted", bevel=0.0022, bevel_segs=2))
    objs.append(add_box("zip_seal_track", (0.128, 0.006, 0.0085), (0.0, 0.041, 0.0043), "Mat_Blue5V", bevel=0.001, bevel_segs=1))
    objs.append(add_box("zip_slider_clip", (0.014, 0.011, 0.011), (0.036, 0.041, 0.0058), "Mat_HandleCyan", bevel=0.0014, bevel_segs=1))
    # Vacuum air valve circle on corner
    objs.append(add_cyl("air_valve", 0.011, 0.011, 0.0028, (-0.038, -0.024, 0.0072), "Mat_AdapterWhite", segments=18))
    objs.append(add_cyl("air_valve_center", 0.005, 0.005, 0.0034, (-0.038, -0.024, 0.0074), "Mat_Blue5V", segments=14))
    # Silica gel desiccant sachet resting on top
    objs.append(add_box("silica_sachet", (0.044, 0.032, 0.0075), (0.022, -0.010, 0.0098), "Mat_SilicaPack", bevel=0.0025, bevel_segs=2, rot_deg=(0, 0, -8)))
    objs.append(add_box("silica_stripe", (0.034, 0.008, 0.0080), (0.022, -0.010, 0.0099), "Mat_HandleOrange", rot_deg=(0, 0, -8)))

    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


def build_uvc_camera_32x32(out_path: pathlib.Path) -> dict[str, Any]:
    reset_scene()
    objs = []
    # 32x32 mm board-level UVC USB camera module + M12 threaded lens barrel + coated optical glass
    objs.append(add_box("cam_pcb", (0.032, 0.032, 0.0018), (0.0, 0.0, 0.0009), "Mat_CameraPCB", bevel=0.0004, bevel_segs=1))
    # 4 corner mounting pads
    for sx in (-0.0135, 0.0135):
        for sy in (-0.0135, 0.0135):
            objs.append(add_cyl(f"pad_{sx:+.3f}_{sy:+.3f}", 0.0020, 0.0020, 0.0022, (sx, sy, 0.0011), "Mat_BrassSpline", segments=10))
    # M12 lens holder base + stepped barrel + glossy blue-coated glass lens element
    objs.append(add_box("lens_mount", (0.016, 0.016, 0.008), (0.0, 0.0, 0.0058), "Mat_ConnectorBlack", bevel=0.0008, bevel_segs=1))
    objs.append(add_cyl("lens_barrel_mid", 0.0072, 0.0070, 0.009, (0.0, 0.0, 0.0135), "Mat_ServoBody", segments=22, bevel_cap=0.0005))
    objs.append(add_cyl("lens_barrel_front", 0.0084, 0.0080, 0.0055, (0.0, 0.0, 0.020), "Mat_ConnectorBlack", segments=22, bevel_cap=0.0006))
    objs.append(add_cyl("lens_glass", 0.0058, 0.0054, 0.0020, (0.0, 0.0, 0.0222), "Mat_LensGlass", segments=20, bevel_cap=0.0006))
    # White 4-pin USB JST header on back edge
    objs.append(add_box("usb_header", (0.009, 0.0045, 0.004), (0.0, -0.0125, 0.0038), "Mat_ConnectorWhite", bevel=0.0003, bevel_segs=1))

    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


def build_threadlocker_bottle(out_path: pathlib.Path) -> dict[str, Any]:
    reset_scene()
    objs = []
    # Vibra-Tite VC-3 plastic-safe threadlocker applicator bottle (~78 mm tall)
    objs.append(add_cyl("vc3_body", 0.0125, 0.0120, 0.044, (0.0, 0.0, 0.022), "Mat_HandleOrange", segments=20, bevel_cap=0.002))
    objs.append(add_cyl("vc3_label", 0.0129, 0.0126, 0.024, (0.0, 0.0, 0.022), "Mat_Blue5V", segments=20))
    objs.append(add_cyl("vc3_collar", 0.0105, 0.0085, 0.010, (0.0, 0.0, 0.048), "Mat_ConnectorBlack", segments=18))
    objs.append(add_cyl("vc3_nozzle", 0.0058, 0.0018, 0.022, (0.0, 0.0, 0.064), "Mat_AdapterWhite", segments=16))

    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


def build_kr_plug_adapter(out_path: pathlib.Path) -> dict[str, Any]:
    reset_scene()
    objs = []
    # Type C/F grounded AC regional plug adapter (44 x 44 x 48 mm) lying neatly with metallic round prongs visible
    objs.append(add_box("adapter_body", (0.042, 0.042, 0.036), (0.0, 0.0, 0.018), "Mat_AdapterWhite", bevel=0.0055, bevel_segs=2))
    objs.append(add_cyl("plug_face", 0.018, 0.018, 0.010, (0.024, 0.0, 0.018), "Mat_AdapterWhite", segments=22, rot_deg=(0, 90, 0), bevel_cap=0.0015))
    # Twin Type-F round metallic prongs (19 mm center spacing, 4.8 mm diameter)
    objs.append(add_cyl("prong_a", 0.0024, 0.0024, 0.019, (0.038, -0.0095, 0.018), "Mat_SteelShaft", segments=14, rot_deg=(0, 90, 0), bevel_cap=0.0005))
    objs.append(add_cyl("prong_b", 0.0024, 0.0024, 0.019, (0.038, 0.0095, 0.018), "Mat_SteelShaft", segments=14, rot_deg=(0, 90, 0), bevel_cap=0.0005))
    # Top & bottom metallic grounding clips
    objs.append(add_box("ground_top", (0.012, 0.004, 0.0025), (0.024, 0.0, 0.0365), "Mat_BrassSpline"))
    objs.append(add_box("ground_bot", (0.012, 0.004, 0.0025), (0.024, 0.0, 0.0015), "Mat_BrassSpline"))
    # Recessed universal front socket slot indicators on -X face
    objs.append(add_box("slot_l", (0.002, 0.0032, 0.009), (-0.0212, -0.007, 0.020), "Mat_ConnectorBlack"))
    objs.append(add_box("slot_r", (0.002, 0.0032, 0.009), (-0.0212, 0.007, 0.020), "Mat_ConnectorBlack"))

    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


def build_servo_horn_set(out_path: pathlib.Path) -> dict[str, Any]:
    reset_scene()
    objs = []
    # Pair of STS3215 circular drive horn (aluminum silver) + rear idler horn (dark anodized) arrayed neatly
    for idx, (cx, cy, mat_disc, mat_hub) in enumerate([
        (-0.015, -0.008, "Mat_HornAluminum", "Mat_BrassSpline"),
        (0.015, -0.008, "Mat_ServoCollar", "Mat_SteelShaft"),
        (-0.015, 0.018, "Mat_HornAluminum", "Mat_BrassSpline"),
        (0.015, 0.018, "Mat_ServoCollar", "Mat_SteelShaft"),
    ]):
        objs.append(add_cyl(f"horn_disc_{idx}", 0.010, 0.010, 0.0026, (cx, cy, 0.0013), mat_disc, segments=22, bevel_cap=0.0004))
        objs.append(add_cyl(f"horn_hub_{idx}", 0.0042, 0.0042, 0.0048, (cx, cy, 0.0026), mat_hub, segments=16, bevel_cap=0.0004))
        for k in range(4):
            a = math.radians(k * 90.0 + 45.0)
            objs.append(add_cyl(
                f"horn_hole_{idx}_{k}",
                0.0014,
                0.0014,
                0.0030,
                (cx + 0.0070 * math.cos(a), cy + 0.0070 * math.sin(a), 0.0015),
                "Mat_ConnectorBlack",
                segments=10,
            ))

    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


def build_desk_protector_pads(out_path: pathlib.Path) -> dict[str, Any]:
    reset_scene()
    objs = []
    # 4 cut-to-size anti-slip dark charcoal EVA/silicone clamp pad strips fanned neatly
    for i in range(4):
        z = 0.0018 + i * 0.0034
        dx = (i - 1.5) * 0.005
        dy = (i - 1.5) * 0.003
        objs.append(add_box(f"eva_pad_{i}", (0.054, 0.034, 0.0030), (dx, dy, z), "Mat_EvaFoam", bevel=0.0006, bevel_segs=1, rot_deg=(0, 0, (i - 1.5) * 6.0)))

    normalize_ground(objs, center_xy=True, ground_z=True)
    return export_selected_glb(objs, out_path)


# ==============================================================================
# 5. Studio Contact Sheet Render (All Non-Printed BOM GLBs side-by-side)
# ==============================================================================

def render_contact_sheet(glb_dir: pathlib.Path, glb_names: list[str], sheet_path: pathlib.Path) -> None:
    reset_scene()
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_EEVEE"
    scene.render.resolution_x = 1920
    scene.render.resolution_y = 1080
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    scene.view_settings.view_transform = "AgX"

    # Neutral studio backdrop sweep
    sweep = add_box("studio_floor", (2.6, 1.8, 0.02), (0.0, 0.0, -0.01), "Mat_SpoolFrameSilver")
    sweep_mat = bpy.data.materials.new("StudioFloor")
    if not sweep_mat.node_tree:
        sweep_mat.use_nodes = True
    bsdf = sweep_mat.node_tree.nodes.get("Principled BSDF")
    bsdf.inputs["Base Color"].default_value = (0.11, 0.13, 0.16, 1.0)
    bsdf.inputs["Roughness"].default_value = 0.80
    sweep.data.materials[0] = sweep_mat

    # Arrange all BOM GLBs on a clean 7-column x 6-row grid
    cols = 7
    spacing_x = 0.24
    spacing_y = 0.22
    rows = math.ceil(len(glb_names) / cols)
    for idx, fname in enumerate(glb_names):
        r = idx // cols
        c = idx % cols
        gx = (c - (cols - 1) * 0.5) * spacing_x
        gy = ((rows - 1) * 0.5 - r) * spacing_y

        before = set(bpy.data.objects)
        bpy.ops.import_scene.gltf(filepath=str(glb_dir / fname))
        added = [o for o in bpy.data.objects if o not in before]
        roots = [o for o in added if o.parent is None]
        meshes = [o for o in added if o.type == "MESH"]
        mins, maxs = get_world_bbox(meshes)
        # Scale oversized items slightly only if they exceed cell footprint, keeping relative sizes clear
        span = max(maxs.x - mins.x, maxs.y - mins.y, 1e-4)
        cell_scale = min(1.0, 0.19 / span)
        cx = 0.5 * (mins.x + maxs.x)
        cy = 0.5 * (mins.y + maxs.y)
        for root in roots:
            root.scale *= cell_scale
            root.location = Vector((
                (root.location.x - cx) * cell_scale + gx,
                (root.location.y - cy) * cell_scale + gy,
                (root.location.z - mins.z) * cell_scale,
            ))

    # 3-point studio lighting (warm key, cool fill, crisp rim)
    world = bpy.data.worlds.new("StudioWorld")
    if not world.node_tree:
        world.use_nodes = True
    bg = world.node_tree.nodes.get("Background")
    if bg:
        bg.inputs["Color"].default_value = (0.09, 0.11, 0.14, 1.0)
        bg.inputs["Strength"].default_value = 0.75
    scene.world = world

    def add_area_light(name: str, loc: tuple[float, float, float], target: tuple[float, float, float], energy: float, size: float, color: tuple[float, float, float]) -> None:
        ldata = bpy.data.lights.new(name=name, type="AREA")
        ldata.energy = energy
        ldata.size = size
        ldata.color = color
        lobj = bpy.data.objects.new(name=name, object_data=ldata)
        bpy.context.collection.objects.link(lobj)
        lobj.location = Vector(loc)
        direction = Vector(target) - Vector(loc)
        lobj.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()

    add_area_light("KeyLight", (1.3, -1.4, 2.0), (0.0, 0.0, 0.02), 260.0, 1.4, (1.0, 0.97, 0.93))
    add_area_light("FillLight", (-1.5, -0.8, 1.5), (0.0, 0.0, 0.02), 120.0, 1.8, (0.80, 0.90, 1.0))
    add_area_light("RimLight", (0.0, 1.8, 1.4), (0.0, 0.0, 0.02), 140.0, 1.6, (0.95, 0.98, 1.0))

    # Elevated 3/4 hero camera framing the entire grid
    cdata = bpy.data.cameras.new("SheetCam")
    cdata.lens = 42.0
    cobj = bpy.data.objects.new("SheetCam", cdata)
    bpy.context.collection.objects.link(cobj)
    cobj.location = Vector((0.0, -1.65, 1.55))
    cobj.rotation_euler = (Vector((0.0, -0.02, 0.02)) - cobj.location).to_track_quat("-Z", "Y").to_euler()
    scene.camera = cobj

    sheet_path.parent.mkdir(parents=True, exist_ok=True)
    scene.render.filepath = str(sheet_path)
    bpy.ops.render.render(write_still=True)
    if not sheet_path.is_file() or sheet_path.stat().st_size == 0:
        raise RuntimeError(f"Contact sheet render failed to write {sheet_path}")


# ==============================================================================
# 6. Pipeline Orchestrator
# ==============================================================================

def _grid_placements(
    xs: list[float],
    ys: list[float],
    z: float,
    rx: float = 90.0,
    rz_step: float = 27.0,
) -> list[tuple[float, float, float, float, float, float]]:
    pts = []
    idx = 0
    for x in xs:
        for y in ys:
            pts.append((x, y, z, rx, 0.0, (idx * rz_step) % 360.0))
            idx += 1
    return pts


def run_pipeline(mmcad_dir: pathlib.Path, cq_dir: pathlib.Path, out_dir: pathlib.Path, sheet_path: pathlib.Path | None) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    reports: list[dict[str, Any]] = []

    # --- Track 1: mmcad 0.4.1 imports + calibrated multi-material PBR ---
    servo_mats_12v = {
        "servo_body": "Mat_ServoBody",
        "bearing_collar": "Mat_ServoCollar",
        "spline_shaft": "Mat_BrassSpline",
        "connector_housing": "Mat_ConnectorWhite",
        "voltage_label": "Mat_Red12V",
        "idler_boss": "Mat_SteelShaft",
    }
    servo_mats_7v4 = dict(servo_mats_12v, voltage_label="Mat_Blue5V")
    # Preserve exact URDF X/Y origin on servo so spline sits at +0.0125 m X!
    reports.append(build_mmcad_asset(mmcad_dir / "sts3215_servo.glb", servo_mats_12v, out_dir / "sts3215_servo_12v.glb", center_xy=False, ground_z=True))
    reports.append(build_mmcad_asset(mmcad_dir / "sts3215_servo.glb", servo_mats_7v4, out_dir / "sts3215_servo_7v4.glb", center_xy=False, ground_z=True))

    seeed_mats = {
        "pcb_board": "Mat_SeeedPCB",
        "dc_jack": "Mat_ConnectorBlack",
        "dc_center_pin": "Mat_SteelShaft",
        "usbc_shell": "Mat_UsbCMetal",
        "header_left": "Mat_ConnectorWhite",
        "header_right": "Mat_ConnectorWhite",
        "header_pins": "Mat_BrassSpline",
        "ic_chips": "Mat_IcPackage",
        "cap_can": "Mat_SteelShaft",
    }
    reports.append(build_mmcad_asset(mmcad_dir / "seeed_driver_board.glb", seeed_mats, out_dir / "seeed_driver_board.glb"))

    psu_mats_12v = {
        "brick_body": "Mat_PsuBody",
        "ac_inlet": "Mat_ConnectorBlack",
        "ac_pins": "Mat_BrassSpline",
        "strain_relief": "Mat_RubberDark",
        "voltage_band": "Mat_Red12V",
        "status_led": "Mat_LedGreen",
    }
    psu_mats_5v = dict(psu_mats_12v, voltage_band="Mat_Blue5V")
    reports.append(build_mmcad_asset(mmcad_dir / "psu_brick.glb", psu_mats_12v, out_dir / "psu_12v_brick.glb"))
    reports.append(build_mmcad_asset(mmcad_dir / "psu_brick.glb", psu_mats_5v, out_dir / "psu_5v_brick.glb"))

    reports.append(build_mmcad_asset(mmcad_dir / "pla_spool.glb", {"spool_frame": "Mat_SpoolFrameDark", "filament_coil": "Mat_PLAWhite"}, out_dir / "pla_spool_white.glb"))
    reports.append(build_mmcad_asset(mmcad_dir / "pla_spool.glb", {"spool_frame": "Mat_SpoolFrameSilver", "filament_coil": "Mat_PLABlack"}, out_dir / "pla_spool_black.glb"))
    reports.append(build_mmcad_asset(mmcad_dir / "pla_spool.glb", {"spool_frame": "Mat_SpoolFrameSilver", "filament_coil": "Mat_PLASupport"}, out_dir / "pla_spool_support.glb"))

    strip_mats = {
        "strip_housing": "Mat_StripBody",
        "rocker_switches": "Mat_RockerRed",
        "master_switch": "Mat_RockerRed",
        "ground_clips": "Mat_SteelShaft",
        "cord_boot": "Mat_RubberDark",
    }
    reports.append(build_mmcad_asset(mmcad_dir / "power_strip.glb", strip_mats, out_dir / "power_strip.glb"))

    scraper_mats = {
        "scraper_handle": "Mat_ScraperHandle",
        "blade_clamp": "Mat_RubberDark",
        "blade_wedge": "Mat_ScraperBlade",
    }
    reports.append(build_mmcad_asset(mmcad_dir / "bed_scraper.glb", scraper_mats, out_dir / "bed_scraper.glb"))

    reports.append(build_mmcad_asset(mmcad_dir / "fastener_tray.glb", {"tray_body": "Mat_TrayAnodized", "mag_base": "Mat_RubberDark"}, out_dir / "fastener_tray.glb"))

    # --- Track 2: CadQuery 2.8.0 precision tools & fastener assemblies ---
    reports.append(build_cadquery_tool(
        cq_dir,
        [
            ("screwdriver_phillips_handle", "Mat_HandleCyan"),
            ("screwdriver_phillips_cap", "Mat_RubberDark"),
            ("screwdriver_phillips_shaft", "Mat_SteelShaft"),
        ],
        out_dir / "screwdriver_phillips.glb",
    ))
    reports.append(build_cadquery_tool(
        cq_dir,
        [
            ("table_clamp_frame", "Mat_ClampBody"),
            ("table_clamp_spindle", "Mat_SteelShaft"),
            ("table_clamp_pad", "Mat_RubberDark"),
        ],
        out_dir / "table_clamp.glb",
    ))
    reports.append(build_cadquery_tool(
        cq_dir,
        [
            ("flush_cutter_jaws", "Mat_SteelDark"),
            ("flush_cutter_grips", "Mat_HandleCyan"),
            ("flush_cutter_spring", "Mat_SteelShaft"),
        ],
        out_dir / "flush_cutter.glb",
    ))
    reports.append(build_cadquery_tool(
        cq_dir,
        [
            ("multimeter_holster", "Mat_MeterYellow"),
            ("multimeter_body", "Mat_MeterBody"),
            ("multimeter_lcd", "Mat_MeterLCD"),
            ("multimeter_dial", "Mat_ConnectorBlack"),
            ("multimeter_jacks_red", "Mat_Red12V"),
            ("multimeter_jacks_dark", "Mat_ConnectorBlack"),
        ],
        out_dir / "multimeter.glb",
    ))

    # Fastener tray kits (combining mmcad magnetic tray + CadQuery shared-mesh fasteners)
    reports.append(build_fastener_tray_kit(
        mmcad_dir, cq_dir, out_dir / "fastener_board_standoffs.glb",
        tray_scale=(0.68, 0.72, 0.75), tray_mat="Mat_TrayAnodized",
        fastener_specs=[
            ("fastener_brass_standoff", "Mat_BrassSpline", _grid_placements([-0.022, -0.010], [-0.012, -0.004, 0.004, 0.012], 0.0045, rx=0.0, rz_step=15.0)),
            ("fastener_m2x6_screw", "Mat_SteelShaft", _grid_placements([0.009, 0.020], [-0.012, -0.004, 0.004, 0.012], 0.0055, rx=90.0, rz_step=35.0)),
        ],
    ))
    reports.append(build_fastener_tray_kit(
        mmcad_dir, cq_dir, out_dir / "fastener_m3x6_kit.glb",
        tray_scale=(0.76, 0.78, 0.80), tray_mat="Mat_TrayAnodized",
        fastener_specs=[
            ("fastener_m3x6_screw", "Mat_SteelShaft", _grid_placements([-0.024, -0.012, 0.012, 0.024], [-0.014, -0.005, 0.006, 0.015], 0.0062, rx=90.0, rz_step=41.0)),
        ],
    ))
    reports.append(build_fastener_tray_kit(
        mmcad_dir, cq_dir, out_dir / "fastener_m2_kit.glb",
        tray_scale=(0.72, 0.74, 0.78), tray_mat="Mat_ServoCollar",
        fastener_specs=[
            ("fastener_m2x6_screw", "Mat_BlackOxide", _grid_placements([-0.022, -0.011, 0.011, 0.022], [-0.013, -0.004, 0.005, 0.014], 0.0058, rx=90.0, rz_step=33.0)),
        ],
    ))
    reports.append(build_fastener_tray_kit(
        mmcad_dir, cq_dir, out_dir / "fastener_spare_m3x6.glb",
        tray_scale=(0.90, 0.90, 0.90), tray_mat="Mat_TrayAnodized",
        fastener_specs=[
            ("fastener_m3x6_screw", "Mat_SteelShaft", _grid_placements([-0.030, -0.018, -0.008, 0.008, 0.018, 0.030], [-0.016, -0.006, 0.006, 0.016], 0.0065, rx=90.0, rz_step=29.0)),
        ],
    ))
    reports.append(build_fastener_tray_kit(
        mmcad_dir, cq_dir, out_dir / "fastener_spare_m2.glb",
        tray_scale=(0.90, 0.90, 0.90), tray_mat="Mat_TrayAnodized",
        fastener_specs=[
            ("fastener_m2x6_screw", "Mat_SteelShaft", _grid_placements([-0.030, -0.019, -0.009], [-0.016, -0.006, 0.006, 0.016], 0.0060, rx=90.0, rz_step=37.0)),
            ("fastener_m2x6_screw", "Mat_BlackOxide", _grid_placements([0.009, 0.019, 0.030], [-0.016, -0.006, 0.006, 0.016], 0.0060, rx=90.0, rz_step=47.0)),
        ],
    ))
    reports.append(build_fastener_cluster(
        cq_dir, out_dir / "fastener_m3x8_cam.glb",
        "fastener_m3x8_screw", "Mat_SteelShaft",
        _grid_placements([-0.012, 0.0, 0.012], [-0.006, 0.006], 0.0055, rx=90.0, rz_step=25.0),
    ))
    reports.append(build_fastener_cluster(
        cq_dir, out_dir / "fastener_m3_hex_nut.glb",
        "fastener_m3_hex_nut", "Mat_SteelShaft",
        _grid_placements([-0.011, 0.0, 0.011], [-0.006, 0.006], 0.0024, rx=0.0, rz_step=20.0),
    ))

    # --- Track 3: Blender 5.x native PBR flexible / accessory models ---
    reports.append(build_usb_c_cable(out_dir / "usb_c_cable.glb"))
    reports.append(build_dc_pigtail_cable(out_dir / "dc_pigtail_cable.glb"))
    reports.append(build_servo_3pin_cable(out_dir / "servo_3pin_cable.glb"))
    reports.append(build_cable_ties(out_dir / "cable_ties.glb"))
    reports.append(build_flathead_screwdriver(out_dir / "flathead_screwdriver.glb"))
    reports.append(build_needle_nose_pliers(out_dir / "needle_nose_pliers.glb"))
    reports.append(build_precision_tweezers(out_dir / "precision_tweezers.glb"))
    reports.append(build_deburr_sandpaper(out_dir / "deburr_sandpaper.glb"))
    reports.append(build_safety_tape_marker(out_dir / "safety_tape_marker.glb"))
    reports.append(build_ipa_cleaning_kit(out_dir / "ipa_cleaning_kit.glb"))
    reports.append(build_filament_storage_bag(out_dir / "filament_storage_bag.glb"))
    reports.append(build_uvc_camera_32x32(out_dir / "uvc_camera_32x32.glb"))
    reports.append(build_threadlocker_bottle(out_dir / "threadlocker_bottle.glb"))
    reports.append(build_kr_plug_adapter(out_dir / "kr_plug_adapter.glb"))
    reports.append(build_servo_horn_set(out_dir / "servo_horn_set.glb"))
    reports.append(build_desk_protector_pads(out_dir / "desk_protector_pads.glb"))

    total_bytes = sum(r["bytes"] for r in reports)
    total_tris = sum(r["tris"] for r in reports)
    summary = {
        "ok": True,
        "blender_version": bpy.app.version_string,
        "asset_count": len(reports),
        "total_bytes": total_bytes,
        "total_mb": round(total_bytes / 1e6, 3),
        "total_tris": total_tris,
        "assets": reports,
    }

    if total_bytes > 5_000_000:
        raise RuntimeError(f"Combined BOM GLB size {total_bytes / 1e6:.2f} MB exceeds 5.0 MB budget")

    if sheet_path is not None:
        render_contact_sheet(out_dir, [r["file"] for r in reports], sheet_path)
        summary["contact_sheet"] = str(sheet_path)
        summary["contact_sheet_bytes"] = sheet_path.stat().st_size

    # Write machine-readable bounds manifest alongside staging intermediates
    manifest_out = mmcad_dir.parent / "bom_glb_manifest.json"
    manifest_out.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")

    print("=== BOM GLB BUILD & RE-READ VERIFICATION ===")
    for r in reports:
        print(
            f"  {r['file']:32s}  {r['bytes']:7d} B  {r['tris']:5d} tris  "
            f"size_m={r['size_m']}  y_min={r['min_m'][1]:+.4f}  mats={len(r['materials'])}"
        )
    print(
        f"TOTAL: {len(reports)} assets | {total_bytes / 1e6:.2f} MB (< 5.0 MB budget) | "
        f"{total_tris} tris | manifest -> {manifest_out}"
    )


def main() -> int:
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    parser = argparse.ArgumentParser(description="Build multi-material SO-101 BOM GLB assets in Blender 5.x.")
    parser.add_argument("--mmcad-dir", type=pathlib.Path, required=True)
    parser.add_argument("--cadquery-dir", type=pathlib.Path, required=True)
    parser.add_argument("--out-dir", type=pathlib.Path, required=True)
    parser.add_argument("--sheet", type=pathlib.Path, default=None)
    args = parser.parse_args(argv)
    run_pipeline(args.mmcad_dir.resolve(), args.cadquery_dir.resolve(), args.out_dir.resolve(), args.sheet.resolve() if args.sheet else None)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
