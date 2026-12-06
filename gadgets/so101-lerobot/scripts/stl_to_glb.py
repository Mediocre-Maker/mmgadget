#!/usr/bin/env python3
"""Pure-stdlib Binary STL to glTF 2.0 (.glb) converter for SO-101 web meshes.

Converts vendored millimeter Z-up binary STLs into compact meter Y-up binary
glTF 2.0 (.glb) files with crease-angle normal welding (no external packages,
no GPL/LGPL tools).

Transform applied to every vertex (mm -> m, Z-up -> Y-up via Rx(-90 deg)):
    (x_mm, y_mm, z_mm) -> (x_mm * 0.001, z_mm * 0.001, -y_mm * 0.001)
"""

from __future__ import annotations

import argparse
import collections
import json
import math
import pathlib
import struct
import sys
from typing import Dict, List, Tuple

SCALE_MM_TO_M = 0.001
CREASE_ANGLE_DEG = 35.0
CREASE_COS = math.cos(math.radians(CREASE_ANGLE_DEG))
POS_QUANT = 1_000_000  # 1e-6 m = 1 micrometer
NORM_QUANT = 10_000

DEFAULT_PARTS = [
    "cad/meshes/parts/Base_SO101.stl",
    "cad/meshes/parts/Base_motor_holder_SO101.stl",
    "cad/meshes/parts/Motor_holder_SO101_Base.stl",
    "cad/meshes/parts/Motor_holder_SO101_Wrist.stl",
    "cad/meshes/parts/Rotation_Pitch_SO101.stl",
    "cad/meshes/parts/Upper_arm_SO101.stl",
    "cad/meshes/parts/Under_arm_SO101.stl",
    "cad/meshes/parts/Wrist_Roll_Pitch_SO101.stl",
    "cad/meshes/parts/Seeedstudio_Mounting_Plate_SO101.stl",
    "cad/meshes/parts/Wrist_Roll_Follower_SO101.stl",
    "cad/meshes/parts/Moving_Jaw_SO101.stl",
    "cad/meshes/parts/Wrist_Roll_SO101.stl",
    "cad/meshes/parts/Handle_SO101.stl",
    "cad/meshes/parts/Trigger_SO101.stl",
    "cad/meshes/optional/mount_helper_v2.stl",
    "cad/meshes/optional/SO-ARM101_camera_wrist_mount.stl",
    "cad/meshes/gauges/Gauge_0.STL",
]


def _normalize(x: float, y: float, z: float) -> Tuple[float, float, float]:
    length = math.sqrt(x * x + y * y + z * z)
    if length < 1e-12:
        return (0.0, 1.0, 0.0)
    inv = 1.0 / length
    return (x * inv, y * inv, z * inv)


def _read_binary_stl(path: pathlib.Path) -> List[Tuple[Tuple[float, float, float], ...]]:
    data = path.read_bytes()
    if len(data) < 84:
        raise ValueError(f"{path}: file too short for binary STL ({len(data)} bytes)")
    tri_count = struct.unpack_from("<I", data, 80)[0]
    expected = 84 + tri_count * 50
    if len(data) != expected:
        raise ValueError(
            f"{path}: binary STL size mismatch (got {len(data)}, expected {expected})"
        )

    triangles: List[Tuple[Tuple[float, float, float], ...]] = []
    off = 84
    s = SCALE_MM_TO_M
    unpack = struct.Struct("<12fH").unpack_from
    for _ in range(tri_count):
        (_, _, _, x0, y0, z0, x1, y1, z1, x2, y2, z2, _) = unpack(data, off)
        off += 50
        # Rx(-90 deg) Z-up -> Y-up right-handed rotation + mm -> m
        p0 = (x0 * s, z0 * s, -y0 * s)
        p1 = (x1 * s, z1 * s, -y1 * s)
        p2 = (x2 * s, z2 * s, -y2 * s)
        # Compute face normal
        ux, uy, uz = p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]
        vx, vy, vz = p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]
        nx = uy * vz - uz * vy
        ny = uz * vx - ux * vz
        nz = ux * vy - uy * vx
        if nx * nx + ny * ny + nz * nz < 1e-22:
            continue
        triangles.append((p0, p1, p2, _normalize(nx, ny, nz)))
    return triangles


