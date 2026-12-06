#!/usr/bin/env python3
"""Offline CadQuery 2.8.0 models: SO-101 Precision Fasteners (M3x6, M2x6, M3x8, M3 Hex Nut, Brass Standoff).

OFFLINE DESIGN AUTHORING ONLY — CadQuery (Apache-2.0 wrapping LGPL cadquery-ocp)
is used strictly offline to generate intermediate STL meshes that are shaded and
packed into MIT/permissive runtime .glb assets. It is NEVER imported or linked
by any shipped Rust/WASM code or web build script.

Coordinate frame: Z-up millimeters, bottom grounded at z = 0.
"""

from __future__ import annotations

import argparse
import pathlib

import cadquery as cq


def make_pan_head_phillips_screw(
    shank_dia: float,
    shank_len: float,
    head_dia: float,
    head_h: float,
    slot_len: float,
    slot_w: float,
) -> cq.Workplane:
    """ISO 7045-style pan-head machine screw with authentic Phillips cross recess."""
    shank = (
        cq.Workplane("XY")
        .circle(shank_dia * 0.5)
        .extrude(shank_len)
        .edges("<Z")
        .chamfer(shank_dia * 0.12)
    )
    head = (
        cq.Workplane("XY")
        .workplane(offset=shank_len)
        .circle(head_dia * 0.5)
        .extrude(head_h)
        .edges(">Z")
        .fillet(head_h * 0.42)
    )
    screw = shank.union(head)

    # Phillips cross-recess cutout on top of pan head
    slot_depth = head_h * 0.55
    slot_z = shank_len + head_h - slot_depth
    cross_a = (
        cq.Workplane("XY")
        .workplane(offset=slot_z)
        .rect(slot_len, slot_w)
        .extrude(slot_depth + 0.5)
    )
    cross_b = (
        cq.Workplane("XY")
        .workplane(offset=slot_z)
        .rect(slot_w, slot_len)
        .extrude(slot_depth + 0.5)
    )
    return screw.cut(cross_a).cut(cross_b)


def make_m3_hex_nut() -> cq.Workplane:
    """DIN 934 M3 hex nut (5.5 mm across flats, 2.4 mm thick, M3 bore)."""
    # Across flats s = 5.5 mm -> circumdiameter d = s / cos(30 deg) = 6.351 mm
    nut = (
        cq.Workplane("XY")
        .polygon(6, 6.35)
        .extrude(2.4)
        .edges("#Z")
        .chamfer(0.28)
    )
    bore = cq.Workplane("XY").workplane(offset=-0.5).circle(1.45).extrude(3.5)
    return nut.cut(bore)


def make_brass_pcb_standoff() -> cq.Workplane:
    """M2.5 hex brass PCB mounting standoff (4.8 mm hex body, 8 mm height + 4 mm male stud)."""
    hex_body = (
        cq.Workplane("XY")
        .workplane(offset=4.0)
        .polygon(6, 5.4)
        .extrude(8.0)
        .edges("#Z")
        .chamfer(0.25)
    )
    male_stud = (
        cq.Workplane("XY")
        .circle(1.25)
        .extrude(4.2)
        .edges("<Z")
        .chamfer(0.2)
    )
    female_bore = (
        cq.Workplane("XY")
        .workplane(offset=7.5)
        .circle(1.15)
        .extrude(5.5)
    )
    return hex_body.union(male_stud).cut(female_bore)


def build_parts() -> dict[str, cq.Workplane]:
    return {
        "fastener_m3x6_screw": make_pan_head_phillips_screw(3.0, 6.0, 5.8, 2.2, 3.2, 0.85),
        "fastener_m2x6_screw": make_pan_head_phillips_screw(2.0, 6.0, 4.0, 1.6, 2.2, 0.65),
        "fastener_m3x8_screw": make_pan_head_phillips_screw(3.0, 8.0, 5.8, 2.2, 3.2, 0.85),
        "fastener_m3_hex_nut": make_m3_hex_nut(),
        "fastener_brass_standoff": make_brass_pcb_standoff(),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Export SO-101 fastener STLs via CadQuery.")
    parser.add_argument(
        "--out-dir",
        type=pathlib.Path,
        default=pathlib.Path("/tmp/so101-bom-intermediate/cadquery"),
    )
    args = parser.parse_args()
    args.out_dir.mkdir(parents=True, exist_ok=True)
    for name, solid in build_parts().items():
        out = args.out_dir / f"{name}.stl"
        cq.exporters.export(solid, str(out), tolerance=0.06, angularTolerance=0.35)
        print(f"Exported {out.name} ({out.stat().st_size} B)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
