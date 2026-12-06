# SO-101 First-Power-On & Mechanical Pre-Assembly Safety Checklist

> **CRITICAL HAZARD**: The Seeed Studio Bus Servo Driver Board passes DC barrel input voltage **directly to the 3-pin servo bus (`SERVO_BUS_VCC`) with zero voltage regulation**. Plugging the **12V Follower PSU** into the **7.4V Leader arm** exceeds `leader_servo_1..6.VDD` (`abs_max = 8.4 V`) and causes immediate over-voltage error or permanent servo damage.

## 1. Tolerance & Pre-Assembly Mechanical Checks
- [ ] **Tolerance Gauge Verified First**: Printed `Gauge_0.STL` (and `Gauge_tight_1.STL`) in the target PLA+ spool. An STS3215 servo press-fits snugly into `Gauge_0.STL` without cracking or wobble.
- [ ] **Correct Mounting Plate Printed**: Confirmed `Seeedstudio_Mounting_Plate_SO101.stl` ×2 (NOT `WaveShare_Mounting_Plate_SO101.stl`).
- [ ] **Pre-Install Wrist Camera M3 Hex Nuts (Before Motor 6!)**: Dropped **2× M3 hex nuts** into the captive hex recesses inside `Wrist_Roll_Follower_SO101.stl` **before bolting Follower Motor 6**, so mounting `SO-ARM101_camera_wrist_mount.stl` (with 2× M3×8 mm screws) later requires zero Motor 6 disassembly.
- [ ] **Support Cleanup Complete**: Removed all tree supports inside motor pockets, joint hinges, and `Wrist_Roll_Pitch_SO101.stl` cable channels; verified zero support remnants inside horizontal M2/M3 holes.
- [ ] **Leader Gear-Ratio Placement Verified**:
  - Leader J2 (Shoulder Lift) = `1:345` (C001, 7.4V)
  - Leader J1 (Shoulder Pan) & J3 (Elbow Flex) = `1:191` (C044, 7.4V)
  - Leader J4, J5, J6 = `1:147/145` (C046, 7.4V)
  - Follower F1–F6 = all `1:345` **12V Pro** (C018/C047)
- [ ] **J5 Wrist Roll Cable Routed Before Tightening**: Routed the 3-pin JST-5264-3P cable through `Wrist_Roll_Pitch_SO101.stl` before fastening J5 so the harness cannot be pinched or severed.
- [ ] **Desk Clamps Installed**: Both `Base_SO101` bases are firmly clamped (2 clamps per base, 4 total) before enabling follower torque.

## 2. Unboxing & Multimeter Electrical Verification (Before Plugging Into Any Board!)
- [ ] **AC Input & Plug Checked**: Confirmed both kit PSUs are labeled `100–240 V AC 50/60 Hz` and fitted with safe regional wall plug adapters (or replaced with certified 5V ≥4A and 12V ≥5A supplies).
- [ ] **Multimeter Unloaded Voltage & Polarity Check**:
  - [ ] **Leader PSU** measures **4.80 V – 5.30 V DC**, center pin **positive (+)**, rated **≥ 4 A**.
  - [ ] **Follower PSU** measures **11.50 V – 12.50 V DC**, center pin **positive (+)**, rated **≥ 5 A**.
- [ ] **Physical Color Coding Applied**:
  - [ ] **RED tape + `12V FOLLOWER`** on the 12V PSU brick, barrel plug, Seeed Follower board, and white Follower arm base.
  - [ ] **BLUE tape + `5V LEADER`** on the 5V PSU brick, barrel plug, Seeed Leader board, and black/charcoal Leader arm base.
  - [ ] Marked every servo housing with permanent marker: `F1`–`F6` (Follower) and `L1`–`L6` (Leader).
- [ ] **Emergency Cut-Off Ready**: Both PSUs are plugged into an individually switched surge power strip within immediate reach.

## 3. One-by-One Motor ID Assignment & First Power-On
- [ ] **Power OFF During Wiring**: Never hot-plug 3-pin JST bus cables while DC power is energized.
- [ ] **Assign IDs Individually (`lerobot-setup-motors`)**: Connect **only one servo at a time** to its matching voltage board (5V for Leader, 12V for Follower) to assign IDs 1–6 and zero-center each horn before linking joints.
- [ ] **Verify Full Daisy-Chain Ping**: After assembling each 6-servo chain, power ON that arm alone and confirm IDs `1..6` all reply over USB-C UART. If IDs `5` and `6` fail to respond, immediately power OFF and inspect the J5 3-pin bus connector for pinch/unseating (`so101.servo5_bus`).
- [ ] **Calibration Check (`lerobot-calibrate`)**: Confirm J5 (`wrist_roll`) uses the fixed `0..4095` full-turn range (this is normal behavior, not a missing encoder reading) and all other 5 joints sweep smoothly without mechanical binding or 5V brownout resets (`so101.brownout`).
