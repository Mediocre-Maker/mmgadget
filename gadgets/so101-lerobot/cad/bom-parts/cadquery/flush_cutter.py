#!/usr/bin/env python3
"""Offline CadQuery 2.8.0 model: Precision Micro Flush Side Cutters (~130 mm).

OFFLINE DESIGN AUTHORING ONLY — CadQuery (Apache-2.0 wrapping LGPL cadquery-ocp)
is used strictly offline to generate intermediate STL meshes that are shaded and
packed into MIT/permissive runtime .glb assets. It is NEVER imported or linked
by any shipped Rust/WASM code or web build script.

Coordinate frame: Z-up millimeters, resting flat on workbench at z = 0, jaws toward +X.
"""

from __future__ import annotations

import argparse
import pathlib

import cadquery as cq


def build_parts() -> dict[str, cq.Workplane]:
    # Total length ~132 mm (handles x = -80..+12, pivot at x = +14, angled jaws x = +14..+48).

    # 1. Hardened-steel angled flush cutter jaws + pivot hinge + internal tangs
    jaw_top = (
        cq.Workplane("XY")
        .workplane(offset=2.0)
        .polyline([
            (4.0, 2.2),
            (18.0, 8.2),
            (46.0, 2.8),
            (48.0, 0.8),
            (22.0, 0.6),
            (12.0, -2.0),
        ])
        .close()
        .extrude(5.5)
        .edges(">Z")
        .chamfer(0.55)
    )
    jaw_bot = (
        cq.Workplane("XY")
        .workplane(offset=2.0)
        .polyline([
            (4.0, -2.2),
            (18.0, -8.2),
            (46.0, -2.8),
            (48.0, -0.8),
            (22.0, -0.6),
            (12.0, 2.0),
        ])
        .close()
        .extrude(5.5)
        .edges(">Z")
        .chamfer(0.55)
    )
    pivot_hub = (
        cq.Workplane("XY")
        .workplane(offset=1.5)
        .center(14.0, 0.0)
        .circle(6.8)
        .extrude(6.5)
        .edges()
        .fillet(0.6)
    )
    pivot_rivet = (
        cq.Workplane("XY")
        .workplane(offset=1.0)
        .center(14.0, 0.0)
        .circle(2.8)
        .extrude(7.5)
    )
    jaws = jaw_top.union(jaw_bot).union(pivot_hub).union(pivot_rivet)

    # 2. Ergonomic curved dipped vinyl handles (upper + lower arms)
    grip_upper = (
        cq.Workplane("XY")
        .workplane(offset=0.5)
        .polyline([
            (6.0, 6.2),
            (-16.0, 12.5),
            (-48.0, 19.5),
            (-76.0, 25.0),
            (-80.0, 19.5),
            (-72.0, 13.0),
            (-42.0, 9.2),
            (-14.0, 4.8),
            (5.0, 1.5),
        ])
        .close()
        .extrude(8.5)
        .edges("|Z")
        .fillet(1.4)
        .edges("#Z")
        .fillet(1.3)
    )
    grip_lower = (
        cq.Workplane("XY")
        .workplane(offset=0.5)
        .polyline([
            (6.0, -6.2),
            (-16.0, -12.5),
            (-48.0, -19.5),
            (-76.0, -25.0),
            (-80.0, -19.5),
            (-72.0, -13.0),
            (-42.0, -9.2),
            (-14.0, -4.8),
            (5.0, -1.5),
        ])
        .close()
        .extrude(8.5)
        .edges("|Z")
        .fillet(1.4)
        .edges("#Z")
        .fillet(1.3)
    )
    grips = grip_upper.union(grip_lower)

    # 3. Return leaf spring tucked between handle shanks
    spring = (
        cq.Workplane("XY")
        .workplane(offset=3.2)
        .polyline([
            (-6.0, 5.0),
            (-32.0, 3.0),
            (-36.0, 0.0),
            (-32.0, -3.0),
            (-6.0, -5.0),
            (-6.0, -3.2),
            (-29.0, -1.4),
            (-31.0, 0.0),
            (-29.0, 1.4),
            (-6.0, 3.2),
        ])
        .close()
        .extrude(3.0)
    )

    return {
        "flush_cutter_jaws": jaws,
        "flush_cutter_grips": grips,
        "flush_cutter_spring": spring,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Export flush side cutter STLs via CadQuery.")
    parser.add_argument(
        "--out-dir",
        type=pathlib.Path,
        default=pathlib.Path("/tmp/so101-bom-intermediate/cadquery"),
    )
    args = parser.parse_args()
    args.out_dir.mkdir(parents=True, exist_ok=True)
    for name, solid in build_parts().items():
        out = args.out_dir / f"{name}.stl"
        cq.exporters.export(solid, str(out), tolerance=0.12, angularTolerance=0.30)
        print(f"Exported {out.name} ({out.stat().st_size} B)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