def _weld_mesh(
    triangles: List[Tuple[Tuple[float, float, float], ...]],
) -> Tuple[List[Tuple[float, float, float]], List[Tuple[float, float, float]], List[int]]:
    # Group incident face normals per quantized vertex position
    pos_normals: Dict[Tuple[int, int, int], List[Tuple[float, float, float]]] = (
        collections.defaultdict(list)
    )
    tri_keys: List[Tuple[Tuple[int, int, int], Tuple[int, int, int], Tuple[int, int, int]]] = []

    for p0, p1, p2, fn in triangles:
        k0 = (round(p0[0] * POS_QUANT), round(p0[1] * POS_QUANT), round(p0[2] * POS_QUANT))
        k1 = (round(p1[0] * POS_QUANT), round(p1[1] * POS_QUANT), round(p1[2] * POS_QUANT))
        k2 = (round(p2[0] * POS_QUANT), round(p2[1] * POS_QUANT), round(p2[2] * POS_QUANT))
        tri_keys.append((k0, k1, k2))
        pos_normals[k0].append(fn)
        pos_normals[k1].append(fn)
        pos_normals[k2].append(fn)

    vertex_map: Dict[Tuple[Tuple[int, int, int], Tuple[int, int, int]], int] = {}
    positions: List[Tuple[float, float, float]] = []
    normals: List[Tuple[float, float, float]] = []
    indices: List[int] = []

    for (p0, p1, p2, fn), (k0, k1, k2) in zip(triangles, tri_keys):
        for p, k in ((p0, k0), (p1, k1), (p2, k2)):
            sx = sy = sz = 0.0
            for cand in pos_normals[k]:
                if cand[0] * fn[0] + cand[1] * fn[1] + cand[2] * fn[2] >= CREASE_COS:
                    sx += cand[0]
                    sy += cand[1]
                    sz += cand[2]
            sn = _normalize(sx, sy, sz) if (sx * sx + sy * sy + sz * sz) > 1e-12 else fn
            nk = (round(sn[0] * NORM_QUANT), round(sn[1] * NORM_QUANT), round(sn[2] * NORM_QUANT))
            vkey = (k, nk)
            idx = vertex_map.get(vkey)
            if idx is None:
                idx = len(positions)
                vertex_map[vkey] = idx
                positions.append(p)
                normals.append(sn)
            indices.append(idx)

    return positions, normals, indices


def _pad4(buf: bytearray, pad_byte: int = 0) -> None:
    rem = len(buf) % 4
    if rem:
        buf.extend(bytes([pad_byte]) * (4 - rem))


