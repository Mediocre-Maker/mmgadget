#!/usr/bin/env python3
"""Offline CadQuery 2.8.0 model: Precision Magnetic Phillips Screwdriver (PH #1 / PH #0).

OFFLINE DESIGN AUTHORING ONLY — CadQuery (Apache-2.0 wrapping LGPL cadquery-ocp)
is used strictly offline to generate intermediate STL meshes that are shaded and
packed into MIT/permissive runtime .glb assets. It is NEVER imported or linked
by any shipped Rust/WASM code or web build script.

Coordinate frame: Z-up millimeters, lying horizontally along X (handle at -X,
Phillips cross tip at +X), grounded cleanly so bottom touches z = 0 after import.
"""

from __future__ import annotations

import argparse
import math
import pathlib

import cadquery as cq


def build_parts() -> dict[str, cq.Workplane]:
    # Total length ~175 mm: handle (-85..-5 mm), collar (-5..+4 mm),
    # steel shaft (+4..+88 mm) with 4-wing Phillips cross tip.
    # Build upright along Z first (z = 0 at swivel cap tail, z = 175 at tip),
    # then rotate +90 deg about Y so it lies flat along X for workbench staging.

    # 1. Fluted ergonomic precision handle (z = 12..94 mm, max dia ~15 mm)
    handle_pts = [
        (0.0, 12.0),
        (5.4, 12.0),
        (6.4, 16.0),
        (7.4, 34.0),
        (7.2, 58.0),
        (6.1, 76.0),
        (5.4, 86.0),
        (6.2, 91.0),
        (5.0, 94.0),
        (0.0, 94.0),
    ]
    handle = (
        cq.Workplane("XZ")
        .polyline(handle_pts)
        .close()
        .revolve(360, (0, 0, 0), (0, 1, 0))
    )

    # Subtract 6 ergonomic longitudinal finger flutes around grip mid-section
    flute_r = 1.65
    flute_ring = 7.8
    for i in range(6):
        ang = math.radians(i * 60.0)
        fx = flute_ring * math.cos(ang)
        fy = flute_ring * math.sin(ang)
        flute = (
            cq.Workplane("XY")
            .workplane(offset=22.0)
            .center(fx, fy)
            .circle(flute_r)
            .extrude(52.0)
        )
        handle = handle.cut(flute)

    # 2. Free-spinning palm swivel cap + front bolster collar
    cap_pts = [
        (0.0, 0.0),
        (4.2, 0.0),
        (6.2, 2.2),
        (6.5, 6.5),
        (5.6, 11.8),
        (0.0, 11.8),
    ]
    swivel_cap = (
        cq.Workplane("XZ")
        .polyline(cap_pts)
        .close()
        .revolve(360, (0, 0, 0), (0, 1, 0))
    )
    collar = (
        cq.Workplane("XY")
        .workplane(offset=93.8)
        .circle(4.8)
        .extrude(6.5)
        .edges(">Z")
        .fillet(0.8)
    )
    cap_and_collar = swivel_cap.union(collar)

    # 3. Chrome-vanadium steel shaft + conical taper + 4-wing Phillips cross tip
    shaft_cyl = (
        cq.Workplane("XY")
        .workplane(offset=100.0)
        .circle(1.9)
        .extrude(65.0)
    )
    tip_cone = (
        cq.Workplane("XY")
        .workplane(offset=165.0)
        .circle(1.9)
        .workplane(offset=10.0)
        .circle(0.55)
        .loft()
    )
    shaft = shaft_cyl.union(tip_cone)

    # Carve 4 radial Phillips flutes at 45/135/225/315 deg on the tapered tip
    for i in range(4):
        ang = 45.0 + i * 90.0
        cutter = (
            cq.Workplane("XY")
            .workplane(offset=166.5)
            .transformed(rotate=(0, 0, ang))
            .center(1.85, 0.0)
            .rect(2.0, 1.35)
            .extrude(10.0)
        )
        shaft = shaft.cut(cutter)

    # Rotate +90 deg around Y (so tail is at x=-87.5, tip at x=+87.5) and ground at z=0
    def orient(wp: cq.Workplane) -> cq.Workplane:
        return (
            wp.translate((0.0, 0.0, -87.5))
            .rotate((0, 0, 0), (0, 1, 0), 90.0)
            .translate((0.0, 0.0, 7.4))
        )

    return {
        "screwdriver_phillips_handle": orient(handle),
        "screwdriver_phillips_cap": orient(cap_and_collar),
        "screwdriver_phillips_shaft": orient(shaft),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Export Phillips screwdriver STLs via CadQuery.")
    parser.add_argument(
        "--out-dir",
        type=pathlib.Path,
        default=pathlib.Path("/tmp/so101-bom-intermediate/cadquery"),
    )
    args = parser.parse_args()
    args.out_dir.mkdir(parents=True, exist_ok=True)
    for name, solid in build_parts().items():
        out = args.out_dir / f"{name}.stl"
        cq.exporters.export(solid, str(out), tolerance=0.10, angularTolerance=0.28)
        print(f"Exported {out.name} ({out.stat().st_size} B)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
