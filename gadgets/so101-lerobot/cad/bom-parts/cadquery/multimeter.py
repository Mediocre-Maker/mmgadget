#!/usr/bin/env python3
"""Offline CadQuery 2.8.0 model: Entry-Level Digital Multimeter (134 x 72 x 32 mm).

OFFLINE DESIGN AUTHORING ONLY — CadQuery (Apache-2.0 wrapping LGPL cadquery-ocp)
is used strictly offline to generate intermediate STL meshes that are shaded and
packed into MIT/permissive runtime .glb assets. It is NEVER imported or linked
by any shipped Rust/WASM code or web build script.

Coordinate frame: Z-up millimeters, resting flat on back holster at z = 0,
LCD display at +Y (top), banana jack sockets at -Y (bottom).
"""

from __future__ import annotations

import argparse
import pathlib

import cadquery as cq


def build_parts() -> dict[str, cq.Workplane]:
    # 1. Protective yellow rubber bumper holster (72 x 134 x 31 mm, generous fillets)
    holster_outer = (
        cq.Workplane("XY")
        .rect(72.0, 134.0)
        .extrude(30.0)
        .edges("|Z")
        .fillet(8.0)
        .edges("#Z")
        .fillet(3.5)
    )
    holster_cavity = (
        cq.Workplane("XY")
        .workplane(offset=6.0)
        .rect(62.0, 122.0)
        .extrude(26.0)
        .edges("|Z")
        .fillet(5.0)
    )
    holster = holster_outer.cut(holster_cavity)

    # 2. Dark-gray instrument faceplate seated inside holster with recessed LCD bezel & jack holes
    body = (
        cq.Workplane("XY")
        .workplane(offset=5.5)
        .rect(61.6, 121.6)
        .extrude(22.5)
        .edges("|Z")
        .fillet(4.8)
    )
    # Recessed LCD window bezel near +Y
    lcd_recess = (
        cq.Workplane("XY")
        .workplane(offset=24.8)
        .center(0.0, 38.0)
        .rect(48.0, 26.0)
        .extrude(4.5)
        .edges("|Z")
        .fillet(2.0)
    )
    body = body.cut(lcd_recess)

    # Recessed circular dial well in center
    dial_well = (
        cq.Workplane("XY")
        .workplane(offset=26.2)
        .center(0.0, -4.0)
        .circle(21.5)
        .extrude(3.0)
    )
    body = body.cut(dial_well)

    # 3 recessed banana jack bores near -Y (10A, COM, V-Ohm-mA)
    for jx in (-17.5, 0.0, 17.5):
        bore = (
            cq.Workplane("XY")
            .workplane(offset=21.0)
            .center(jx, -44.0)
            .circle(4.2)
            .extrude(9.0)
        )
        body = body.cut(bore)

    # 3. LCD glass display panel sitting cleanly in recess
    lcd = (
        cq.Workplane("XY")
        .workplane(offset=24.5)
        .center(0.0, 38.0)
        .rect(45.5, 23.5)
        .extrude(1.4)
        .edges("|Z")
        .fillet(1.2)
    )

    # 4. Stepped rotary selector dial with ergonomic pointer bar
    dial_disc = (
        cq.Workplane("XY")
        .workplane(offset=26.2)
        .center(0.0, -4.0)
        .circle(18.5)
        .extrude(3.8)
        .edges(">Z")
        .fillet(0.9)
    )
    dial_bar = (
        cq.Workplane("XY")
        .workplane(offset=29.5)
        .center(0.0, -4.0)
        .transformed(rotate=(0, 0, 28))
        .rect(7.2, 34.0)
        .extrude(6.0)
        .edges("|Z")
        .fillet(1.4)
        .edges(">Z")
        .fillet(1.0)
    )
    dial = dial_disc.union(dial_bar)

    # 5. Banana jack collars (red 10A / V-Ohm-mA + black COM) & hold/backlight buttons
    red_jacks = (
        cq.Workplane("XY")
        .workplane(offset=26.8)
        .center(-17.5, -44.0)
        .circle(5.6)
        .circle(3.4)
        .extrude(2.2)
        .union(
            cq.Workplane("XY")
            .workplane(offset=26.8)
            .center(17.5, -44.0)
            .circle(5.6)
            .circle(3.4)
            .extrude(2.2)
        )
    )
    com_jack_and_btns = (
        cq.Workplane("XY")
        .workplane(offset=26.8)
        .center(0.0, -44.0)
        .circle(5.6)
        .circle(3.4)
        .extrude(2.2)
        .union(
            cq.Workplane("XY")
            .workplane(offset=27.6)
            .center(-16.0, 19.5)
            .rect(11.0, 5.5)
            .extrude(2.2)
            .edges(">Z")
            .fillet(0.6)
        )
        .union(
            cq.Workplane("XY")
            .workplane(offset=27.6)
            .center(16.0, 19.5)
            .rect(11.0, 5.5)
            .extrude(2.2)
            .edges(">Z")
            .fillet(0.6)
        )
    )

    return {
        "multimeter_holster": holster,
        "multimeter_body": body,
        "multimeter_lcd": lcd,
        "multimeter_dial": dial,
        "multimeter_jacks_red": red_jacks,
        "multimeter_jacks_dark": com_jack_and_btns,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Export digital multimeter STLs via CadQuery.")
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
