# LeRobot SO-101 듀얼암 (`so101-lerobot`)

> **영문 주 문서**: [README.md](README.md) · **첫 전원 안전 점검표**: [scenarios/checklist.ko.md](scenarios/checklist.ko.md) ([English](scenarios/checklist.md)) · **오픈소스 고지**: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)

**Seeed Studio `SO-ARM101 Arm Motor Kit Pro`**(12모터: 12V 팔로워 + 7.4V/5V 리더)와 **Bambu Lab X2D + AMS Combo** 기준의 3D 프린팅 패키지, 제로베이스 전체 BOM, 12V/5V 전원 안전 시나리오, 그리고 **Bevy 0.20.1 + `bevy_egui` 0.43.1 WASM/WebGPU** 인터랙티브 디지털 트윈입니다.

- **1차 제작 손목 카메라 대응**: 1차 단계에서 **32×32 UVC 육각너트 손목 카메라 마운트**(`SO-ARM101_camera_wrist_mount.stl`)를 미리 출력하고 **M3×8 mm 나사 2개 + M3 육각너트 2개**를 함께 준비해 두어, 추후 카메라를 장착할 때 재출력이나 모터 6 재분해가 필요 없도록 구성했습니다. (32×32 UVC 카메라 모듈 자체는 `optional` / 추후 구매)

---

## 치명적 12V / 5V 전원 안전 경고

> **전원 투입 전 반드시 확인**: Seeed Studio Bus Servo Driver Board는 DC 배럴 잭 입력을 **내부 강압 없이 3핀 서보 버스(`SERVO_BUS_VCC`)로 직결(패스스루)**합니다.
>
> - **팔로워 암 (화이트 PLA+)**: **12 V DC** 전원 (`9.0–12.6 V`), 12V Pro STS3215 6개 (`F1–F6`)
> - **리더 암 (블랙/차콜 PLA+)**: **5 V DC** 전원 (`4.8–8.4 V` 절대 최대), 7.4V STS3215 6개 (`L1–L6`)
>
> 12V 팔로워 어댑터를 리더 보드에 꽂으면 `leader_servo_1..6.VDD` 절대 최대 정격(`8.4 V`)을 즉시 초과해 서보가 손상됩니다. **빨강(`12V FOLLOWER`) / 파랑(`5V LEADER`)** 색상 테이프로 물리 라벨링 후 [scenarios/checklist.ko.md](scenarios/checklist.ko.md)를 반드시 점검하세요.

---

## 1. 상류 벤더링 STL (총 20종, Apache-2.0)

