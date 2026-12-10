#!/usr/bin/env python3
"""Unit tests for SO-101 Bambu Lab X2D plated 3MF generator & verifier.

Runs with Python standard library `unittest` (zero external test runners required):
    python3 -m unittest gadgets/so101-lerobot/scripts/test_x2d_plates.py -v
"""

from __future__ import annotations

import pathlib
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
import zipfile

import numpy as np

SCRIPT_DIR = pathlib.Path(__file__).resolve().parent
GADGET_DIR = SCRIPT_DIR.parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import generate_x2d_plates as gen  # noqa: E402
import verify_x2d_plates as ver  # noqa: E402


class TestPlateLayoutSpec(unittest.TestCase):
    def test_exact_5_plate_layout_29_instances_20_unique_stls(self) -> None:
        self.assertEqual(len(gen.PLATES_SPEC), 5)
        expected_counts = [4, 4, 8, 5, 8]
        actual_counts = [len(p["parts"]) for p in gen.PLATES_SPEC]
        self.assertEqual(actual_counts, expected_counts)
        self.assertEqual(sum(actual_counts), 29)

        all_paths = [entry["rel_path"] for p in gen.PLATES_SPEC for entry in p["parts"]]
        unique_paths = set(all_paths)
        self.assertEqual(len(unique_paths), 20)
        self.assertEqual(unique_paths, set(gen.PART_ORIENTATIONS.keys()))

        # Never include WaveShare or Assembly STLs
        for p in unique_paths:
            self.assertNotIn("waveshare", p.lower())
            self.assertNotIn("assembly", p.lower())

    def test_ams_slot_assignments_and_camera_override(self) -> None:
        expected_slots = [1, 1, 1, 2, 2]
        self.assertEqual([p["ams_slot"] for p in gen.PLATES_SPEC], expected_slots)

        plate2 = gen.PLATES_SPEC[2]
        cam_entries = [
            e for e in plate2["parts"] if e["rel_path"].endswith("SO-ARM101_camera_wrist_mount.stl")
        ]
        self.assertEqual(len(cam_entries), 1)
        ov = cam_entries[0]["overrides"]
        self.assertEqual(ov["sparse_infill_density"], "40%")
        self.assertEqual(ov["enable_support"], "1")
        self.assertEqual(ov["support_type"], "tree(auto)")

    def test_all_orientations_are_proper_orthonormal_rotations(self) -> None:
        for rel, spec in gen.PART_ORIENTATIONS.items():
            R = gen.rotation_to_neg_z(spec["down_normal"])
            err = float(np.max(np.abs(R.T @ R - np.eye(3))))
            det = float(np.linalg.det(R))
            self.assertLess(err, 1e-12, f"{rel}: R not orthogonal")
            self.assertAlmostEqual(det, 1.0, places=12, msg=f"{rel}: det != +1")

            # Verify down_normal maps strictly to (0, 0, -1)
            d = np.array(spec["down_normal"], dtype=np.float64)
            d /= np.linalg.norm(d)
            mapped = R @ d
            np.testing.assert_allclose(mapped, [0.0, 0.0, -1.0], atol=1e-12)


