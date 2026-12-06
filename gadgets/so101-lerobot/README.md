# LeRobot SO-101 Dual-Arm (`so101-lerobot`)

> **Korean documentation**: [README.ko.md](README.ko.md) · **First-power checklist**: [scenarios/checklist.md](scenarios/checklist.md) ([한국어](scenarios/checklist.ko.md)) · **Third-party notices**: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)

Complete 3D-printing package, zero-base Bill of Materials, electrical safety scenarios, and interactive **Bevy 0.20.1 + `bevy_egui` 0.43.1 WASM/WebGPU** digital twin for the dual-arm **SO-101 Leader + Follower** robotics kit configured specifically for:

- **Motor Kit**: Seeed Studio **SO-ARM101 Arm Motor Kit Pro** (12 servos: 6× 12V Pro `1:345` Follower + 6× 7.4V mixed-ratio Leader, 2× Seeed Bus Servo Driver Boards)
- **3D Printer**: **Bambu Lab X2D + AMS Combo** (`256 × 256 × 260 mm` single nozzle / `235.5 × 256 × 256 mm` dual nozzle, `0.4 mm` hardened steel nozzle, Textured PEI plate)
- **Phase 1 Camera Strategy**: Pre-prints the **32×32 UVC Hex-Nut Wrist Camera Mount** (`SO-ARM101_camera_wrist_mount.stl`) and acquires its **2× M3×8 mm screws + 2× M3 hex nuts** up front so adding a 32×32 UVC camera module later requires **zero reprinting and zero Motor 6 disassembly** (the camera module itself remains `optional` / buy later).

---

## Critical 12V vs 5V Safety Warning

> **STOP BEFORE POWERING ON**: The Seeed Studio Bus Servo Driver Board connects its DC barrel input **directly to the 3-pin servo bus (`SERVO_BUS_VCC`) with no step-down regulator**.
>
> - **Follower Arm (White PLA+)**: **12 V DC** supply (`9.0–12.6 V`), 6× 12V Pro STS3215 (`F1–F6`)
> - **Leader Arm (Black/Charcoal PLA+)**: **5 V DC** supply (`4.8–8.4 V` abs max), 6× 7.4V STS3215 (`L1–L6`)
>
> Plugging the 12V Follower barrel jack into the Leader driver board exceeds `leader_servo_1..6.VDD` (`abs_max = 8.4 V`) and causes immediate over-voltage error or permanent servo damage. Color-code both supplies/boards with **RED (`12V FOLLOWER`)** and **BLUE (`5V LEADER`)** tape and follow [scenarios/checklist.md](scenarios/checklist.md).

---

## 1. Vendored Upstream STLs (20 Files, Apache-2.0)

