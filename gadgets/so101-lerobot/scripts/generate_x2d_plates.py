#!/usr/bin/env python3
"""Clean-room Bambu Lab X2D + AMS plated 3MF generator and preview renderer.

Generates 5 individual single-plate `.3mf` files, 1 combined 5-plate Bambu Studio
`.3mf` project (`SO101_X2D_AllPlates.3mf`), and 5 high-resolution dual-view
(top-down orthographic + isometric 3D shaded) preview PNGs strictly from the
20 vendored Apache-2.0 SO-101 binary STLs under `cad/meshes/`.

Dependencies: Python 3 stdlib + NumPy + Matplotlib (strictly permissive licenses).
License: MIT
"""

from __future__ import annotations

import argparse
import dataclasses
import hashlib
import json
import math
import pathlib
import struct
import sys
import uuid
import xml.etree.ElementTree as ET
import zipfile
from typing import Any, Dict, List, Optional, Sequence, Tuple

import matplotlib

matplotlib.use("Agg")
import matplotlib.patches as mpatches
import matplotlib.pyplot as plt
from matplotlib.collections import PolyCollection
import numpy as np

# ---------------------------------------------------------------------------
# Bambu Lab X2D + AMS Bed & Multi-Plate Geometry Constants (millimeters)
# ---------------------------------------------------------------------------
BED_WIDTH_MM = 256.0
BED_DEPTH_MM = 256.0
BED_HEIGHT_MM = 256.0

# Dual-nozzle X2D safe build envelope (235.5 x 256.0 x 256.0 mm)
X2D_SAFE_WIDTH_MM = 235.5
X2D_SAFE_DEPTH_MM = 256.0
X2D_SAFE_HEIGHT_MM = 256.0
X2D_CENTERED_X_MIN = (BED_WIDTH_MM - X2D_SAFE_WIDTH_MM) / 2.0  # 10.25 mm
X2D_CENTERED_X_MAX = BED_WIDTH_MM - X2D_CENTERED_X_MIN  # 245.75 mm

# Minimum required outer margin and inter-part XY clearance
MIN_OUTER_MARGIN_MM = 5.0
MIN_INTER_PART_CLEARANCE_MM = 5.0
TARGET_INTER_PART_GAP_MM = 8.0

# Bambu Studio PartPlateList stride = bed_size * (1 + 0.2) = 307.2 mm
BAMBU_PLATE_STRIDE_MM = BED_WIDTH_MM * 1.2  # 307.2 mm
BAMBU_PLATE_COLS = 9

# Deterministic ZIP timestamp (2026-01-01 00:00:00) for reproducible builds
FIXED_ZIP_DATE = (2026, 1, 1, 0, 0, 0)

# ---------------------------------------------------------------------------
# Exact Optimal "Place on Face" Orientations for All 20 Unique Vendored STLs
# ---------------------------------------------------------------------------
# Each entry maps the STL relative path (under gadgets/so101-lerobot/) to:
#   - down_normal: exact outward normal vector in STL space rotated to (0, 0, -1)
#   - rationale: geometric & DFM engineering rationale (bed area, stability, overhangs, strength)
PART_ORIENTATIONS: Dict[str, Dict[str, Any]] = {
    "cad/meshes/gauges/Gauge_0.STL": {
        "down_normal": (0.0, 0.0, -1.0),
        "rationale": "Identity (Z-up): full flat 380 mm2 base, 0.0% overhang, Z=10.0 mm, tolerance markings upright.",
    },
    "cad/meshes/gauges/Gauge_tight_1.STL": {
        "down_normal": (0.0, 0.0, -1.0),
        "rationale": "Identity (Z-up): full flat 387 mm2 base, 0.0% overhang, Z=10.0 mm, tolerance markings upright.",
    },
    "cad/meshes/gauges/Lego_Size_Test_02_zero.STL": {
        "down_normal": (0.0, 0.0, -1.0),
        "rationale": "Identity (Z-up): flat 247 mm2 base, 0.0% overhang, Z=10.0 mm, embossed '0' marking facing up.",
    },
    "cad/meshes/gauges/Lego_Size_Test_02_minuspoint1.STL": {
        "down_normal": (0.0, 0.0, -1.0),
        "rationale": "Identity (Z-up): flat 246 mm2 base, 0.0% overhang, Z=10.0 mm, embossed '-0.1' marking facing up.",
    },
    "cad/meshes/parts/Base_SO101.stl": {
        "down_normal": (0.0, 0.0, -1.0),
        "rationale": "Identity (Z-up): wide circular mounting flange on bed (1609 mm2, COM margin +19.1 mm), only 1.6% overhang (~0.2 cm3 support vs ~80 cm3 sideways).",
    },
    "cad/meshes/parts/Upper_arm_SO101.stl": {
        "down_normal": (0.0, -1.0, 0.0),
        "rationale": "Rx(+90 deg): wide flat arm side down (3888 mm2), 5.7% overhang, Z=24.5 mm, continuous XY layer paths along arm span for maximum bending strength.",
    },
    "cad/meshes/parts/Under_arm_SO101.stl": {
        "down_normal": (0.0, 1.0, 0.0),
        "rationale": "Rx(-90 deg): wide flat arm side down (2658 mm2), 6.2% overhang (half of opposite face), Z=24.0 mm, continuous XY layer paths along forearm span.",
    },
    "cad/meshes/parts/Rotation_Pitch_SO101.stl": {
        "down_normal": (-1.0, 0.0, 0.0),
        "rationale": "Ry(-90 deg): largest flat yoke face down (2363 mm2), minimal 5.6% overhang, stable 59.8 mm height.",
    },
    "cad/meshes/parts/Handle_SO101.stl": {
        "down_normal": (0.0, -1.0, 0.0),
        "rationale": "Rx(+90 deg): flat grip flank down (1613 mm2), lowest steep overhang, Z=25.0 mm, continuous XY strength along handle spine.",
    },
    "cad/meshes/parts/Base_motor_holder_SO101.stl": {
        "down_normal": (0.0, -1.0, 0.0),
        "rationale": "Rx(+90 deg): flat side frame down (572 mm2 contact, 2980 mm2 hull, COM margin +20.2 mm), only 3.8% overhang (~2.6 cm3), Z=31.4 mm.",
    },
    "cad/meshes/parts/Motor_holder_SO101_Base.stl": {
        "down_normal": (1.0, 0.0, 0.0),
        "rationale": "Ry(+90 deg): servo sleeve upright (1677 mm2 hull, COM margin +15.7 mm), only 3.2% overhang (~1.4 cm3 vs ~38 cm3 sideways), Z=28.0 mm, closed perimeter walls around servo.",
    },
    "cad/meshes/parts/Motor_holder_SO101_Wrist.stl": {
        "down_normal": (1.0, 0.0, 0.0),
        "rationale": "Ry(+90 deg): servo sleeve upright (1689 mm2 hull, COM margin +15.3 mm), only 3.0% overhang (~1.2 cm3 vs ~38 cm3 sideways), Z=28.0 mm, closed perimeter walls around servo.",
    },
    "cad/meshes/parts/Wrist_Roll_Pitch_SO101.stl": {
        "down_normal": (-1.0, 0.0, 0.0),
        "rationale": "Ry(-90 deg): flat servo mounting collar down (559 mm2, COM margin +7.8 mm), lowest overhang (9.1%), Z=62.3 mm.",
    },
    "cad/meshes/parts/Wrist_Roll_Follower_SO101.stl": {
        "down_normal": (-1.0, 0.0, 0.0),
        "rationale": "Ry(-90 deg): flat servo mounting collar down (799 mm2, COM margin +12.3 mm), lowest overhang (6.6%), preserves clean captive M3 hex-nut pockets.",
    },
    "cad/meshes/parts/Wrist_Roll_SO101.stl": {
        "down_normal": (-1.0, 0.0, 0.0),
        "rationale": "Ry(-90 deg): flat servo mounting collar down (244 mm2, COM margin +4.9 mm), minimal 2.8% overhang (~1.5 cm3), Z=65.2 mm.",
    },
    "cad/meshes/parts/Moving_Jaw_SO101.stl": {
        "down_normal": (0.994432939025273, -0.10537138976761068, 0.0),
        "rationale": "Exact planar face (-6.049 deg from +X) mapped to -Z: flat jaw spine down (723 mm2, COM margin +14.3 mm), 9.0% overhang (~2.1 cm3), Z=20.0 mm.",
    },
    "cad/meshes/parts/Trigger_SO101.stl": {
        "down_normal": (0.0, 0.0, 1.0),
        "rationale": "Rx(180 deg): broad flat servo-horn mounting pad down (477 mm2, 662 mm2 hull), lowest overhang (8.4%), finger loop rises cleanly upward, Z=32.0 mm.",
    },
    "cad/meshes/parts/Seeedstudio_Mounting_Plate_SO101.stl": {
        "down_normal": (0.0, 0.0, -1.0),
        "rationale": "Identity (Z-up): full flat 2086 mm2 base plate on bed, 0.0% overhang, Z=7.6 mm.",
    },
    "cad/meshes/optional/SO-ARM101_camera_wrist_mount.stl": {
        "down_normal": (0.0, 0.0, -1.0),
        "rationale": "Identity (Z-up): flat bracket bottom down (304 mm2, 817 mm2 hull, COM margin +6.7 mm), only 2.9% overhang, Z=35.0 mm; Plate 2 override 40% infill + Tree support.",
    },
    "cad/meshes/optional/mount_helper_v2.stl": {
        "down_normal": (1.0, 0.0, 0.0),
        "rationale": "Ry(+90 deg): massive flat back plate down (5613 mm2), only 1.1% overhang, Z=38.0 mm.",
    },
}

