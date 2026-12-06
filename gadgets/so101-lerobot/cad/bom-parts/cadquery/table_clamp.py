#!/usr/bin/env python3
"""Offline CadQuery 2.8.0 model: Desk C-Clamp / G-Clamp (65 mm jaw capacity).

OFFLINE DESIGN AUTHORING ONLY — CadQuery (Apache-2.0 wrapping LGPL cadquery-ocp)
is used strictly offline to generate intermediate STL meshes that are shaded and
packed into MIT/permissive runtime .glb assets. It is NEVER imported or linked
by any shipped Rust/WASM code or web build script.

Coordinate frame: Z-up millimeters, clamp lying flat on workbench at z = 0.
"""

from __future__ import annotations

import argparse
import pathlib

import cadquery as cq


def build_parts() -> dict[str, cq.Workplane]:
    # Build C-clamp profile in XY plane (thickness along Z: 0..16 mm) so it rests flat on bench.
    # Overall envelope: ~106 mm long (X) x 72 mm wide (Y) x 16 mm thick (Z).

    # 1. Filleted C-frame body with ribbed I-beam pocket
    outer_pts = [
        (-46.0, -34.0),
        (46.0, -34.0),
        (46.0, -14.0),
        (32.0, -14.0),
        (32.0, -21.0),
        (-28.0, -21.0),
        (-28.0, 21.0),
        (32.0, 21.0),
        (32.0, 11.0),
        (46.0, 11.0),
        (46.0, 34.0),
        (-46.0, 34.0),
    ]
    frame = (
        cq.Workplane("XY")
        .polyline(outer_pts)
        .close()
        .extrude(14.0)
        .edges("|Z")
        .fillet(2.5)
        .edges("#Z")
        .fillet(1.4)
    )

    # Reinforced spine web recess on both top and bottom faces (classic cast C-clamp rib)
    recess_top = (
        cq.Workplane("XY")
        .workplane(offset=11.2)
        .center(-37.0, 0.0)
        .rect(6.0, 44.0)
        .extrude(4.0)
    )
    recess_bot = (
        cq.Workplane("XY")
        .workplane(offset=-1.2)
        .center(-37.0, 0.0)
        .rect(6.0, 44.0)
        .extrude(4.0)
    )
    frame = frame.cut(recess_top).cut(recess_bot)

    # Cylindrical boss at upper jaw (+Y) for threaded spindle
    # Note: Workplane("XZ") has normal -Y (X x Z = -Y), so offset=-34 places the
    # workplane at y=+34 and positive extrude advances toward -Y.
    spindle_boss = (
        cq.Workplane("XZ")
        .workplane(offset=-34.0)
        .center(39.0, 7.0)
        .circle(6.8)
        .extrude(20.0)
    )
    frame = frame.union(spindle_boss)

    # 2. Threaded steel spindle screw + sliding T-bar handle (y=+52 down to y=-4)
    spindle_rod = (
        cq.Workplane("XZ")
        .workplane(offset=-52.0)
        .center(39.0, 7.0)
        .circle(3.6)
        .extrude(56.0)
    )
    # Add visual thread rings along exposed spindle shank (y=+46 down to y=0)
    for y_off in range(-46, 2, 4):
        ring = (
            cq.Workplane("XZ")
            .workplane(offset=float(y_off))
            .center(39.0, 7.0)
            .circle(4.2)
            .extrude(1.6)
        )
        spindle_rod = spindle_rod.union(ring)

    # Sliding T-bar collar + cross pin at y = +52 (outer end of spindle)
    t_collar = (
        cq.Workplane("XZ")
        .workplane(offset=-56.0)
        .center(39.0, 7.0)
        .circle(5.5)
        .extrude(8.0)
    )
    t_bar = (
        cq.Workplane("YZ")
        .workplane(offset=16.0)
        .center(52.0, 7.0)
        .circle(2.4)
        .extrude(46.0)
    )
    t_caps = (
        cq.Workplane("YZ")
        .workplane(offset=14.0)
        .center(52.0, 7.0)
        .circle(3.6)
        .extrude(3.5)
        .union(
            cq.Workplane("YZ")
            .workplane(offset=60.5)
            .center(52.0, 7.0)
            .circle(3.6)
            .extrude(3.5)
        )
    )
    spindle = spindle_rod.union(t_collar).union(t_bar).union(t_caps)

    # 3. Articulated swivel clamping pad (at inner tip of spindle y=-4) + opposite anvil cap (y=-14)
    swivel_pad = (
        cq.Workplane("XZ")
        .workplane(offset=3.0)
        .center(39.0, 7.0)
        .circle(8.2)
        .extrude(4.2)
        .edges()
        .fillet(0.8)
    )
    anvil_pad = (
        cq.Workplane("XZ")
        .workplane(offset=11.0)
        .center(39.0, 7.0)
        .circle(7.8)
        .extrude(3.0)
        .edges()
        .fillet(0.6)
    )
    pads = swivel_pad.union(anvil_pad)

    return {
        "table_clamp_frame": frame,
        "table_clamp_spindle": spindle,
        "table_clamp_pad": pads,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Export table C-clamp STLs via CadQuery.")
    parser.add_argument(
        "--out-dir",
        type=pathlib.Path,
        default=pathlib.Path("/tmp/so101-bom-intermediate/cadquery"),
    )
    args = parser.parse_args()
    args.out_dir.mkdir(parents=True, exist_ok=True)
    for name, solid in build_parts().items():
        out = args.out_dir / f"{name}.stl"
        cq.exporters.export(solid, str(out), tolerance=0.14, angularTolerance=0.32)
        print(f"Exported {out.name} ({out.stat().st_size} B)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