All 20 binary STLs are vendored from [`TheRobotStudio/SO-ARM100`](https://github.com/TheRobotStudio/SO-ARM100) (`main`, commit `141aea7bcac2744d92998e30268c413202a56f96`, Apache-2.0) and SHA-256 checksummed in [`cad/upstream-manifest.json`](cad/upstream-manifest.json):

- `cad/meshes/gauges/` (4): `Gauge_0.STL`, `Gauge_tight_1.STL`, `Lego_Size_Test_02_zero.STL`, `Lego_Size_Test_02_minuspoint1.STL`
- `cad/meshes/parts/` (14): all 14 individual SO-101 parts including **`Seeedstudio_Mounting_Plate_SO101.stl`** (explicitly excluding `WaveShare_Mounting_Plate_SO101.stl` and `SO101 Assembly.stl`)
- `cad/meshes/optional/` (2): `mount_helper_v2.stl` (assembly jig) and `SO-ARM101_camera_wrist_mount.stl` (32×32 UVC hex-nut wrist camera bracket)

> **Avoid upstream pre-plated STLs**: Upstream `Prusa_*`, `Ender_*`, and `BambuLabA1mini_*` pre-plated files embed the incompatible `WaveShare_Mounting_Plate_SO101.stl`. Always plate the individual STLs in `cad/meshes/parts/` directly in Bambu Studio with `Seeedstudio_Mounting_Plate_SO101.stl` ×2.

---

## 2. Bambu Lab X2D + AMS 3D-Printing Guide

### Step A — Print Tolerance Gauges First (`cad/meshes/gauges/`)
Before slicing the full arms, print `Gauge_0.STL` and `Gauge_tight_1.STL` (~12 g, ~25 min) in your target PLA+ spool:
1. Press-fit an STS3215 servo body into `Gauge_0.STL`. It should seat snugly with zero wobble and without cracking the rim. (If waiting for servos, test `Lego_Size_Test_02_zero.STL` against a standard 4×2 brick.)
2. If too tight, raise Bambu Studio `Quality → Precision → X-Y hole compensation` by `+0.05` to `+0.10 mm` and re-test. If too loose, adjust `-0.05 mm`.

### Step B — Recommended Bambu Studio Settings (X2D + AMS)
| Setting | Recommendation | Notes |
|---|---|---|
| **Filament** | **PLA+ (2× 1 kg spools)** | AMS Slot 1: **White** (12V Follower); Slot 2: **Black/Charcoal** (7.4V Leader) for instant visual safety coding |
| **Layer Height** | **0.20 mm Standard** (0.4 mm nozzle) | Preserves M2/M3 pilot holes and servo pockets |
| **Wall Loops** | **3–4 walls** (4–5 top/bottom layers) | Handles 12V Pro (`~30 kg·cm`) follower reaction torque |
| **Infill** | **15%–20% Gyroid** (**40% per-object** on `SO-ARM101_camera_wrist_mount.stl`) | Use 20% on 12V Follower structural links and 40% override on the wrist camera bracket |
| **Supports** | **Tree (Auto), 45° threshold**, **Support Blockers inside horizontal screw holes** | On X2D dual-nozzle, optional `Support for PLA` / PETG interface on secondary nozzle gives ultra-clean joint pockets |
| **Orientation** | Use **Place on Face (`F`)** in Bambu Studio | Lay `Upper_arm_SO101` / `Under_arm_SO101` on their wide flat side; `Seeedstudio_Mounting_Plate_SO101` prints flat with 0% overhang |
| **Chamber & Bed** | Textured PEI washed with warm mild dish soap or 99% IPA; **keep chamber ventilated** for PLA+ | Prevents PLA+ heat creep and overhang curling |

### Step C — Recommended 4-Plate Layout (Fits Both `256×256×260` & Dual-Nozzle `235.5×256×256`)
- **Plate 1 — Follower Large (White PLA+)**: `Base_SO101`, `Upper_arm_SO101`, `Under_arm_SO101`, `Rotation_Pitch_SO101`
- **Plate 2 — Follower Small (White PLA+)**: `Base_motor_holder_SO101`, `Motor_holder_SO101_Base`, `Motor_holder_SO101_Wrist`, `Wrist_Roll_Pitch_SO101`, `Wrist_Roll_Follower_SO101`, `Moving_Jaw_SO101`, `Seeedstudio_Mounting_Plate_SO101`, **`SO-ARM101_camera_wrist_mount.stl`** *(per-object override: 40% infill + Tree supports)*
- **Plate 3 — Leader Large (Black/Charcoal PLA+)**: `Base_SO101`, `Upper_arm_SO101`, `Under_arm_SO101`, `Rotation_Pitch_SO101`, `Handle_SO101`
- **Plate 4 — Leader Small (Black/Charcoal PLA+)**: `Base_motor_holder_SO101`, `Motor_holder_SO101_Base`, `Motor_holder_SO101_Wrist`, `Wrist_Roll_Pitch_SO101`, `Wrist_Roll_SO101`, `Trigger_SO101`, `Seeedstudio_Mounting_Plate_SO101`, *(optional)* `mount_helper_v2.stl`

> **Pre-Assembly Tip (Wrist Camera Hex Nuts)**: Drop the **2× M3 hex nuts** into the captive hex recesses inside `Wrist_Roll_Follower_SO101.stl` **BEFORE bolting Follower Motor 6**. Once Motor 6 is seated, those recesses are trapped behind the servo housing—pre-installing the nuts now lets you bolt on `SO-ARM101_camera_wrist_mount.stl` with 2× M3×8 mm screws later with zero disassembly.

---

## 3. Zero-Base BOM Overview (`bom/so101_pro.toml`)

The full machine-readable BOM across all 8 categories (`device`, `module`, `printed`, `stock`, `cable`, `fastener`, `tool`, `consumable`) lives in [`bom/so101_pro.toml`](bom/so101_pro.toml), tagged with `acquisition` (`owned_kit` | `to_buy` | `to_print` | `optional`), `spare_count`, `unverified`, electrical `[rating]` limits, and `[uncertain]` unboxing checks:

- **Owned Kit (`owned_kit`)**: 12× STS3215 servos (6× 12V Pro + 6× 7.4V mixed ratio), 2× Seeed driver boards + mounting studs, 12V & 5V DC PSUs, 2× USB-C cables, 2× DC pigtails, 12 horn sets, 12+ 3-pin bus cables, included M3×6 & M2 screws.
- **To Print (`to_print`)**: 4 tolerance gauges + 14 SO-101 parts (23 total dual-arm prints) + **`SO-ARM101_camera_wrist_mount.stl`** (`printed_wrist_cam_mount`), plus optional `mount_helper_v2.stl`.
- **Must-Buy Tools, Fasteners & Consumables (`to_buy`)**:
  - PLA+ filament (2× 1 kg spools: white + black), 4× desk clamps (`unverified` for kit inclusion), magnetic PH #0 & PH #1 slim screwdrivers, 2–3 mm flathead driver, flush cutters, needle-nose pliers, precision tweezers, deburring tool + #220/#400 sandpaper, plastic PEI bed scraper, 99% IPA + microfiber cloth + dish soap
  - **Fasteners**: Spare M3×6 mm Phillips pan-head pack (100 pcs), spare M2×6 self-tapping + machine assortment, **`2× M3×8 mm machine screws` (+4 spare)** and **`2× M3 hex nuts` (+4 spare)** for the wrist camera mount
  - **Electrical & Bench Safety**: Red + Blue color tape & permanent marker, digital multimeter, individually switched surge power strip, regional AC plug adapters (verify kit PSU rating on arrival), cable ties, filament zip bags + silica gel
- **Optional / Buy Later (`optional`)**: `32×32 mm UVC USB camera module` (`wrist_cam_uvc_32x32`), Bambu Support for PLA / PETG interface spool, plastic-safe Vibra-Tite VC-3 threadlocker (never use anaerobic Loctite 242/243 on PLA), anti-slip clamp pad strip.

---

## 4. CAD DFM Verification & Slicer Bundle (`mmcad` + `mmgadget`)

```bash
# 1. Batch-inspect all 20 vendored STLs across both X2D single-nozzle & dual-nozzle beds
MMCAD_BIN=/path/to/mmcad ./gadgets/so101-lerobot/scripts/verify_stl_dfm.sh

# 2. Verify gadget manifest & Seeed mounting plate CAD/DFM gate
MMCAD_BIN=/path/to/mmcad cargo run --release -- verify so101-lerobot --json

# 3. Assemble checksummed slicer & documentation bundle for Bambu Studio
MMCAD_BIN=/path/to/mmcad cargo run --release -- pack so101-lerobot --out /tmp/so101-bambu-bundle --json
```

---

## 5. Interactive Bevy 0.20.1 WASM/WebGPU Web App (`web-app/`)

`gadgets/so101-lerobot/web-app/` is an isolated Rust 2024 workspace (kept separate from the zero-dependency `mmgadget-cli`) featuring:

1. **Assembly & 6-DOF FK**: Side-by-side 3D Follower (white, 12V) and Leader (charcoal, 7.4V) arms using exact URDF kinematics (`so101_new_calib.urdf` / `so101_leader_new_calib.urdf`) and `.glb` meshes converted from the vendored STLs, 6 joint sliders, Teleop Sync toggle, pose presets (`Home`, `Calibrate Mid`, `Pick`), smooth orbit/pan/zoom camera, and live 12V/5V bus hazard highlighting.
2. **3D Kit & Zero-Base BOM**: Workbench 3D kit layout + interactive BOM table filterable by all 8 categories and acquisition status, `unverified` badges, click-to-highlight part inspection.
3. **Safety Scenarios & First-Power Checklist**: Live deterministic `PinRating` verdicts (`PASS` / `FAIL`) for `power_mismatch`, `brownout`, and `servo5_bus`, plus an interactive pre-power checklist.

### Build & Run Locally

```bash
# Run pure-Rust core unit tests (BOM, power simulator, 6-DOF FK)
cargo test --manifest-path gadgets/so101-lerobot/web-app/Cargo.toml -p so101-core

# Build host-neutral static WebGPU/WebGL2 bundle -> gadgets/so101-lerobot/web-app/dist/web/
./gadgets/so101-lerobot/web-app/scripts/build_web.sh

# Serve locally on any static HTTP server
python3 -m http.server 8088 --bind 127.0.0.1 --directory gadgets/so101-lerobot/web-app/dist/web
```

URL query parameters are supported for direct deep links, e.g. `?tab=safety&variant=swapped_12v_to_leader` or `?tab=bom`.