# Exact 5-plate layout (29 instances across all 20 unique vendored STLs)
PLATES_SPEC: List[Dict[str, Any]] = [
    {
        "plate_index": 0,
        "plater_id": 1,
        "filename": "Plate0_Gauges.3mf",
        "preview_filename": "Plate0_Gauges_preview.png",
        "title": "Plate 0 — Tolerance Gauges",
        "plater_name": "Plate 0 - Tolerance Gauges (White PLA+)",
        "ams_slot": 1,
        "filament_label": "AMS Slot 1 · White PLA+ (Default)",
        "filament_color_hex": "#ECEEF2",
        "filament_theme": "white",
        "parts": [
            {"rel_path": "cad/meshes/gauges/Gauge_0.STL"},
            {"rel_path": "cad/meshes/gauges/Gauge_tight_1.STL"},
            {"rel_path": "cad/meshes/gauges/Lego_Size_Test_02_zero.STL"},
            {"rel_path": "cad/meshes/gauges/Lego_Size_Test_02_minuspoint1.STL"},
        ],
    },
    {
        "plate_index": 1,
        "plater_id": 2,
        "filename": "Plate1_Follower_Large_White.3mf",
        "preview_filename": "Plate1_Follower_Large_White_preview.png",
        "title": "Plate 1 — Follower Large Parts (White PLA+)",
        "plater_name": "Plate 1 - Follower Large (White PLA+)",
        "ams_slot": 1,
        "filament_label": "AMS Slot 1 · White PLA+",
        "filament_color_hex": "#ECEEF2",
        "filament_theme": "white",
        "parts": [
            {"rel_path": "cad/meshes/parts/Base_SO101.stl"},
            {"rel_path": "cad/meshes/parts/Upper_arm_SO101.stl"},
            {"rel_path": "cad/meshes/parts/Under_arm_SO101.stl"},
            {"rel_path": "cad/meshes/parts/Rotation_Pitch_SO101.stl"},
        ],
    },
    {
        "plate_index": 2,
        "plater_id": 3,
        "filename": "Plate2_Follower_Small_White.3mf",
        "preview_filename": "Plate2_Follower_Small_White_preview.png",
        "title": "Plate 2 — Follower Small Parts (White PLA+)",
        "plater_name": "Plate 2 - Follower Small (White PLA+)",
        "ams_slot": 1,
        "filament_label": "AMS Slot 1 · White PLA+",
        "filament_color_hex": "#ECEEF2",
        "filament_theme": "white",
        "parts": [
            {"rel_path": "cad/meshes/parts/Base_motor_holder_SO101.stl"},
            {"rel_path": "cad/meshes/parts/Motor_holder_SO101_Base.stl"},
            {"rel_path": "cad/meshes/parts/Motor_holder_SO101_Wrist.stl"},
            {"rel_path": "cad/meshes/parts/Wrist_Roll_Pitch_SO101.stl"},
            {"rel_path": "cad/meshes/parts/Wrist_Roll_Follower_SO101.stl"},
            {"rel_path": "cad/meshes/parts/Moving_Jaw_SO101.stl"},
            {"rel_path": "cad/meshes/parts/Seeedstudio_Mounting_Plate_SO101.stl"},
            {
                "rel_path": "cad/meshes/optional/SO-ARM101_camera_wrist_mount.stl",
                "overrides": {
                    "sparse_infill_density": "40%",
                    "enable_support": "1",
                    "support_type": "tree(auto)",
                },
                "override_badge": "40% infill + Tree support",
            },
        ],
    },
    {
        "plate_index": 3,
        "plater_id": 4,
        "filename": "Plate3_Leader_Large_Black.3mf",
        "preview_filename": "Plate3_Leader_Large_Black_preview.png",
        "title": "Plate 3 — Leader Large Parts (Black PLA+)",
        "plater_name": "Plate 3 - Leader Large (Black PLA+)",
        "ams_slot": 2,
        "filament_label": "AMS Slot 2 · Black/Charcoal PLA+",
        "filament_color_hex": "#2A2F3A",
        "filament_theme": "black",
        "parts": [
            {"rel_path": "cad/meshes/parts/Base_SO101.stl"},
            {"rel_path": "cad/meshes/parts/Upper_arm_SO101.stl"},
            {"rel_path": "cad/meshes/parts/Under_arm_SO101.stl"},
            {"rel_path": "cad/meshes/parts/Rotation_Pitch_SO101.stl"},
            {"rel_path": "cad/meshes/parts/Handle_SO101.stl"},
        ],
    },
    {
        "plate_index": 4,
        "plater_id": 5,
        "filename": "Plate4_Leader_Small_Black.3mf",
        "preview_filename": "Plate4_Leader_Small_Black_preview.png",
        "title": "Plate 4 — Leader Small Parts (Black PLA+)",
        "plater_name": "Plate 4 - Leader Small (Black PLA+)",
        "ams_slot": 2,
        "filament_label": "AMS Slot 2 · Black/Charcoal PLA+",
        "filament_color_hex": "#2A2F3A",
        "filament_theme": "black",
        "parts": [
            {"rel_path": "cad/meshes/parts/Base_motor_holder_SO101.stl"},
            {"rel_path": "cad/meshes/parts/Motor_holder_SO101_Base.stl"},
            {"rel_path": "cad/meshes/parts/Motor_holder_SO101_Wrist.stl"},
            {"rel_path": "cad/meshes/parts/Wrist_Roll_Pitch_SO101.stl"},
            {"rel_path": "cad/meshes/parts/Wrist_Roll_SO101.stl"},
            {"rel_path": "cad/meshes/parts/Trigger_SO101.stl"},
            {"rel_path": "cad/meshes/parts/Seeedstudio_Mounting_Plate_SO101.stl"},
            {"rel_path": "cad/meshes/optional/mount_helper_v2.stl"},
        ],
    },
]

COMBINED_FILENAME = "SO101_X2D_AllPlates.3mf"


# ---------------------------------------------------------------------------
# Mesh Data Structures & Lossless Binary STL Loader
# ---------------------------------------------------------------------------
@dataclasses.dataclass
class IndexedMesh:
    rel_path: str
    filename: str
    stem: str
    vertices: np.ndarray  # (V, 3) float64 exact binary STL coordinates
    triangles: np.ndarray  # (T, 3) int32 vertex indices
    volume_mm3: float
    area_mm2: float


@dataclasses.dataclass
class PlacedPart:
    mesh: IndexedMesh
    part_index: int  # 1-based on plate
    global_object_id: int  # 1-based in combined 3MF
    ams_slot: int
    overrides: Dict[str, str]
    override_badge: Optional[str]
    rationale: str
    down_normal: Tuple[float, float, float]
    yaw_deg: float
    rotation: np.ndarray  # (3, 3) proper orthonormal det=+1
    translation_local: np.ndarray  # (3,) plate-local translation (min_z == 0)
    bbox_min: np.ndarray  # (3,) after local transform
    bbox_max: np.ndarray  # (3,) after local transform


def load_binary_stl_indexed(path: pathlib.Path, rel_path: str) -> IndexedMesh:
    """Load binary STL losslessly with exact float32 coordinate vertex welding."""
    data = path.read_bytes()
    if len(data) < 84:
        raise ValueError(f"{path}: truncated binary STL ({len(data)} bytes)")
    tri_count = struct.unpack_from("<I", data, 80)[0]
    expected = 84 + tri_count * 50
    if len(data) != expected:
        raise ValueError(
            f"{path}: binary STL size mismatch (got {len(data)}, expected {expected})"
        )

    dt = np.dtype([("n", "<f4", 3), ("v", "<f4", (3, 3)), ("attr", "<u2")])
    arr = np.frombuffer(data, dtype=dt, offset=84, count=tri_count)
    raw_verts = arr["v"].reshape(-1, 3)  # (3*T, 3) float32

    # Exact lossless welding by raw float32 values (canonicalize -0.0 -> +0.0)
    canon = raw_verts.copy()
    canon[canon == 0.0] = 0.0
    # View each 3-float32 row as 12 raw bytes for exact deterministic hashing
    row_bytes = np.ascontiguousarray(canon).view(np.dtype((np.void, 12))).ravel()
    _, first_idx, inverse = np.unique(row_bytes, return_index=True, return_inverse=True)
    # Preserve deterministic first-appearance order
    order = np.argsort(first_idx)
    remap = np.empty_like(order)
    remap[order] = np.arange(len(order))
    verts = canon[first_idx[order]].astype(np.float64)
    tris = remap[inverse].reshape(tri_count, 3).astype(np.int32)

    v0 = verts[tris[:, 0]]
    v1 = verts[tris[:, 1]]
    v2 = verts[tris[:, 2]]
    cross = np.cross(v1 - v0, v2 - v0)
    area = float(0.5 * np.linalg.norm(cross, axis=1).sum())
    vol = float(np.einsum("ij,ij->i", v0, cross).sum() / 6.0)

    return IndexedMesh(
        rel_path=rel_path,
        filename=path.name,
        stem=path.stem,
        vertices=verts,
        triangles=tris,
        volume_mm3=vol,
        area_mm2=area,
    )


# ---------------------------------------------------------------------------
# Exact Orthonormal Rotations (det == +1)
# ---------------------------------------------------------------------------
def rotation_to_neg_z(down_normal: Sequence[float]) -> np.ndarray:
    """Return exact proper orthonormal 3x3 rotation R (det=+1) mapping down_normal -> (0,0,-1)."""
    d = np.array(down_normal, dtype=np.float64)
    norm = float(np.linalg.norm(d))
    if norm < 1e-12:
        raise ValueError("Zero down_normal vector")
    d /= norm
    target = np.array([0.0, 0.0, -1.0], dtype=np.float64)
    c = float(np.dot(d, target))
    if c > 1.0 - 1e-12:
        return np.eye(3, dtype=np.float64)
    if c < -1.0 + 1e-12:
        # 180 deg rotation around X axis: det == +1
        return np.array([[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]], dtype=np.float64)
    v = np.cross(d, target)
    s = float(np.linalg.norm(v))
    k = v / s
    K = np.array(
        [[0.0, -k[2], k[1]], [k[2], 0.0, -k[0]], [-k[1], k[0], 0.0]],
        dtype=np.float64,
    )
    R = np.eye(3, dtype=np.float64) + s * K + (1.0 - c) * (K @ K)
    # Re-orthonormalize via SVD to machine precision while enforcing det=+1
    U, _, Vt = np.linalg.svd(R)
    R = U @ Vt
    if np.linalg.det(R) < 0.0:
        U[:, -1] *= -1.0
        R = U @ Vt
    return R


def rotation_z(deg: float) -> np.ndarray:
    """Exact in-plane Z rotation matrix (det=+1)."""
    rad = math.radians(deg)
    c = math.cos(rad)
    s = math.sin(rad)
    if abs(c) < 1e-15:
        c = 0.0
    if abs(s) < 1e-15:
        s = 0.0
    return np.array([[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]], dtype=np.float64)


def format_num(val: float, decimals: int = 6) -> str:
    """Compact fixed-point decimal string without scientific notation or -0."""
    if abs(val) < 0.5 * (10.0 ** (-decimals)):
        return "0"
    s = f"{val:.{decimals}f}".rstrip("0").rstrip(".")
    return "0" if s in ("", "-0") else s


def format_3mf_transform(R: np.ndarray, t: np.ndarray) -> str:
    """Format 3MF 12-number row-vector affine transform string.

    3MF Core 1.2.3:
        [x' y' z' 1] = [x y z 1] * [[m00 m01 m02 0],
                                    [m10 m11 m12 0],
                                    [m20 m21 m22 0],
                                    [m30 m31 m32 1]]
    For column-vector p' = R @ p + t, m_ij = R[j, i] and m_3j = t[j].
    """
    vals = [
        R[0, 0], R[1, 0], R[2, 0],
        R[0, 1], R[1, 1], R[2, 1],
        R[0, 2], R[1, 2], R[2, 2],
        t[0], t[1], t[2],
    ]
    return " ".join(format_num(float(v), 8) for v in vals)


def parse_3mf_transform(s: str) -> Tuple[np.ndarray, np.ndarray]:
    """Parse 3MF 12-number transform string back into (R, t) for column-vector p' = R @ p + t."""
    nums = [float(tok) for tok in s.strip().split()]
    if len(nums) != 12:
        raise ValueError(f"Expected 12 transform numbers, got {len(nums)}")
    R = np.array(
        [
            [nums[0], nums[3], nums[6]],
            [nums[1], nums[4], nums[7]],
            [nums[2], nums[5], nums[8]],
        ],
        dtype=np.float64,
    )
    t = np.array([nums[9], nums[10], nums[11]], dtype=np.float64)
    return R, t