def write_glb(
    out_path: pathlib.Path,
    mesh_name: str,
    positions: List[Tuple[float, float, float]],
    normals: List[Tuple[float, float, float]],
    indices: List[int],
) -> int:
    if not positions or not indices:
        raise ValueError(f"{mesh_name}: empty mesh")

    pos_min = [
        min(p[0] for p in positions),
        min(p[1] for p in positions),
        min(p[2] for p in positions),
    ]
    pos_max = [
        max(p[0] for p in positions),
        max(p[1] for p in positions),
        max(p[2] for p in positions),
    ]

    bin_buf = bytearray()

    # 0: Indices buffer view
    use_u16 = len(positions) <= 65535
    idx_component_type = 5123 if use_u16 else 5125  # UNSIGNED_SHORT / UNSIGNED_INT
    idx_fmt = "<H" if use_u16 else "<I"
    idx_offset = len(bin_buf)
    bin_buf.extend(struct.pack(f"<{len(indices)}{'H' if use_u16 else 'I'}", *indices))
    idx_byte_len = len(bin_buf) - idx_offset
    _pad4(bin_buf, 0)

    # 1: Positions buffer view
    pos_offset = len(bin_buf)
    flat_pos = [c for p in positions for c in p]
    bin_buf.extend(struct.pack(f"<{len(flat_pos)}f", *flat_pos))
    pos_byte_len = len(bin_buf) - pos_offset
    _pad4(bin_buf, 0)

    # 2: Normals buffer view
    norm_offset = len(bin_buf)
    flat_norm = [c for n in normals for c in n]
    bin_buf.extend(struct.pack(f"<{len(flat_norm)}f", *flat_norm))
    norm_byte_len = len(bin_buf) - norm_offset
    _pad4(bin_buf, 0)

    gltf = {
        "asset": {
            "version": "2.0",
            "generator": "mmgadget-stl-to-glb",
        },
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0, "name": mesh_name}],
        "materials": [
            {
                "name": "PLA_Default",
                "pbrMetallicRoughness": {
                    "baseColorFactor": [0.92, 0.92, 0.94, 1.0],
                    "metallicFactor": 0.05,
                    "roughnessFactor": 0.55,
                },
            }
        ],
        "meshes": [
            {
                "name": mesh_name,
                "primitives": [
                    {
                        "attributes": {
                            "POSITION": 1,
                            "NORMAL": 2,
                        },
                        "indices": 0,
                        "material": 0,
                        "mode": 4,
                    }
                ],
            }
        ],
        "buffers": [{"byteLength": len(bin_buf)}],
        "bufferViews": [
            {
                "buffer": 0,
                "byteOffset": idx_offset,
                "byteLength": idx_byte_len,
                "target": 34963,
            },
            {
                "buffer": 0,
                "byteOffset": pos_offset,
                "byteLength": pos_byte_len,
                "target": 34962,
            },
            {
                "buffer": 0,
                "byteOffset": norm_offset,
                "byteLength": norm_byte_len,
                "target": 34962,
            },
        ],
        "accessors": [
            {
                "bufferView": 0,
                "componentType": idx_component_type,
                "count": len(indices),
                "type": "SCALAR",
                "min": [0],
                "max": [len(positions) - 1],
            },
            {
                "bufferView": 1,
                "componentType": 5126,
                "count": len(positions),
                "type": "VEC3",
                "min": pos_min,
                "max": pos_max,
            },
            {
                "bufferView": 2,
                "componentType": 5126,
                "count": len(normals),
                "type": "VEC3",
            },
        ],
    }

    json_bytes = bytearray(json.dumps(gltf, separators=(",", ":")).encode("utf-8"))
    _pad4(json_bytes, 0x20)

    total_len = 12 + 8 + len(json_bytes) + 8 + len(bin_buf)
    glb = bytearray()
    glb.extend(struct.pack("<4sII", b"glTF", 2, total_len))
    glb.extend(struct.pack("<II", len(json_bytes), 0x4E4F534A))
    glb.extend(json_bytes)
    glb.extend(struct.pack("<II", len(bin_buf), 0x004E4942))
    glb.extend(bin_buf)

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_bytes(glb)
    return len(glb)


def convert_file(stl_path: pathlib.Path, out_path: pathlib.Path) -> Tuple[int, int, int]:
    tris = _read_binary_stl(stl_path)
    positions, normals, indices = _weld_mesh(tris)
    size = write_glb(out_path, stl_path.stem, positions, normals, indices)
    return len(tris), len(positions), size


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Convert vendored SO-101 binary STLs to compact Y-up meter GLB meshes."
    )
    parser.add_argument(
        "--gadget-dir",
        type=pathlib.Path,
        default=pathlib.Path(__file__).resolve().parent.parent,
        help="Path to gadgets/so101-lerobot directory",
    )
    parser.add_argument(
        "--out-dir",
        type=pathlib.Path,
        required=True,
        help="Output directory for generated .glb files",
    )
    args = parser.parse_args()

    gadget_dir: pathlib.Path = args.gadget_dir.resolve()
    out_dir: pathlib.Path = args.out_dir.resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    total_stl_bytes = 0
    total_glb_bytes = 0
    for rel in DEFAULT_PARTS:
        stl_path = gadget_dir / rel
        if not stl_path.is_file():
            sys.stderr.write(f"Missing STL: {stl_path}\n")
            return 1
        out_path = out_dir / f"{stl_path.stem}.glb"
        tris, verts, glb_size = convert_file(stl_path, out_path)
        stl_size = stl_path.stat().st_size
        total_stl_bytes += stl_size
        total_glb_bytes += glb_size
        ratio = (glb_size / stl_size) * 100.0 if stl_size else 0.0
        print(
            f"  {out_path.name:40s}  {tris:6d} tris -> {verts:6d} verts  "
            f"{glb_size:7d} B ({ratio:4.1f}% of STL)"
        )

    print(
        f"Converted {len(DEFAULT_PARTS)} STLs ({total_stl_bytes / 1e6:.2f} MB) -> "
        f"GLBs ({total_glb_bytes / 1e6:.2f} MB) in {out_dir}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