[`TheRobotStudio/SO-ARM100`](https://github.com/TheRobotStudio/SO-ARM100) (`main`, 커밋 `141aea7bcac2744d92998e30268c413202a56f96`, Apache-2.0)의 바이너리 STL 20종을 벤더링하고 [`cad/upstream-manifest.json`](cad/upstream-manifest.json)에 SHA-256 해시를 기록했습니다.

- `cad/meshes/gauges/` (4종): `Gauge_0.STL`, `Gauge_tight_1.STL`, `Lego_Size_Test_02_zero.STL`, `Lego_Size_Test_02_minuspoint1.STL`
- `cad/meshes/parts/` (14종): **`Seeedstudio_Mounting_Plate_SO101.stl`** 포함 개별 파트 14종 (`WaveShare_Mounting_Plate_SO101.stl` 및 `SO101 Assembly.stl` 제외)
- `cad/meshes/optional/` (2종): `mount_helper_v2.stl` (조립 보조 지그), **`SO-ARM101_camera_wrist_mount.stl`** (32×32 UVC 손목 카메라 브래킷)

> **주의**: 상류 사전 플레이팅 STL(`Prusa_*`, `Ender_*`, `BambuLabA1mini_*`)은 비호환 `WaveShare` 플레이트를 내장합니다. 반드시 `cad/meshes/parts/`의 개별 STL을 Bambu Studio에 직접 불러와 `Seeedstudio_Mounting_Plate_SO101.stl` ×2로 플레이팅하세요.

---

## 2. Bambu Lab X2D + AMS 출력 가이드

1. **공차 게이지 선출력 (`cad/meshes/gauges/`)**: `Gauge_0.STL`, `Gauge_tight_1.STL`을 먼저 출력해 STS3215 서보가 유격 없이 단단히 맞는지 확인합니다. 빡빡하면 Bambu Studio `X-Y hole compensation`을 `+0.05 ~ +0.10 mm` 조정하세요.
2. **권장 슬라이서 설정**:
   - **소재**: PLA+ 2롤 (AMS Slot 1 **화이트=12V 팔로워**, Slot 2 **블랙/차콜=7.4V 리더**)
   - **레이어 / 벽 / 인필**: `0.20 mm Standard`, `3~4 walls`, `15~20% Gyroid` (단, `SO-ARM101_camera_wrist_mount.stl`은 강성을 위해 **개별 오브젝트 40% 인필 + Tree 서포트** 설정)
   - **배향 / 서포트**: `Place on Face (F)` 적용, Tree (Auto) 45°, 수평 나사 홀 내부 Support Blocker 설정. X2D 듀얼 노즐에 `Support for PLA` 또는 PETG 인터페이스를 지정하면 후가공 품질이 크게 향상됩니다.
   - **챔버 관리**: Textured PEI 세척/탈지(주방세제 또는 99% IPA) 및 PLA+ 출력 중 챔버 환기 유지.
3. **4판 권장 배치** (단일 노즐 `256×256×260` 및 듀얼 노즐 `235.5×256×256` 모두 여유 수용):
   - **Plate 1 (팔로워 대형, 화이트)**: `Base_SO101`, `Upper_arm_SO101`, `Under_arm_SO101`, `Rotation_Pitch_SO101`
   - **Plate 2 (팔로워 소형, 화이트)**: `Base_motor_holder_SO101`, `Motor_holder_SO101_Base`, `Motor_holder_SO101_Wrist`, `Wrist_Roll_Pitch_SO101`, `Wrist_Roll_Follower_SO101`, `Moving_Jaw_SO101`, `Seeedstudio_Mounting_Plate_SO101`, **`SO-ARM101_camera_wrist_mount.stl`** *(개별 설정: 40% 인필 + Tree 서포트)*
   - **Plate 3 (리더 대형, 블랙)**: `Base_SO101`, `Upper_arm_SO101`, `Under_arm_SO101`, `Rotation_Pitch_SO101`, `Handle_SO101`
   - **Plate 4 (리더 소형, 블랙)**: `Base_motor_holder_SO101`, `Motor_holder_SO101_Base`, `Motor_holder_SO101_Wrist`, `Wrist_Roll_Pitch_SO101`, `Wrist_Roll_SO101`, `Trigger_SO101`, `Seeedstudio_Mounting_Plate_SO101`, *(선택)* `mount_helper_v2.stl`

> **핵심 사전 조립 팁 (손목 카메라 M3 육각너트)**: **팔로워 모터 6(그리퍼)을 볼트 체결하기 전**에 `Wrist_Roll_Follower_SO101.stl` 내부 육각 리세스에 **M3 육각너트 2개**를 미리 넣어 두세요. 그래야 추후 카메라 장착 시 모터 6을 분해하지 않고 `M3×8 mm` 나사 2개로 바로 체결할 수 있습니다.

---

## 3. 제로베이스 BOM (`bom/so101_pro.toml`) 및 검증 명령

전체 8개 카테고리(`device`, `module`, `printed`, `stock`, `cable`, `fastener`, `tool`, `consumable`), 구매 상태(`owned_kit`, `to_buy`, `to_print`, `optional`), 예비 수량, 핀 정격(`[rating]`), 개봉 확인 항목(`[uncertain]`)은 [`bom/so101_pro.toml`](bom/so101_pro.toml)에 정의되어 있습니다.

```bash
# 20종 STL 전체 DFM 검사 (X2D 단일/듀얼 노즐 베드 기준)
MMCAD_BIN=/path/to/mmcad ./gadgets/so101-lerobot/scripts/verify_stl_dfm.sh

# 매니페스트 및 대표 파트 DFM 검증 + Bambu Studio용 체크섬 번들 패키징
MMCAD_BIN=/path/to/mmcad cargo run --release -- verify so101-lerobot --json
MMCAD_BIN=/path/to/mmcad cargo run --release -- pack so101-lerobot --out /tmp/so101-bambu-bundle --json
```

---

## 4. 인터랙티브 WASM/WebGPU 웹 앱 (`web-app/`)

독립 Rust 2024 워크스페이스(`bevy 0.20.1` + `bevy_egui 0.43.1`)로 **6축 URDF 기구학(Assembly & 6-DOF FK)**, **3D 키트 & 제로베이스 BOM**, **12V/5V 안전 시나리오 및 첫 전원 체크리스트** 3개 탭을 제공합니다.

```bash
cargo test --manifest-path gadgets/so101-lerobot/web-app/Cargo.toml -p so101-core
./gadgets/so101-lerobot/web-app/scripts/build_web.sh
python3 -m http.server 8088 --bind 127.0.0.1 --directory gadgets/so101-lerobot/web-app/dist/web
```