# ---------------------------------------------------------------------------
# Exact 2D Triangle-Projection / Silhouette Minimum Euclidean Distance
# ---------------------------------------------------------------------------
def _point_to_segments_min_dist(pts: np.ndarray, seg_a: np.ndarray, seg_b: np.ndarray) -> float:
    """Exact minimum Euclidean distance from every point in `pts` (M,2) to segments (K,2)->(K,2)."""
    if len(pts) == 0 or len(seg_a) == 0:
        return float("inf")
    ab = seg_b - seg_a  # (K, 2)
    ab_len2 = np.sum(ab * ab, axis=1)  # (K,)
    ab_len2_safe = np.where(ab_len2 > 1e-18, ab_len2, 1.0)

    best_d2 = float("inf")
    # Process in chunks to keep memory small and cache-friendly
    chunk = 256
    for start in range(0, len(pts), chunk):
        p = pts[start : start + chunk]  # (C, 2)
        ap = p[:, None, :] - seg_a[None, :, :]  # (C, K, 2)
        t = np.sum(ap * ab[None, :, :], axis=2) / ab_len2_safe[None, :]
        t = np.clip(t, 0.0, 1.0)
        proj = seg_a[None, :, :] + t[:, :, None] * ab[None, :, :]
        diff = p[:, None, :] - proj
        d2 = float(np.min(np.sum(diff * diff, axis=2)))
        if d2 < best_d2:
            best_d2 = d2
    return math.sqrt(max(0.0, best_d2))


def _segments_intersect_2d(a0: np.ndarray, a1: np.ndarray, b0: np.ndarray, b1: np.ndarray) -> bool:
    """Check if closed 2D segments a0-a1 and b0-b1 intersect."""
    def orient(p: np.ndarray, q: np.ndarray, r: np.ndarray) -> float:
        return float((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]))

    def on_seg(p: np.ndarray, q: np.ndarray, r: np.ndarray) -> bool:
        return (
            min(p[0], r[0]) - 1e-12 <= q[0] <= max(p[0], r[0]) + 1e-12
            and min(p[1], r[1]) - 1e-12 <= q[1] <= max(p[1], r[1]) + 1e-12
        )

    o1 = orient(a0, a1, b0)
    o2 = orient(a0, a1, b1)
    o3 = orient(b0, b1, a0)
    o4 = orient(b0, b1, a1)
    if (o1 * o2 < -1e-15) and (o3 * o4 < -1e-15):
        return True
    if abs(o1) <= 1e-12 and on_seg(a0, b0, a1):
        return True
    if abs(o2) <= 1e-12 and on_seg(a0, b1, a1):
        return True
    if abs(o3) <= 1e-12 and on_seg(b0, a0, b1):
        return True
    if abs(o4) <= 1e-12 and on_seg(b0, a1, b1):
        return True
    return False


def _point_in_tri_2d(pt: np.ndarray, t0: np.ndarray, t1: np.ndarray, t2: np.ndarray) -> bool:
    v0 = t2 - t0
    v1 = t1 - t0
    v2 = pt - t0
    d00 = float(np.dot(v0, v0))
    d01 = float(np.dot(v0, v1))
    d02 = float(np.dot(v0, v2))
    d11 = float(np.dot(v1, v1))
    d12 = float(np.dot(v1, v2))
    denom = d00 * d11 - d01 * d01
    if abs(denom) < 1e-18:
        return False
    inv = 1.0 / denom
    u = (d11 * d02 - d01 * d12) * inv
    v = (d00 * d12 - d01 * d02) * inv
    return u >= -1e-12 and v >= -1e-12 and (u + v) <= 1.0 + 1e-12


def _triangles_overlap_2d(tri_a: np.ndarray, tri_b: np.ndarray) -> bool:
    """Exact 2D overlap check between two triangles (3, 2) each."""
    for i in range(3):
        a0, a1 = tri_a[i], tri_a[(i + 1) % 3]
        for j in range(3):
            b0, b1 = tri_b[j], tri_b[(j + 1) % 3]
            if _segments_intersect_2d(a0, a1, b0, b1):
                return True
    if _point_in_tri_2d(tri_a[0], tri_b[0], tri_b[1], tri_b[2]):
        return True
    if _point_in_tri_2d(tri_b[0], tri_a[0], tri_a[1], tri_a[2]):
        return True
    return False


def _unique_edges_2d(verts_2d: np.ndarray, tris: np.ndarray) -> Tuple[np.ndarray, np.ndarray]:
    """Return unique undirected 2D triangle edges as (seg_a, seg_b)."""
    e01 = tris[:, [0, 1]]
    e12 = tris[:, [1, 2]]
    e20 = tris[:, [2, 0]]
    edges = np.vstack([e01, e12, e20])
    lo = np.minimum(edges[:, 0], edges[:, 1])
    hi = np.maximum(edges[:, 0], edges[:, 1])
    packed = lo.astype(np.int64) * (len(verts_2d) + 1) + hi.astype(np.int64)
    _, uniq_idx = np.unique(packed, return_index=True)
    u_lo = lo[uniq_idx]
    u_hi = hi[uniq_idx]
    return verts_2d[u_lo], verts_2d[u_hi]


def _dist_points_to_aabb_2d(pts: np.ndarray, bmin: np.ndarray, bmax: np.ndarray) -> np.ndarray:
    dx = np.maximum(0.0, np.maximum(bmin[0] - pts[:, 0], pts[:, 0] - bmax[0]))
    dy = np.maximum(0.0, np.maximum(bmin[1] - pts[:, 1], pts[:, 1] - bmax[1]))
    return np.hypot(dx, dy)


def _dist_segs_to_aabb_2d(
    seg_a: np.ndarray, seg_b: np.ndarray, bmin: np.ndarray, bmax: np.ndarray
) -> np.ndarray:
    """Lower bound on Euclidean distance from each segment to an axis-aligned box."""
    smin = np.minimum(seg_a, seg_b)
    smax = np.maximum(seg_a, seg_b)
    dx = np.maximum(0.0, np.maximum(bmin[0] - smax[:, 0], smin[:, 0] - bmax[0]))
    dy = np.maximum(0.0, np.maximum(bmin[1] - smax[:, 1], smin[:, 1] - bmax[1]))
    return np.hypot(dx, dy)


def exact_2d_silhouette_distance(
    verts_a: np.ndarray,
    tris_a: np.ndarray,
    verts_b: np.ndarray,
    tris_b: np.ndarray,
) -> Tuple[float, bool]:
    """Compute exact minimum Euclidean distance in XY between two 3D triangle meshes.

    Returns (min_distance_mm, collided_2d).
    Mathematically exact:
      1. If per-triangle 2D AABBs overlap for any pair, tests exact 2D triangle-triangle overlap.
      2. For non-overlapping closed 2D triangle unions, the minimum Euclidean distance is
         strictly attained at a vertex-to-segment pair across (V_A, E_B) or (V_B, E_A).
    """
    va = verts_a[:, :2]
    vb = verts_b[:, :2]
    amin, amax = va.min(axis=0), va.max(axis=0)
    bmin, bmax = vb.min(axis=0), vb.max(axis=0)

    aabb_overlap = (
        amin[0] <= bmax[0] + 1e-12
        and bmin[0] <= amax[0] + 1e-12
        and amin[1] <= bmax[1] + 1e-12
        and bmin[1] <= amax[1] + 1e-12
    )

    if aabb_overlap:
        # Filter triangles whose 2D AABBs intersect the other mesh's AABB
        ta = va[tris_a]  # (Ta, 3, 2)
        tb = vb[tris_b]  # (Tb, 3, 2)
        ta_min, ta_max = ta.min(axis=1), ta.max(axis=1)
        tb_min, tb_max = tb.min(axis=1), tb.max(axis=1)
        cand_a = np.where(
            (ta_min[:, 0] <= bmax[0] + 1e-12)
            & (ta_max[:, 0] >= bmin[0] - 1e-12)
            & (ta_min[:, 1] <= bmax[1] + 1e-12)
            & (ta_max[:, 1] >= bmin[1] - 1e-12)
        )[0]
        cand_b = np.where(
            (tb_min[:, 0] <= amax[0] + 1e-12)
            & (tb_max[:, 0] >= amin[0] - 1e-12)
            & (tb_min[:, 1] <= amax[1] + 1e-12)
            & (tb_max[:, 1] >= amin[1] - 1e-12)
        )[0]
        if len(cand_a) > 0 and len(cand_b) > 0:
            ca_min, ca_max = ta_min[cand_a], ta_max[cand_a]
            cb_min, cb_max = tb_min[cand_b], tb_max[cand_b]
            for idx_i, ti in enumerate(cand_a):
                ov = np.where(
                    (ca_min[idx_i, 0] <= cb_max[:, 0] + 1e-12)
                    & (cb_min[:, 0] <= ca_max[idx_i, 0] + 1e-12)
                    & (ca_min[idx_i, 1] <= cb_max[:, 1] + 1e-12)
                    & (cb_min[:, 1] <= ca_max[idx_i, 1] + 1e-12)
                )[0]
                for idx_j in ov:
                    if _triangles_overlap_2d(ta[ti], tb[cand_b[idx_j]]):
                        return 0.0, True

    # Quick tight upper bound from nearest vertices to opposite AABB
    da_box = _dist_points_to_aabb_2d(va, bmin, bmax)
    db_box = _dist_points_to_aabb_2d(vb, amin, amax)
    top_a = va[np.argsort(da_box)[: min(64, len(va))]]
    top_b = vb[np.argsort(db_box)[: min(64, len(vb))]]
    diff_ub = top_a[:, None, :] - top_b[None, :, :]
    upper_bound = math.sqrt(float(np.min(np.sum(diff_ub * diff_ub, axis=2)))) + 1e-9

    # Prune vertices and segments strictly farther than upper_bound from opposite AABB
    ea0, ea1 = _unique_edges_2d(va, tris_a)
    eb0, eb1 = _unique_edges_2d(vb, tris_b)

    va_near = va[da_box <= upper_bound]
    vb_near = vb[db_box <= upper_bound]
    eb_mask = _dist_segs_to_aabb_2d(eb0, eb1, amin, amax) <= upper_bound
    ea_mask = _dist_segs_to_aabb_2d(ea0, ea1, bmin, bmax) <= upper_bound

    d1 = _point_to_segments_min_dist(va_near, eb0[eb_mask], eb1[eb_mask])
    d2 = _point_to_segments_min_dist(vb_near, ea0[ea_mask], ea1[ea_mask])
    d_min = min(d1, d2)
    return d_min, (d_min <= 1e-9)


# ---------------------------------------------------------------------------
# Deterministic 2D Plate Packing Optimizer
# ---------------------------------------------------------------------------
def _shelf_pack_candidate(
    dims: List[Tuple[int, float, float, float]],  # (idx, w, d, yaw_deg)
    max_width: float,
    gap: float,
) -> Optional[Tuple[List[Tuple[int, float, float, float]], float, float]]:
    """Deterministic shelf/row packer with balanced row centering."""
    rows: List[List[Tuple[int, float, float, float]]] = []
    cur_row: List[Tuple[int, float, float, float]] = []
    cur_w = 0.0

    for item in dims:
        _, w, d, _ = item
        needed = w if not cur_row else (cur_w + gap + w)
        if needed <= max_width + 1e-9:
            cur_row.append(item)
            cur_w = needed
        else:
            if not cur_row:
                return None
            rows.append(cur_row)
            cur_row = [item]
            cur_w = w
    if cur_row:
        rows.append(cur_row)

    row_widths = [sum(it[1] for it in r) + gap * (len(r) - 1) for r in rows]
    row_heights = [max(it[2] for it in r) for r in rows]
    total_w = max(row_widths) if row_widths else 0.0
    total_h = sum(row_heights) + gap * max(0, len(rows) - 1)

    placements: List[Tuple[int, float, float, float]] = []  # (idx, x0, y0, yaw_deg)
    y_cursor = 0.0
    for r, rw, rh in zip(rows, row_widths, row_heights):
        x_cursor = (total_w - rw) * 0.5
        for idx, w, d, yaw in r:
            y_offset = y_cursor + (rh - d) * 0.5
            placements.append((idx, x_cursor, y_offset, yaw))
            x_cursor += w + gap
        y_cursor += rh + gap

    return placements, total_w, total_h


