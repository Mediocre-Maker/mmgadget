# Third-Party Notices

This gadget package (`gadgets/so101-lerobot`) is released under the **MIT License** (see repository root `LICENSE`) for all original manifests, BOM schemas, safety scenarios, scripts, documentation, and Rust/WASM source code.

It bundles and adapts third-party open-source mechanical meshes, kinematics definitions, and software libraries under the permissive licenses below.

---

## 1. TheRobotStudio / SO-ARM100 (Apache-2.0)

- **Repository**: <https://github.com/TheRobotStudio/SO-ARM100>
- **License**: Apache License, Version 2.0
- **Pinned Upstream Commit**: `141aea7bcac2744d92998e30268c413202a56f96` (`main`)
- **Vendored Assets** (unmodified binary STLs, checksummed in `cad/upstream-manifest.json`):
  - `STL/Gauges/`: `Gauge_0.STL`, `Gauge_tight_1.STL`, `Lego_Size_Test_02_zero.STL`, `Lego_Size_Test_02_minuspoint1.STL`
  - `STL/SO101/Individual/`: `Base_SO101.stl`, `Base_motor_holder_SO101.stl`, `Motor_holder_SO101_Base.stl`, `Motor_holder_SO101_Wrist.stl`, `Rotation_Pitch_SO101.stl`, `Upper_arm_SO101.stl`, `Under_arm_SO101.stl`, `Wrist_Roll_Pitch_SO101.stl`, `Seeedstudio_Mounting_Plate_SO101.stl`, `Wrist_Roll_Follower_SO101.stl`, `Moving_Jaw_SO101.stl`, `Wrist_Roll_SO101.stl`, `Handle_SO101.stl`, `Trigger_SO101.stl`
  - `Optional/Mount_Helper/stl/mount_helper v2.stl` (vendored as `cad/meshes/optional/mount_helper_v2.stl`)
  - `Optional/SO101_Wrist_Cam_Hex-Nut_Mount_32x32_UVC_Module/stl/SO-ARM101_camera_wrist_mount.stl` (vendored as `cad/meshes/optional/SO-ARM101_camera_wrist_mount.stl`)
- **Derived Assets & Kinematics**:
  - Ready-to-slice Bambu Lab X2D + AMS plated `.3mf` files under `cad/plates/` (`Plate0_Gauges.3mf` .. `Plate4_Leader_Small_Black.3mf` and `SO101_X2D_AllPlates.3mf`) and preview PNGs under `cad/plates/previews/`, generated reproducibly from the 20 vendored Apache-2.0 binary STLs using clean-room MIT Python scripts (`scripts/generate_x2d_plates.py`, `scripts/verify_x2d_plates.py`, NumPy/Matplotlib). The embedded triangle meshes remain subject to the upstream Apache-2.0 license.
  - Binary glTF 2.0 (`.glb`) web meshes generated at build time from the vendored STLs via `scripts/stl_to_glb.py` (mm-to-meters scaling `0.001` and Z-up to Y-up rotation `Rx(-90 deg)`).
  - 6-DOF SO-101 forward kinematics link frames, joint origins, axes, and limits in `web-app/crates/so101-core/src/kinematics.rs`, adapted from `Simulation/SO101/so101_new_calib.urdf` and `Simulation/SO101/so101_leader_new_calib.urdf`.

Copyright TheRobotStudio and SO-ARM100 contributors. Licensed under the Apache License, Version 2.0 (<https://www.apache.org/licenses/LICENSE-2.0>).

---

## 2. Hugging Face LeRobot (Apache-2.0)

- **Repository**: <https://github.com/huggingface/lerobot>
- **License**: Apache License, Version 2.0
- **Usage**: Reference for SO-101 assembly fastener counts, leader/follower servo gear-ratio assignments, `lerobot-setup-motors` / `lerobot-calibrate` workflow, and J5 full-turn calibration behavior documented in `bom/so101_pro.toml`, `scenarios/`, and `README.md`.

Copyright Hugging Face Inc. and LeRobot contributors. Licensed under the Apache License, Version 2.0 (<https://www.apache.org/licenses/LICENSE-2.0>).

---

## 3. Rust & WebAssembly Dependencies (`web-app/` Isolated Workspace)

The interactive 3D web viewer under `gadgets/so101-lerobot/web-app/` is an isolated Cargo workspace (kept completely separate from the zero-dependency `crates/mmgadget-cli`) and uses the following permissively licensed open-source crates:

- **Bevy (`bevy` 0.20.1)** — Dual-licensed under **MIT OR Apache-2.0** (<https://github.com/bevyengine/bevy>)
- **wgpu (`wgpu` 30.x)** — Dual-licensed under **MIT OR Apache-2.0** (<https://github.com/gfx-rs/wgpu>)
- **`bevy_egui` (0.43.1)** — Licensed under **MIT** (<https://github.com/vladbat00/bevy_egui>)
- **`egui` (0.36.x)** — Dual-licensed under **MIT OR Apache-2.0** (<https://github.com/emilk/egui>)
- **`wasm-bindgen` / `js-sys` / `web-sys`** — Dual-licensed under **MIT OR Apache-2.0** (<https://github.com/rustwasm/wasm-bindgen>)
- **`serde` / `toml` / `glam`** — Dual-licensed under **MIT OR Apache-2.0**

No GPL or LGPL libraries are linked into or required by any shipped Rust/WASM runtime binary or `web-app/scripts/build_web.sh`.

---

## 4. Offline-Only 3D Asset Authoring Tools (Not Shipped in Runtime)

The non-printed 3D BOM `.glb` meshes in `web-app/web/assets/meshes/bom/` are original hardware models generated offline from parametric CAD sources and committed as compact glTF 2.0 binaries so `web-app/scripts/build_web.sh` runs with zero external CAD/DCC dependencies. The following offline authoring tools are **strictly design-time only** and are NEVER linked into or required by shipped Rust/WASM code:

- **CadQuery 2.8.0 (`cad/bom-parts/cadquery/*.py`)** — Apache-2.0 Python API wrapping `cadquery-ocp` (LGPL-2.1) and `casadi` (LGPL-3.0). Invoked offline via `uv run --with cadquery==2.8.0` exclusively to export intermediate STL geometry for filleted tools and precision fasteners (`screwdriver_phillips`, `table_clamp`, `flush_cutter`, `multimeter`, `fasteners`).
- **Blender 5.x (`scripts/build_bom_visuals.py`)** — GPL-3.0 offline 3D authoring suite used headless to apply PBR shading, model flexible cables/consumables, and pack compact `.glb` outputs (outputs created in Blender are owned by their author and distributed here under MIT).
- **Forma-Pipe / `mmcad` (`cad/bom-parts/mmcad/*.forma`)** — Pure-Rust parametric polyhedral CAD engine used offline to generate mechanical envelopes (`sts3215_servo`, `seeed_driver_board`, `psu_brick`, `pla_spool`, `power_strip`, `bed_scraper`, `fastener_tray`).