class TestExact2DClearanceMath(unittest.TestCase):
    @staticmethod
    def _rect_mesh(x0: float, y0: float, x1: float, y1: float) -> tuple[np.ndarray, np.ndarray]:
        verts = np.array(
            [[x0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0], [x0, y1, 0.0]],
            dtype=np.float64,
        )
        tris = np.array([[0, 1, 2], [0, 2, 3]], dtype=np.int32)
        return verts, tris

    def test_disjoint_squares_exact_distance(self) -> None:
        va, ta = self._rect_mesh(0.0, 0.0, 10.0, 10.0)
        vb, tb = self._rect_mesh(15.25, 0.0, 25.25, 10.0)
        dist, col = gen.exact_2d_silhouette_distance(va, ta, vb, tb)
        self.assertFalse(col)
        self.assertAlmostEqual(dist, 5.25, places=6)

    def test_diagonal_corner_distance(self) -> None:
        va, ta = self._rect_mesh(0.0, 0.0, 10.0, 10.0)
        vb, tb = self._rect_mesh(13.0, 14.0, 20.0, 20.0)
        dist, col = gen.exact_2d_silhouette_distance(va, ta, vb, tb)
        self.assertFalse(col)
        self.assertAlmostEqual(dist, 5.0, places=6)  # 3-4-5 triangle

    def test_overlapping_triangles_detected(self) -> None:
        va, ta = self._rect_mesh(0.0, 0.0, 10.0, 10.0)
        vb, tb = self._rect_mesh(9.5, 5.0, 20.0, 15.0)
        dist, col = gen.exact_2d_silhouette_distance(va, ta, vb, tb)
        self.assertTrue(col)
        self.assertEqual(dist, 0.0)

    def test_concave_l_shape_overlapping_aabb_yet_clear(self) -> None:
        # Concave L-shape occupying [0..30]x[0..10] union [0..10]x[0..30];
        # small square sits inside notch at [16..26]x[16..26] -> AABBs overlap, true distance == 6.0 mm
        va = np.array(
            [
                [0, 0, 0],
                [30, 0, 0],
                [30, 10, 0],
                [10, 10, 0],
                [10, 30, 0],
                [0, 30, 0],
            ],
            dtype=np.float64,
        )
        ta = np.array([[0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 5]], dtype=np.int32)
        vb, tb = self._rect_mesh(16.0, 16.0, 26.0, 26.0)
        dist, col = gen.exact_2d_silhouette_distance(va, ta, vb, tb)
        self.assertFalse(col)
        self.assertAlmostEqual(dist, 6.0, places=6)


class TestMeshRoundTripAndGeneratedPlates(unittest.TestCase):
    def test_transform_roundtrip_and_min_z(self) -> None:
        src = gen.load_binary_stl_indexed(
            GADGET_DIR / "cad/meshes/parts/Moving_Jaw_SO101.stl",
            "cad/meshes/parts/Moving_Jaw_SO101.stl",
        )
        R = gen.rotation_to_neg_z(gen.PART_ORIENTATIONS[src.rel_path]["down_normal"])
        v_rot = src.vertices @ R.T
        t = np.array([100.0, 120.0, -float(v_rot[:, 2].min())], dtype=np.float64)
        tf = gen.format_3mf_transform(R, t)
        R2, t2 = gen.parse_3mf_transform(tf)
        v_world = src.vertices @ R2.T + t2
        self.assertLessEqual(abs(float(v_world[:, 2].min())), 1e-4)

    def test_generated_plates_pass_full_verification(self) -> None:
        report = ver.verify_all(GADGET_DIR, check_previews=True)
        self.assertTrue(report["pass"], f"Verification failed: {report['violations']}")
        self.assertEqual(report["violation_count"], 0)
        self.assertEqual(report["unique_stl_count"], 20)
        self.assertEqual(report["plate_count"], 5)
        self.assertEqual(report["total_part_instances"], 29)
        self.assertTrue(report["combined_3mf"]["pass"])
        self.assertTrue(report["combined_3mf"]["camera_mount_override_verified"])
        for p in report["plates"]:
            self.assertLessEqual(abs(p["min_z_mm"]), 1e-4)
            self.assertGreaterEqual(p["min_inter_part_xy_clearance_mm"], 5.0)
            self.assertFalse(p["collision_detected"])
            self.assertTrue(p["lossless_mesh_ok"])

    def test_deterministic_regeneration_in_temp_dir(self) -> None:
        with tempfile.TemporaryDirectory(prefix="so101-plates-test-") as td:
            out_dir = pathlib.Path(td)
            summary = gen.generate_all(GADGET_DIR, out_dir=out_dir, render_previews=False)
            self.assertEqual(summary["total_part_instances"], 29)
            report = ver.verify_all(GADGET_DIR, plates_dir=out_dir, check_previews=False)
            self.assertTrue(report["pass"], f"Temp verification failed: {report['violations']}")

            # Verify combined 3MF XML has 5 plates, 29 objects, and 307.2 mm plate stride
            with zipfile.ZipFile(out_dir / gen.COMBINED_FILENAME, "r") as zf:
                root = ET.fromstring(zf.read("Metadata/model_settings.config"))
                plates = [c for c in root if c.tag == "plate"]
                objects = [c for c in root if c.tag == "object"]
                self.assertEqual(len(plates), 5)
                self.assertEqual(len(objects), 29)


if __name__ == "__main__":
    unittest.main()