def _skyline_pack_candidate(
    dims: List[Tuple[int, float, float, float]],
    max_width: float,
    gap: float,
) -> Optional[Tuple[List[Tuple[int, float, float, float]], float, float]]:
    """Deterministic bottom-left greedy placement with exact gap buffer."""
    placed_boxes: List[Tuple[float, float, float, float]] = []  # (x0, y0, x1, y1)
    placements: List[Tuple[int, float, float, float]] = []

    for idx, w, d, yaw in dims:
        cand_xs = sorted({0.0} | {b[2] + gap for b in placed_boxes})
        cand_ys = sorted({0.0} | {b[3] + gap for b in placed_boxes})
        best_pos: Optional[Tuple[float, float, float]] = None  # (score, x0, y0)
        for y0 in cand_ys:
            for x0 in cand_xs:
                if x0 + w > max_width + 1e-9:
                    continue
                x1, y1 = x0 + w, y0 + d
                collision = False
                for bx0, by0, bx1, by1 in placed_boxes:
                    if not (
                        x1 + gap <= bx0 + 1e-9
                        or bx1 + gap <= x0 + 1e-9
                        or y1 + gap <= by0 + 1e-9
                        or by1 + gap <= y0 + 1e-9
                    ):
                        collision = True
                        break
                if not collision:
                    # Prefer lowest y, then tightest bounding box
                    cur_max_y = max([y1] + [b[3] for b in placed_boxes])
                    cur_max_x = max([x1] + [b[2] for b in placed_boxes])
                    score = cur_max_y * 1000.0 + cur_max_x * 10.0 + y0 + 0.01 * x0
                    if best_pos is None or score < best_pos[0]:
                        best_pos = (score, x0, y0)
                    break  # lowest x0 for this y0 found
        if best_pos is None:
            return None
        _, px, py = best_pos
        placed_boxes.append((px, py, px + w, py + d))
        placements.append((idx, px, py, yaw))

    total_w = max(b[2] for b in placed_boxes)
    total_h = max(b[3] for b in placed_boxes)
    return placements, total_w, total_h


def pack_plate(
    plate_spec: Dict[str, Any],
    meshes: Dict[str, IndexedMesh],
    start_global_id: int,
) -> Tuple[List[PlacedPart], Dict[str, Any]]:
    """Orient and deterministically pack all parts on one plate inside X2D safe bounds."""
    part_entries = plate_spec["parts"]
    n = len(part_entries)

    # Precompute base oriented vertices and 0° / 90° XY footprints
    base_data = []
    for i, entry in enumerate(part_entries):
        rel = entry["rel_path"]
        mesh = meshes[rel]
        ori = PART_ORIENTATIONS[rel]
        R_base = rotation_to_neg_z(ori["down_normal"])
        v0 = mesh.vertices @ R_base.T
        sz0 = v0.max(axis=0) - v0.min(axis=0)
        R_90 = rotation_z(90.0) @ R_base
        v90 = mesh.vertices @ R_90.T
        sz90 = v90.max(axis=0) - v90.min(axis=0)
        base_data.append(
            {
                "idx": i,
                "entry": entry,
                "mesh": mesh,
                "ori": ori,
                "R_0": R_base,
                "sz_0": sz0,
                "R_90": R_90,
                "sz_90": sz90,
            }
        )

    # Search over generous gap values (preferring larger clearance) and deterministic orderings/rotations.
    # Targeting max_width <= 205.0 mm so centering at X = 128.0 mm simultaneously satisfies:
    #   - [5.0, 230.5] (0-origin 235.5 mm X2D envelope with >= 5 mm margin)
    #   - [15.25, 240.75] (centered 235.5 mm X2D safe zone with >= 15.25 mm margin)
    #   - Y in [10.0, 246.0] (>= 10 mm margin on 256 mm depth)
    best_solution = None
    for gap in (12.0, 10.0, 8.5, 7.5, 6.5, 5.5):
        for width_cap in (198.0, 205.0, 215.0, 225.0):
            # Generate deterministic orientation masks:
            # For n <= 8, 2^n <= 256 combinations of (0 deg, 90 deg) — fast and exact!
            masks: List[int] = list(range(1 << n)) if n <= 8 else [0, (1 << n) - 1]
            # Try 3 deterministic sort keys: (max_side desc, area desc, height desc)
            sort_keys = [
                lambda item: (-item[2], -item[1], item[0]),
                lambda item: (-(item[1] * item[2]), -max(item[1], item[2]), item[0]),
                lambda item: (-item[1], -item[2], item[0]),
            ]
            for mask in masks:
                dims = []
                for i in range(n):
                    rot90 = bool((mask >> i) & 1)
                    sz = base_data[i]["sz_90"] if rot90 else base_data[i]["sz_0"]
                    yaw = 90.0 if rot90 else 0.0
                    dims.append((i, float(sz[0]), float(sz[1]), yaw))
                for sk in sort_keys:
                    ordered = sorted(dims, key=sk)
                    for packer in (_shelf_pack_candidate, _skyline_pack_candidate):
                        res = packer(ordered, width_cap, gap)
                        if res is None:
                            continue
                        placements, tw, th = res
                        if tw > width_cap + 1e-9 or th > (X2D_SAFE_DEPTH_MM - 2.0 * 8.0) + 1e-9:
                            continue
                        # Score: prioritize fitting inside 205 mm width, then balanced compact footprint
                        dual_origin_ok = 0 if tw <= 205.0 + 1e-9 else 1
                        score = (dual_origin_ok, max(tw, th), tw + th)
                        if best_solution is None or score < best_solution[0]:
                            best_solution = (score, gap, placements, tw, th)
            if best_solution is not None and best_solution[0][0] == 0:
                break
        if best_solution is not None and best_solution[0][0] == 0:
            break

    if best_solution is None:
        raise RuntimeError(f"Failed to pack plate {plate_spec['filename']} within X2D safe bounds")

    _, chosen_gap, placements, total_w, total_h = best_solution

    # Center cleanly on 256 x 256 mm bed:
    # For total_w <= 215 mm, center at X = 128.0 mm.
    origin_x = (BED_WIDTH_MM - total_w) * 0.5
    origin_y = (BED_DEPTH_MM - total_h) * 0.5

    # Build PlacedPart objects sorted by original plate part order
    placement_by_idx = {idx: (px, py, yaw) for idx, px, py, yaw in placements}
    placed_parts: List[PlacedPart] = []
    for i in range(n):
        bd = base_data[i]
        px, py, yaw = placement_by_idx[i]
        R = bd["R_90"] if abs(yaw - 90.0) < 1e-6 else bd["R_0"]
        v_rot = bd["mesh"].vertices @ R.T
        vmin = v_rot.min(axis=0)
        t_local = np.array(
            [origin_x + px - vmin[0], origin_y + py - vmin[1], -vmin[2]],
            dtype=np.float64,
        )
        # Round transform through 3MF string round-trip and re-zero Z if needed
        R_rt, t_rt = parse_3mf_transform(format_3mf_transform(R, t_local))
        v_world = bd["mesh"].vertices @ R_rt.T + t_rt
        z_err = float(v_world[:, 2].min())
        if abs(z_err) > 1e-9:
            t_local[2] -= z_err
            R_rt, t_rt = parse_3mf_transform(format_3mf_transform(R, t_local))
            v_world = bd["mesh"].vertices @ R_rt.T + t_rt

        bmin = v_world.min(axis=0)
        bmax = v_world.max(axis=0)
        entry = bd["entry"]
        placed_parts.append(
            PlacedPart(
                mesh=bd["mesh"],
                part_index=i + 1,
                global_object_id=start_global_id + i,
                ams_slot=int(plate_spec["ams_slot"]),
                overrides=dict(entry.get("overrides", {})),
                override_badge=entry.get("override_badge"),
                rationale=bd["ori"]["rationale"],
                down_normal=bd["ori"]["down_normal"],
                yaw_deg=yaw,
                rotation=R,
                translation_local=t_local,
                bbox_min=bmin,
                bbox_max=bmax,
            )
        )

    # Measure exact true 2D silhouette clearance across all pairs
    min_clearance = float("inf")
    min_pair: Tuple[str, str] = ("", "")
    any_collision = False
    for i in range(n):
        va = placed_parts[i].mesh.vertices @ placed_parts[i].rotation.T + placed_parts[i].translation_local
        for j in range(i + 1, n):
            vb = placed_parts[j].mesh.vertices @ placed_parts[j].rotation.T + placed_parts[j].translation_local
            dist, col = exact_2d_silhouette_distance(
                va, placed_parts[i].mesh.triangles, vb, placed_parts[j].mesh.triangles
            )
            if col:
                any_collision = True
            if dist < min_clearance:
                min_clearance = dist
                min_pair = (placed_parts[i].mesh.filename, placed_parts[j].mesh.filename)

    all_min = np.min([p.bbox_min for p in placed_parts], axis=0)
    all_max = np.max([p.bbox_max for p in placed_parts], axis=0)

    # Canonicalize near-zero negative floats (-0.0) -> +0.0 for clean display
    min_z_val = float(min(p.bbox_min[2] for p in placed_parts))
    if abs(min_z_val) < 5e-7:
        min_z_val = 0.0

    metrics = {
        "plate_index": plate_spec["plate_index"],
        "plater_id": plate_spec["plater_id"],
        "filename": plate_spec["filename"],
        "part_count": n,
        "ams_slot": plate_spec["ams_slot"],
        "packing_gap_mm": chosen_gap,
        "bbox_min_mm": [round(float(x), 4) for x in all_min],
        "bbox_max_mm": [round(float(x), 4) for x in all_max],
        "span_mm": [round(float(x), 4) for x in (all_max - all_min)],
        "min_z_mm": round(min_z_val, 6),
        "max_z_mm": round(float(max(p.bbox_max[2] for p in placed_parts)), 4),
        "min_inter_part_xy_clearance_mm": round(float(min_clearance), 4),
        "closest_pair": list(min_pair),
        "collision_detected": any_collision,
        "margins_centered_x2d_mm": {
            "left": round(float(all_min[0] - X2D_CENTERED_X_MIN), 4),
            "right": round(float(X2D_CENTERED_X_MAX - all_max[0]), 4),
            "front": round(float(all_min[1]), 4),
            "back": round(float(X2D_SAFE_DEPTH_MM - all_max[1]), 4),
        },
        "margins_origin_x2d_mm": {
            "left": round(float(all_min[0]), 4),
            "right": round(float(X2D_SAFE_WIDTH_MM - all_max[0]), 4),
            "front": round(float(all_min[1]), 4),
            "back": round(float(X2D_SAFE_DEPTH_MM - all_max[1]), 4),
        },
    }
    return placed_parts, metrics


# ---------------------------------------------------------------------------
# Deterministic UUIDs & 3MF XML Serialization (Core 1.2.3 + Production Ext)
# ---------------------------------------------------------------------------
def deterministic_uuid(seed: str) -> str:
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"https://mediocre-maker.invalid/mmgadget/so101/{seed}"))


def _xml_mesh_lines(mesh: IndexedMesh) -> List[str]:
    lines = ["        <mesh>", "          <vertices>"]
    for x, y, z in mesh.vertices:
        lines.append(
            f'            <vertex x="{format_num(float(x), 6)}" y="{format_num(float(y), 6)}" z="{format_num(float(z), 6)}"/>'
        )
    lines.append("          </vertices>")
    lines.append("          <triangles>")
    for v1, v2, v3 in mesh.triangles:
        lines.append(f'            <triangle v1="{int(v1)}" v2="{int(v2)}" v3="{int(v3)}"/>')
    lines.append("          </triangles>")
    lines.append("        </mesh>")
    return lines


def _write_zip_text(zf: zipfile.ZipFile, arcname: str, text: str) -> None:
    zi = zipfile.ZipInfo(filename=arcname, date_time=FIXED_ZIP_DATE)
    zi.compress_type = zipfile.ZIP_DEFLATED
    zi.external_attr = 0o644 << 16
    zf.writestr(zi, text.encode("utf-8"))


def _content_types_xml(include_config: bool = True) -> str:
    extra = ""
    if include_config:
        extra = '\n  <Default Extension="config" ContentType="application/xml"/>'
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">\n'
        '  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>\n'
        '  <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>'
        f"{extra}\n"
        "</Types>\n"
    )


def _root_rels_xml() -> str:
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">\n'
        '  <Relationship Target="/3D/3dmodel.model" Id="rel-1" '
        'Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>\n'
        "</Relationships>\n"
    )


def _model_settings_xml(
    plates_and_parts: List[Tuple[Dict[str, Any], List[PlacedPart], Tuple[float, float]]],
    use_external_part_id: bool,
) -> str:
    """Build Bambu Studio Metadata/model_settings.config XML (zero brittle preset hashes)."""
    lines = ['<?xml version="1.0" encoding="UTF-8"?>', "<config>"]

    # 1. Object definitions
    for _, parts, _ in plates_and_parts:
        for p in parts:
            obj_id = p.global_object_id if use_external_part_id else p.part_index
            part_id = 1 if use_external_part_id else p.part_index
            vmin = p.mesh.vertices.min(axis=0)
            vmax = p.mesh.vertices.max(axis=0)
            center = (vmin + vmax) * 0.5
            lines.append(f'  <object id="{obj_id}">')
            lines.append(f'    <metadata key="name" value="{p.mesh.stem}"/>')
            lines.append(f'    <metadata key="extruder" value="{p.ams_slot}"/>')
            for k, v in p.overrides.items():
                lines.append(f'    <metadata key="{k}" value="{v}"/>')
            lines.append(f'    <part id="{part_id}" subtype="normal_part">')
            lines.append(f'      <metadata key="name" value="{p.mesh.stem}"/>')
            lines.append('      <metadata key="matrix" value="1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1"/>')
            lines.append(f'      <metadata key="source_file" value="{p.mesh.filename}"/>')
            lines.append('      <metadata key="source_object_id" value="0"/>')
            lines.append('      <metadata key="source_volume_id" value="0"/>')
            lines.append(f'      <metadata key="source_offset_x" value="{format_num(float(center[0]), 6)}"/>')
            lines.append(f'      <metadata key="source_offset_y" value="{format_num(float(center[1]), 6)}"/>')
            lines.append(f'      <metadata key="source_offset_z" value="{format_num(float(center[2]), 6)}"/>')
            lines.append("    </part>")
            lines.append("  </object>")

    # 2. Plate definitions
    identify_counter = 101
    for idx_in_file, (spec, parts, _) in enumerate(plates_and_parts):
        plater_id = spec["plater_id"] if use_external_part_id else 1
        lines.append("  <plate>")
        lines.append(f'    <metadata key="plater_id" value="{plater_id}"/>')
        lines.append(f'    <metadata key="plater_name" value="{spec["plater_name"]}"/>')
        lines.append('    <metadata key="locked" value="false"/>')
        for p in parts:
            obj_id = p.global_object_id if use_external_part_id else p.part_index
            lines.append("    <model_instance>")
            lines.append(f'      <metadata key="object_id" value="{obj_id}"/>')
            lines.append('      <metadata key="instance_id" value="0"/>')
            lines.append(f'      <metadata key="identify_id" value="{identify_counter}"/>')
            lines.append("    </model_instance>")
            identify_counter += 1
        lines.append("  </plate>")

    # 3. Assemble transforms (must match 3D/3dmodel.model <build><item transform> 100%)
    lines.append("  <assemble>")
    for _, parts, (plate_ox, plate_oy) in plates_and_parts:
        for p in parts:
            obj_id = p.global_object_id if use_external_part_id else p.part_index
            t_global = p.translation_local + np.array([plate_ox, plate_oy, 0.0], dtype=np.float64)
            tf = format_3mf_transform(p.rotation, t_global)
            lines.append(
                f'    <assemble_item object_id="{obj_id}" instance_id="0" transform="{tf}" offset="0 0 0"/>'
            )
    lines.append("  </assemble>")
    lines.append("</config>\n")
    return "\n".join(lines)


def write_individual_plate_3mf(
    out_path: pathlib.Path,
    plate_spec: Dict[str, Any],
    placed_parts: List[PlacedPart],
) -> None:
    """Write standard 3MF 1.2.3 single-plate file with inline named objects and model_settings.config."""
    lines = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        '<model unit="millimeter" xml:lang="en-US"'
        ' xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"'
        ' xmlns:BambuStudio="http://schemas.bambulab.com/package/2021">',
        '  <metadata name="Application">BambuStudio-02.00.00.00</metadata>',
        '  <metadata name="BambuStudio:3mfVersion">1</metadata>',
        f'  <metadata name="Title">{plate_spec["plater_name"]}</metadata>',
        '  <metadata name="Designer">Mediocre Maker (SO-101 upstream Apache-2.0 meshes)</metadata>',
        '  <metadata name="LicenseTerms">MIT (plating/scripts); Apache-2.0 (upstream SO-ARM100 meshes)</metadata>',
        "  <resources>",
    ]
    for p in placed_parts:
        lines.append(f'    <object id="{p.part_index}" name="{p.mesh.stem}" type="model">')
        lines.extend(_xml_mesh_lines(p.mesh))
        lines.append("    </object>")
    lines.append("  </resources>")
    lines.append("  <build>")
    for p in placed_parts:
        tf = format_3mf_transform(p.rotation, p.translation_local)
        lines.append(f'    <item objectid="{p.part_index}" transform="{tf}" printable="1"/>')
    lines.append("  </build>")
    lines.append("</model>\n")

    model_xml = "\n".join(lines)
    settings_xml = _model_settings_xml([(plate_spec, placed_parts, (0.0, 0.0))], use_external_part_id=False)

    out_path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(out_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        _write_zip_text(zf, "[Content_Types].xml", _content_types_xml(include_config=True))
        _write_zip_text(zf, "_rels/.rels", _root_rels_xml())
        _write_zip_text(zf, "3D/3dmodel.model", model_xml)
        _write_zip_text(zf, "Metadata/model_settings.config", settings_xml)


def plate_grid_origin(plate_index: int) -> Tuple[float, float]:
    """Bambu Studio PartPlateList global grid origin for plate_index (0-based)."""
    col = plate_index % BAMBU_PLATE_COLS
    row = plate_index // BAMBU_PLATE_COLS
    return (col * BAMBU_PLATE_STRIDE_MM, -row * BAMBU_PLATE_STRIDE_MM)


def write_combined_multiplate_3mf(
    out_path: pathlib.Path,
    all_plates: List[Tuple[Dict[str, Any], List[PlacedPart]]],
) -> None:
    """Write Bambu Studio Production-Extension 5-plate `.3mf` project with 29 distinct objects."""
    plates_with_origins: List[Tuple[Dict[str, Any], List[PlacedPart], Tuple[float, float]]] = [
        (spec, parts, plate_grid_origin(spec["plate_index"])) for spec, parts in all_plates
    ]

    # Root 3D/3dmodel.model with Production Extension external component references
    root_lines = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        '<model unit="millimeter" xml:lang="en-US"'
        ' xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"'
        ' xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06"'
        ' xmlns:BambuStudio="http://schemas.bambulab.com/package/2021"'
        ' requiredextensions="p">',
        '  <metadata name="Application">BambuStudio-02.00.00.00</metadata>',
        '  <metadata name="BambuStudio:3mfVersion">1</metadata>',
        '  <metadata name="Title">SO-101 Dual-Arm Bambu Lab X2D All 5 Plates</metadata>',
        '  <metadata name="Designer">Mediocre Maker (SO-101 upstream Apache-2.0 meshes)</metadata>',
        '  <metadata name="LicenseTerms">MIT (plating/scripts); Apache-2.0 (upstream SO-ARM100 meshes)</metadata>',
        "  <resources>",
    ]
    rels_lines = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">',
    ]
    object_files: List[Tuple[str, str]] = []

    for spec, parts, _ in plates_with_origins:
        for p in parts:
            oid = p.global_object_id
            ext_path = f"/3D/Objects/object_{oid}.model"
            obj_uuid = deterministic_uuid(f"root-object-{oid}-{p.mesh.stem}")
            comp_uuid = deterministic_uuid(f"comp-{oid}-{p.mesh.stem}")
            ext_obj_uuid = deterministic_uuid(f"ext-object-{oid}-{p.mesh.stem}")

            root_lines.append(
                f'    <object id="{oid}" name="{p.mesh.stem}" p:UUID="{obj_uuid}" type="model">'
            )
            root_lines.append("      <components>")
            root_lines.append(
                f'        <component p:path="{ext_path}" objectid="1" p:UUID="{comp_uuid}" '
                'transform="1 0 0 0 1 0 0 0 1 0 0 0"/>'
            )
            root_lines.append("      </components>")
            root_lines.append("    </object>")

            rels_lines.append(
                f'  <Relationship Target="{ext_path}" Id="rel-{oid}" '
                'Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>'
            )

            ext_lines = [
                '<?xml version="1.0" encoding="UTF-8"?>',
                '<model unit="millimeter" xml:lang="en-US"'
                ' xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"'
                ' xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06">',
                "  <resources>",
                f'    <object id="1" name="{p.mesh.stem}" p:UUID="{ext_obj_uuid}" type="model">',
            ]
            ext_lines.extend(_xml_mesh_lines(p.mesh))
            ext_lines.append("    </object>")
            ext_lines.append("  </resources>")
            ext_lines.append("  <build/>")
            ext_lines.append("</model>\n")
            object_files.append((f"3D/Objects/object_{oid}.model", "\n".join(ext_lines)))

    root_lines.append("  </resources>")
    build_uuid = deterministic_uuid("combined-build-all-5-plates")
    root_lines.append(f'  <build p:UUID="{build_uuid}">')
    for spec, parts, (plate_ox, plate_oy) in plates_with_origins:
        for p in parts:
            oid = p.global_object_id
            item_uuid = deterministic_uuid(f"build-item-{oid}-{spec['plate_index']}")
            t_global = p.translation_local + np.array([plate_ox, plate_oy, 0.0], dtype=np.float64)
            tf = format_3mf_transform(p.rotation, t_global)
            root_lines.append(
                f'    <item objectid="{oid}" p:UUID="{item_uuid}" transform="{tf}" printable="1"/>'
            )
    root_lines.append("  </build>")
    root_lines.append("</model>\n")

    rels_lines.append("</Relationships>\n")
    settings_xml = _model_settings_xml(plates_with_origins, use_external_part_id=True)

    out_path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(out_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        _write_zip_text(zf, "[Content_Types].xml", _content_types_xml(include_config=True))
        _write_zip_text(zf, "_rels/.rels", _root_rels_xml())
        _write_zip_text(zf, "3D/3dmodel.model", "\n".join(root_lines))
        _write_zip_text(zf, "3D/_rels/3dmodel.model.rels", "\n".join(rels_lines))
        for arcname, content in object_files:
            _write_zip_text(zf, arcname, content)
        _write_zip_text(zf, "Metadata/model_settings.config", settings_xml)


# ---------------------------------------------------------------------------
# High-Resolution Dual-View Plate Preview PNG Renderer
# ---------------------------------------------------------------------------
def _iso_camera_basis(elev_deg: float = 31.0, azim_deg: float = -52.0) -> Tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Return orthographic camera (right, up, view_dir_toward_eye) unit vectors."""
    el = math.radians(elev_deg)
    az = math.radians(azim_deg)
    eye = np.array([math.cos(el) * math.cos(az), math.cos(el) * math.sin(az), math.sin(el)], dtype=np.float64)
    eye /= np.linalg.norm(eye)
    world_up = np.array([0.0, 0.0, 1.0], dtype=np.float64)
    right = np.cross(world_up, eye)
    right /= np.linalg.norm(right)
    up = np.cross(eye, right)
    up /= np.linalg.norm(up)
    return right, up, eye


def _project_iso(pts: np.ndarray, right: np.ndarray, up: np.ndarray, eye: np.ndarray) -> Tuple[np.ndarray, np.ndarray]:
    u = pts @ right
    v = pts @ up
    depth = pts @ eye
    return np.stack([u, v], axis=-1), depth


def _assign_non_overlapping_labels(
    centers: List[Tuple[float, float]],
    min_sep: float = 16.0,
) -> List[Tuple[float, float]]:
    """Deterministically nudge 2D label anchors so numbered badges never overlap."""
    pos = [np.array(c, dtype=np.float64) for c in centers]
    for _ in range(40):
        moved = False
        for i in range(len(pos)):
            for j in range(i + 1, len(pos)):
                d = pos[j] - pos[i]
                dist = float(np.linalg.norm(d))
                if dist < min_sep:
                    if dist < 1e-6:
                        d = np.array([1.0, 0.5])
                        dist = float(np.linalg.norm(d))
                    push = (min_sep - dist) * 0.55 * (d / dist)
                    pos[i] -= push
                    pos[j] += push
                    moved = True
        if not moved:
            break
    return [(float(p[0]), float(p[1])) for p in pos]


def render_plate_preview_png(
    out_path: pathlib.Path,
    plate_spec: Dict[str, Any],
    placed_parts: List[PlacedPart],
    metrics: Dict[str, Any],
) -> None:
    """Render high-res dual-view preview PNG (top-down orthographic + isometric 3D shaded)."""
    is_black = plate_spec["filament_theme"] == "black"

    fig = plt.figure(figsize=(15.4, 9.6), dpi=140, facecolor="#141820")
    # Grid: top banner, middle dual-view (left top-down, right isometric), bottom part table
    gs = fig.add_gridspec(
        nrows=3,
        ncols=2,
        height_ratios=[0.115, 0.655, 0.23],
        width_ratios=[1.0, 1.06],
        left=0.045,
        right=0.975,
        top=0.968,
        bottom=0.025,
        hspace=0.145,
        wspace=0.07,
    )

    # --- Header Banner ---
    ax_hdr = fig.add_subplot(gs[0, :])
    ax_hdr.set_facecolor("#1B212C")
    ax_hdr.set_xlim(0, 1)
    ax_hdr.set_ylim(0, 1)
    ax_hdr.axis("off")
    ax_hdr.add_patch(
        mpatches.FancyBboxPatch(
            (0.002, 0.05),
            0.996,
            0.90,
            boxstyle="round,pad=0.01,rounding_size=0.02",
            facecolor="#1E2532",
            edgecolor="#344055",
            linewidth=1.2,
        )
    )
    ax_hdr.text(
        0.016,
        0.68,
        plate_spec["title"],
        color="#F3F6FA",
        fontsize=15.0,
        fontweight="bold",
        va="center",
        family="DejaVu Sans",
    )
    span_x, span_y, span_z = metrics["span_mm"]
    min_clr = metrics["min_inter_part_xy_clearance_mm"]
    mc = metrics["margins_centered_x2d_mm"]
    mo = metrics["margins_origin_x2d_mm"]
    mz_disp = 0.0 if abs(metrics["min_z_mm"]) < 1e-9 else metrics["min_z_mm"]
    subtitle = (
        f'{plate_spec["filename"]}  |  {metrics["part_count"]} parts  |  '
        f"Footprint {span_x:.1f}×{span_y:.1f}×{span_z:.1f} mm  |  "
        f"Min XY Clearance {min_clr:.1f} mm  |  "
        f"X2D Margin L/R {mc['left']:.1f}/{mc['right']:.1f} mm (0-origin {mo['left']:.1f}/{mo['right']:.1f})  |  "
        f"min Z = {mz_disp:.4f} mm"
    )
    ax_hdr.text(
        0.016,
        0.24,
        subtitle,
        color="#AEB9CB",
        fontsize=8.7,
        va="center",
        family="DejaVu Sans",
    )

    # AMS Slot Badge pill (top-right of header, above subtitle line)
    badge_bg = "#F1F4F8" if not is_black else "#232833"
    badge_fg = "#151A23" if not is_black else "#F3F6FA"
    badge_edge = "#8FA1B8" if not is_black else "#7B8BA6"
    swatch_col = "#FFFFFF" if not is_black else "#1E222B"
    ax_hdr.add_patch(
        mpatches.FancyBboxPatch(
            (0.742, 0.44),
            0.242,
            0.42,
            boxstyle="round,pad=0.01,rounding_size=0.02",
            facecolor=badge_bg,
            edgecolor=badge_edge,
            linewidth=1.4,
        )
    )
    ax_hdr.plot(
        [0.760],
        [0.65],
        marker="o",
        markersize=8.5,
        markerfacecolor=swatch_col,
        markeredgecolor="#5B677B",
        markeredgewidth=1.4,
        linestyle="none",
    )
    ax_hdr.text(
        0.774,
        0.65,
        plate_spec["filament_label"],
        color=badge_fg,
        fontsize=9.2,
        fontweight="bold",
        va="center",
        family="DejaVu Sans",
    )

    # --- Left Panel: Top-Down Orthographic Bed View ---
    ax_top = fig.add_subplot(gs[1, 0])
    ax_top.set_facecolor("#1E2430")
    ax_top.set_aspect("equal", adjustable="box")
    ax_top.set_xlim(-14, BED_WIDTH_MM + 14)
    ax_top.set_ylim(-14, BED_DEPTH_MM + 16)

    # Textured PEI bed base (256 x 256 mm)
    bed_face = "#2E3542" if not is_black else "#3A4252"
    ax_top.add_patch(
        mpatches.Rectangle(
            (0.0, 0.0),
            BED_WIDTH_MM,
            BED_DEPTH_MM,
            facecolor=bed_face,
            edgecolor="#94A3B8",
            linewidth=1.8,
            zorder=1,
        )
    )
    # 10 mm minor grid, 50 mm major grid
    for g in range(10, 256, 10):
        lw = 0.7 if g % 50 == 0 else 0.35
        alpha = 0.32 if g % 50 == 0 else 0.14
        ax_top.plot([g, g], [0, BED_DEPTH_MM], color="#94A3B8", lw=lw, alpha=alpha, zorder=2)
        ax_top.plot([0, BED_WIDTH_MM], [g, g], color="#94A3B8", lw=lw, alpha=alpha, zorder=2)

    # X2D Dual-Nozzle Safe Zone (235.5 x 256 mm centered on 256 mm bed)
    ax_top.add_patch(
        mpatches.Rectangle(
            (X2D_CENTERED_X_MIN, 0.0),
            X2D_SAFE_WIDTH_MM,
            X2D_SAFE_DEPTH_MM,
            facecolor="#38BDF8",
            alpha=0.05,
            edgecolor="none",
            zorder=2,
        )
    )
    ax_top.add_patch(
        mpatches.Rectangle(
            (X2D_CENTERED_X_MIN, 0.0),
            X2D_SAFE_WIDTH_MM,
            X2D_SAFE_DEPTH_MM,
            facecolor="none",
            edgecolor="#38BDF8",
            linewidth=1.4,
            linestyle="--",
            zorder=3,
        )
    )
    # Subtle hatch in dual-nozzle exclusion strips (left/right 10.25 mm)
    for x_ex in (0.0, X2D_CENTERED_X_MAX):
        ax_top.add_patch(
            mpatches.Rectangle(
                (x_ex, 0.0),
                X2D_CENTERED_X_MIN,
                BED_DEPTH_MM,
                facecolor="#F43F5E",
                alpha=0.08,
                edgecolor="none",
                hatch="///",
                zorder=2,
            )
        )

    # Draw exact 2D projected triangle silhouettes for each part
    part_centroids: List[Tuple[float, float]] = []
    override_part_center: Optional[Tuple[float, float]] = None

    for p in placed_parts:
        v_world = p.mesh.vertices @ p.rotation.T + p.translation_local
        tris_2d = v_world[p.mesh.triangles][:, :, :2]  # (T, 3, 2)
        # Keep only upward-facing (or non-degenerate) triangles for crisp top-down shaded silhouette
        v0, v1, v2 = v_world[p.mesh.triangles[:, 0]], v_world[p.mesh.triangles[:, 1]], v_world[p.mesh.triangles[:, 2]]
        cross = np.cross(v1 - v0, v2 - v0)
        nlen = np.linalg.norm(cross, axis=1)
        valid = nlen > 1e-10
        nz = np.zeros_like(nlen)
        nz[valid] = cross[valid, 2] / nlen[valid]
        up_mask = valid & (nz >= -0.05)

        if p.overrides:
            # Distinct amber highlight for per-object override part (camera wrist mount)
            base_rgb = np.array([0.98, 0.84, 0.48])
            edge_col = "#F59E0B"
        elif not is_black:
            base_rgb = np.array([0.92, 0.94, 0.97])
            edge_col = "#64748B"
        else:
            base_rgb = np.array([0.22, 0.26, 0.33])
            edge_col = "#94A3B8"

        # Depth-sort by Z so upper features sit above lower flanges in top-down view
        sel_idx = np.where(up_mask)[0]
        tri_z = v_world[p.mesh.triangles[sel_idx], 2].mean(axis=1)
        order = sel_idx[np.argsort(tri_z)]

        shade = np.clip(0.52 + 0.48 * np.clip(nz[order], 0.0, 1.0), 0.35, 1.0)
        if is_black and not p.overrides:
            # Lift highlights on black PLA+ for top-down clarity
            shade = np.clip(0.45 + 0.75 * np.clip(nz[order], 0.0, 1.0), 0.35, 1.25)
        fc = np.empty((len(order), 4), dtype=np.float64)
        fc[:, :3] = np.clip(shade[:, None] * base_rgb[None, :], 0.0, 1.0)
        fc[:, 3] = 1.0

        poly = PolyCollection(tris_2d[order], facecolors=fc, edgecolors="none", antialiaseds=False, zorder=5)
        ax_top.add_collection(poly)

        # Subtle crisp AABB corner ticks or override dashed frame
        cx = float((p.bbox_min[0] + p.bbox_max[0]) * 0.5)
        cy = float((p.bbox_min[1] + p.bbox_max[1]) * 0.5)
        part_centroids.append((cx, cy))
        if p.overrides:
            override_part_center = (cx, cy)
            ax_top.add_patch(
                mpatches.Rectangle(
                    (p.bbox_min[0] - 2.0, p.bbox_min[1] - 2.0),
                    (p.bbox_max[0] - p.bbox_min[0]) + 4.0,
                    (p.bbox_max[1] - p.bbox_min[1]) + 4.0,
                    facecolor="none",
                    edgecolor="#F59E0B",
                    linewidth=1.8,
                    linestyle="--",
                    zorder=8,
                )
            )
        else:
            ax_top.add_patch(
                mpatches.Rectangle(
                    (p.bbox_min[0], p.bbox_min[1]),
                    p.bbox_max[0] - p.bbox_min[0],
                    p.bbox_max[1] - p.bbox_min[1],
                    facecolor="none",
                    edgecolor=edge_col,
                    linewidth=0.6,
                    alpha=0.45,
                    zorder=6,
                )
            )

    # Packed footprint overall outline
    bx0, by0, _ = metrics["bbox_min_mm"]
    bx1, by1, _ = metrics["bbox_max_mm"]
    ax_top.add_patch(
        mpatches.Rectangle(
            (bx0, by0),
            bx1 - bx0,
            by1 - by0,
            facecolor="none",
            edgecolor="#22C55E",
            linewidth=1.1,
            linestyle=":",
            zorder=7,
        )
    )

    # Non-overlapping numbered callout badges on top-down view
    label_pos = _assign_non_overlapping_labels(part_centroids, min_sep=16.0)
    for p, (lx, ly) in zip(placed_parts, label_pos):
        bg = "#F59E0B" if p.overrides else ("#0F172A" if not is_black else "#38BDF8")
        fg = "#111827" if (p.overrides or is_black) else "#F8FAFC"
        ax_top.add_patch(
            mpatches.Circle((lx, ly), radius=6.4, facecolor=bg, edgecolor="#FFFFFF", linewidth=1.1, zorder=10)
        )
        ax_top.text(
            lx,
            ly,
            str(p.part_index),
            color=fg,
            fontsize=8.2,
            fontweight="bold",
            ha="center",
            va="center",
            zorder=11,
        )

    # Explicit override callout on Plate 2
    if override_part_center is not None:
        ox, oy = override_part_center
        tx = min(BED_WIDTH_MM - 56, max(56, ox))
        ty = BED_DEPTH_MM + 6.5 if oy > 128 else -8.5
        ax_top.annotate(
            "OVERRIDE: 40% infill + Tree support",
            xy=(ox, oy),
            xytext=(tx, ty),
            color="#FDE68A",
            fontsize=8.0,
            fontweight="bold",
            ha="center",
            va="center",
            bbox=dict(boxstyle="round,pad=0.25", facecolor="#78350F", edgecolor="#F59E0B", lw=1.2),
            arrowprops=dict(arrowstyle="->", color="#F59E0B", lw=1.2),
            zorder=12,
        )

    ax_top.set_title(
        "Top-Down Bed View (256×256 mm | Cyan = 235.5×256 X2D Safe)",
        color="#E2E8F0",
        fontsize=8.9,
        fontweight="bold",
        pad=7,
    )
    ax_top.set_xlabel("X (mm)", color="#94A3B8", fontsize=8.4, labelpad=2)
    ax_top.set_ylabel("Y (mm)", color="#94A3B8", fontsize=8.4, labelpad=2)
    ax_top.tick_params(colors="#94A3B8", labelsize=8)
    for sp in ax_top.spines.values():
        sp.set_color("#334155")

    # --- Right Panel: Isometric 3D Shaded Render (Unified Depth-Sorted Triangles) ---
    ax_iso = fig.add_subplot(gs[1, 1])
    ax_iso.set_facecolor("#1A202B")
    ax_iso.set_aspect("equal", adjustable="box")
    ax_iso.axis("off")

    right, up, eye = _iso_camera_basis(elev_deg=31.0, azim_deg=-52.0)

    # Draw 3D bed plate (Z = 0)
    bed_corners = np.array(
        [[0, 0, 0], [BED_WIDTH_MM, 0, 0], [BED_WIDTH_MM, BED_DEPTH_MM, 0], [0, BED_DEPTH_MM, 0]],
        dtype=np.float64,
    )
    bed_uv, _ = _project_iso(bed_corners, right, up, eye)
    ax_iso.add_patch(
        mpatches.Polygon(
            bed_uv,
            closed=True,
            facecolor="#2B3340" if not is_black else "#3C4657",
            edgecolor="#94A3B8",
            linewidth=1.6,
            zorder=1,
        )
    )
    # Bed grid lines in isometric projection
    for g in range(16, 256, 16):
        lw = 0.65 if g % 64 == 0 else 0.3
        alpha = 0.28 if g % 64 == 0 else 0.13
        p_x, _ = _project_iso(np.array([[g, 0, 0], [g, BED_DEPTH_MM, 0]], dtype=np.float64), right, up, eye)
        p_y, _ = _project_iso(np.array([[0, g, 0], [BED_WIDTH_MM, g, 0]], dtype=np.float64), right, up, eye)
        ax_iso.plot(p_x[:, 0], p_x[:, 1], color="#94A3B8", lw=lw, alpha=alpha, zorder=2)
        ax_iso.plot(p_y[:, 0], p_y[:, 1], color="#94A3B8", lw=lw, alpha=alpha, zorder=2)

    # X2D dual-nozzle safe rectangle on Z=0
    safe_corners = np.array(
        [
            [X2D_CENTERED_X_MIN, 0, 0],
            [X2D_CENTERED_X_MAX, 0, 0],
            [X2D_CENTERED_X_MAX, BED_DEPTH_MM, 0],
            [X2D_CENTERED_X_MIN, BED_DEPTH_MM, 0],
            [X2D_CENTERED_X_MIN, 0, 0],
        ],
        dtype=np.float64,
    )
    safe_uv, _ = _project_iso(safe_corners, right, up, eye)
    ax_iso.plot(safe_uv[:, 0], safe_uv[:, 1], color="#38BDF8", lw=1.4, ls="--", zorder=3)

    # Collect all front-facing triangles across all parts for unified exact depth sorting
    key_light = np.array([0.42, -0.58, 0.70], dtype=np.float64)
    key_light /= np.linalg.norm(key_light)
    fill_light = np.array([-0.62, 0.35, 0.70], dtype=np.float64)
    fill_light /= np.linalg.norm(fill_light)
    rim_light = np.array([-0.35, 0.85, 0.40], dtype=np.float64)
    rim_light /= np.linalg.norm(rim_light)
    half_vec = key_light + eye
    half_vec /= np.linalg.norm(half_vec)

    all_polys: List[np.ndarray] = []
    all_colors: List[np.ndarray] = []
    all_depths: List[np.ndarray] = []

    for p in placed_parts:
        v_world = p.mesh.vertices @ p.rotation.T + p.translation_local
        tris3 = v_world[p.mesh.triangles]  # (T, 3, 3)
        v0, v1, v2 = tris3[:, 0], tris3[:, 1], tris3[:, 2]
        cross = np.cross(v1 - v0, v2 - v0)
        nlen = np.linalg.norm(cross, axis=1)
        valid = nlen > 1e-10
        normals = np.zeros_like(cross)
        normals[valid] = cross[valid] / nlen[valid, None]

        # Back-face culling against orthographic eye vector
        facing = valid & ((normals @ eye) > -0.02)
        sel_tris = tris3[facing]
        sel_n = normals[facing]

        uv_flat, depth_flat = _project_iso(sel_tris.reshape(-1, 3), right, up, eye)
        uv_tris = uv_flat.reshape(-1, 3, 2)
        tri_depth = depth_flat.reshape(-1, 3).mean(axis=1)

        # Dual-light + hemisphere + specular Phong shading
        ndotl_key = np.clip(sel_n @ key_light, 0.0, 1.0)
        ndotl_fill = np.clip(sel_n @ fill_light, 0.0, 1.0)
        ndotl_rim = np.clip(sel_n @ rim_light, 0.0, 1.0)
        hemi = 0.5 * (sel_n[:, 2] + 1.0)
        spec = np.power(np.clip(sel_n @ half_vec, 0.0, 1.0), 22.0)

        if p.overrides:
            # Warm gold-tinted filament highlight for Plate 2 camera mount override
            albedo = np.array([0.96, 0.80, 0.40])
            intensity = 0.24 + 0.56 * ndotl_key + 0.16 * ndotl_fill + 0.12 * hemi
            rgb = albedo[None, :] * intensity[:, None] + 0.18 * spec[:, None]
        elif not is_black:
            # Clean bright White PLA+ with cool shadow tint for crisp bevels
            albedo = np.array([0.95, 0.96, 0.98])
            shadow_tint = np.array([0.74, 0.79, 0.88])
            lit = 0.28 + 0.62 * ndotl_key + 0.14 * ndotl_fill + 0.08 * hemi
            rgb = (
                albedo[None, :] * lit[:, None]
                + shadow_tint[None, :] * (0.14 * (1.0 - ndotl_key))[:, None]
                + 0.12 * spec[:, None]
            )
        else:
            # High-contrast Black/Charcoal PLA+ with crisp rim & specular highlights
            albedo = np.array([0.20, 0.23, 0.29])
            rim_col = np.array([0.55, 0.68, 0.85])
            lit = 0.34 + 0.85 * ndotl_key + 0.28 * ndotl_fill + 0.18 * hemi
            rgb = (
                albedo[None, :] * lit[:, None]
                + rim_col[None, :] * (0.30 * ndotl_rim)[:, None]
                + 0.34 * spec[:, None]
            )

        rgba = np.empty((len(sel_tris), 4), dtype=np.float64)
        rgba[:, :3] = np.clip(rgb, 0.0, 1.0)
        rgba[:, 3] = 1.0

        all_polys.append(uv_tris)
        all_colors.append(rgba)
        all_depths.append(tri_depth)

    cat_polys = np.concatenate(all_polys, axis=0)
    cat_colors = np.concatenate(all_colors, axis=0)
    cat_depths = np.concatenate(all_depths, axis=0)
    order = np.argsort(cat_depths)  # painter's order: farthest first, closest on top

    iso_coll = PolyCollection(
        cat_polys[order],
        facecolors=cat_colors[order],
        edgecolors="none",
        antialiaseds=False,
        zorder=5,
    )
    ax_iso.add_collection(iso_coll)

    # Numbered floating callout badges above each part in isometric view
    for p in placed_parts:
        top_pt = np.array(
            [
                (p.bbox_min[0] + p.bbox_max[0]) * 0.5,
                (p.bbox_min[1] + p.bbox_max[1]) * 0.5,
                p.bbox_max[2] + 6.0,
            ],
            dtype=np.float64,
        )
        uv_lbl, _ = _project_iso(top_pt[None, :], right, up, eye)
        u0, v0 = float(uv_lbl[0, 0]), float(uv_lbl[0, 1])
        bg = "#F59E0B" if p.overrides else ("#0F172A" if not is_black else "#38BDF8")
        fg = "#111827" if (p.overrides or is_black) else "#F8FAFC"
        ax_iso.text(
            u0,
            v0,
            str(p.part_index),
            color=fg,
            fontsize=8.0,
            fontweight="bold",
            ha="center",
            va="center",
            bbox=dict(boxstyle="circle,pad=0.22", facecolor=bg, edgecolor="#FFFFFF", lw=1.0),
            zorder=10,
        )
        if p.overrides:
            ax_iso.annotate(
                f"#{p.part_index} Camera Mount\n40% infill + Tree support",
                xy=(u0, v0),
                xytext=(u0 - 82, v0 - 48),
                color="#FDE68A",
                fontsize=8.0,
                fontweight="bold",
                ha="center",
                va="center",
                bbox=dict(boxstyle="round,pad=0.28", facecolor="#78350F", edgecolor="#F59E0B", lw=1.2),
                arrowprops=dict(arrowstyle="->", color="#F59E0B", lw=1.3),
                zorder=12,
            )

    # Fit isometric view bounds nicely around bed + tallest part
    max_z = max(float(metrics["max_z_mm"]), 45.0)
    box_pts = np.array(
        [
            [0, 0, 0],
            [BED_WIDTH_MM, 0, 0],
            [0, BED_DEPTH_MM, 0],
            [BED_WIDTH_MM, BED_DEPTH_MM, 0],
            [0, 0, max_z + 18],
            [BED_WIDTH_MM, BED_DEPTH_MM, max_z + 18],
        ],
        dtype=np.float64,
    )
    box_uv, _ = _project_iso(box_pts, right, up, eye)
    pad_u = 18.0
    pad_v = 14.0
    ax_iso.set_xlim(float(box_uv[:, 0].min()) - pad_u, float(box_uv[:, 0].max()) + pad_u)
    ax_iso.set_ylim(float(box_uv[:, 1].min()) - pad_v, float(box_uv[:, 1].max()) + pad_v)
    ax_iso.set_title(
        f'Isometric 3D Shaded View (Flat Place-on-Face Orientation  |  Max Z = {metrics["max_z_mm"]:.1f} mm)',
        color="#E2E8F0",
        fontsize=9.4,
        fontweight="bold",
        pad=8,
    )

    # --- Bottom Legend / Part Manifest Table ---
    ax_leg = fig.add_subplot(gs[2, :])
    ax_leg.set_facecolor("#1B212C")
    ax_leg.set_xlim(0, 1)
    ax_leg.set_ylim(0, 1)
    ax_leg.axis("off")
    ax_leg.add_patch(
        mpatches.FancyBboxPatch(
            (0.002, 0.04),
            0.996,
            0.92,
            boxstyle="round,pad=0.008,rounding_size=0.018",
            facecolor="#1E2532",
            edgecolor="#344055",
            linewidth=1.1,
        )
    )

    cols = 2 if len(placed_parts) > 4 else 1
    rows_per_col = math.ceil(len(placed_parts) / cols)
    for idx, p in enumerate(placed_parts):
        col = idx // rows_per_col
        row = idx % rows_per_col
        x_base = 0.017 + col * 0.478
        y_pos = 0.80 - row * (0.68 / max(rows_per_col - 1, 1)) if rows_per_col > 1 else 0.50
        sz = p.bbox_max - p.bbox_min
        pz0 = 0.0 if abs(float(p.bbox_min[2])) < 5e-4 else float(p.bbox_min[2])
        badge_col = "#F59E0B" if p.overrides else ("#0F172A" if not is_black else "#38BDF8")
        badge_txt = "#111827" if (p.overrides or is_black) else "#F8FAFC"
        ax_leg.text(
            x_base,
            y_pos,
            str(p.part_index),
            color=badge_txt,
            fontsize=8.0,
            fontweight="bold",
            ha="center",
            va="center",
            bbox=dict(boxstyle="circle,pad=0.20", facecolor=badge_col, edgecolor="#FFFFFF", lw=0.8),
        )
        override_note = f" [{p.override_badge}]" if p.override_badge else ""
        label_color = "#FDE68A" if p.overrides else "#E2E8F0"
        line = (
            f"{p.mesh.filename}  "
            f"({sz[0]:.1f}×{sz[1]:.1f}×{sz[2]:.1f} mm, {len(p.mesh.triangles):,} tris, "
            f"Z₀={pz0:.3f}){override_note}"
        )
        ax_leg.text(
            x_base + 0.016,
            y_pos,
            line,
            color=label_color,
            fontsize=7.8 if p.overrides else 8.1,
            fontweight="bold" if p.overrides else "normal",
            va="center",
            family="DejaVu Sans",
        )

    out_path.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(out_path, dpi=140, facecolor=fig.get_facecolor())
    plt.close(fig)


# ---------------------------------------------------------------------------
# Main Generation Pipeline
# ---------------------------------------------------------------------------
def generate_all(
    gadget_dir: pathlib.Path,
    out_dir: Optional[pathlib.Path] = None,
    render_previews: bool = True,
) -> Dict[str, Any]:
    """Generate all 5 individual plate 3MFs, combined multi-plate 3MF, and 5 preview PNGs."""
    plates_dir = out_dir if out_dir is not None else (gadget_dir / "cad" / "plates")
    previews_dir = plates_dir / "previews"
    plates_dir.mkdir(parents=True, exist_ok=True)
    if render_previews:
        previews_dir.mkdir(parents=True, exist_ok=True)

    # Load all 20 unique vendored STLs strictly from PART_ORIENTATIONS
    meshes: Dict[str, IndexedMesh] = {}
    for rel_path in sorted(PART_ORIENTATIONS.keys()):
        stl_path = gadget_dir / rel_path
        if not stl_path.is_file():
            raise FileNotFoundError(f"Missing vendored STL: {stl_path}")
        meshes[rel_path] = load_binary_stl_indexed(stl_path, rel_path)

    all_plates: List[Tuple[Dict[str, Any], List[PlacedPart]]] = []
    plate_reports: List[Dict[str, Any]] = []
    next_global_id = 1

    for spec in PLATES_SPEC:
        placed_parts, metrics = pack_plate(spec, meshes, start_global_id=next_global_id)
        next_global_id += len(placed_parts)

        # Fail fast if any geometric constraint is violated
        if metrics["collision_detected"]:
            raise RuntimeError(f"Collision detected on {spec['filename']}")
        if metrics["min_inter_part_xy_clearance_mm"] < MIN_INTER_PART_CLEARANCE_MM - 1e-6:
            raise RuntimeError(
                f"{spec['filename']}: clearance {metrics['min_inter_part_xy_clearance_mm']} mm < {MIN_INTER_PART_CLEARANCE_MM} mm"
            )
        if abs(metrics["min_z_mm"]) > 1e-4:
            raise RuntimeError(f"{spec['filename']}: min_z {metrics['min_z_mm']} != 0")

        plate_3mf_path = plates_dir / spec["filename"]
        write_individual_plate_3mf(plate_3mf_path, spec, placed_parts)
        metrics["bytes"] = plate_3mf_path.stat().st_size
        metrics["sha256"] = hashlib.sha256(plate_3mf_path.read_bytes()).hexdigest()

        if render_previews:
            preview_path = previews_dir / spec["preview_filename"]
            render_plate_preview_png(preview_path, spec, placed_parts, metrics)
            metrics["preview_file"] = f"previews/{spec['preview_filename']}"
            metrics["preview_bytes"] = preview_path.stat().st_size

        metrics["parts"] = [
            {
                "part_index": p.part_index,
                "global_object_id": p.global_object_id,
                "file": p.mesh.rel_path,
                "name": p.mesh.stem,
                "vertices": int(len(p.mesh.vertices)),
                "triangles": int(len(p.mesh.triangles)),
                "ams_slot": p.ams_slot,
                "yaw_deg": p.yaw_deg,
                "bbox_min_mm": [round(float(x), 4) for x in p.bbox_min],
                "bbox_max_mm": [round(float(x), 4) for x in p.bbox_max],
                "overrides": p.overrides,
                "rationale": p.rationale,
            }
            for p in placed_parts
        ]
        all_plates.append((spec, placed_parts))
        plate_reports.append(metrics)

    combined_path = plates_dir / COMBINED_FILENAME
    write_combined_multiplate_3mf(combined_path, all_plates)

    summary = {
        "schema_version": "1.0.0",
        "gadget": "so101-lerobot",
        "printer": "Bambu Lab X2D + AMS",
        "bed_mm": [BED_WIDTH_MM, BED_DEPTH_MM, BED_HEIGHT_MM],
        "x2d_safe_mm": [X2D_SAFE_WIDTH_MM, X2D_SAFE_DEPTH_MM, X2D_SAFE_HEIGHT_MM],
        "plate_stride_mm": BAMBU_PLATE_STRIDE_MM,
        "unique_stl_count": len(meshes),
        "total_part_instances": next_global_id - 1,
        "combined_3mf": {
            "filename": COMBINED_FILENAME,
            "bytes": combined_path.stat().st_size,
            "sha256": hashlib.sha256(combined_path.read_bytes()).hexdigest(),
        },
        "plates": plate_reports,
    }
    return summary


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = argparse.ArgumentParser(
        description="Generate Bambu Lab X2D + AMS plated 3MF files and preview PNGs for SO-101."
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
        default=None,
        help="Optional output directory (default: <gadget-dir>/cad/plates)",
    )
    parser.add_argument(
        "--no-previews",
        action="store_true",
        help="Skip rendering preview PNGs (faster for geometry-only checks)",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Print compact JSON summary to stdout",
    )
    args = parser.parse_args(argv)

    summary = generate_all(
        gadget_dir=args.gadget_dir.resolve(),
        out_dir=args.out_dir.resolve() if args.out_dir else None,
        render_previews=not args.no_previews,
    )
    if args.json:
        print(json.dumps(summary, indent=2))
    else:
        print(
            f"Generated 5 individual plates + {COMBINED_FILENAME} "
            f"({summary['total_part_instances']} instances from {summary['unique_stl_count']} STLs):"
        )
        for p in summary["plates"]:
            sx, sy, sz = p["span_mm"]
            print(
                f"  {p['filename']:34s}  {p['part_count']} parts  "
                f"span={sx:5.1f}x{sy:5.1f}x{sz:4.1f} mm  "
                f"min_clr={p['min_inter_part_xy_clearance_mm']:5.2f} mm  "
                f"min_z={p['min_z_mm']:.5f} mm"
            )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
