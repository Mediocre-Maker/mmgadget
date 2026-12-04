# mmgadget

[English](README.md)

Mediocre Maker의 실제 기구·장치(파라메트릭 CAD, 공차·조립 검증, 3D 프린팅 산출물)와 인터랙티브 웹 가젯·실험 도구를 모아 두는 멀티 가젯 모노레포입니다.
브라우저에서 바로 실행되는 데모는 [mediocremaker.org](https://mediocremaker.org)에 게시하고, 제작·시뮬레이션·최적화·실물 출력 과정과 결과물은 Mediocre Maker YouTube 콘텐츠로 공유합니다.

## 공개 생태계 및 디지털 트윈 연동

- **[`Mediocre-Maker/mmcad`](https://github.com/Mediocre-Maker/mmcad)**: 헤드리스 파라메트릭 CAD, `.3mf`·`.step` 산출물 생성, 공차·조립·DFM 자동 검증 게이트를 담당합니다.
- **`Mediocre-Maker/mmgadget`** (이 저장소): 실제 기구·장치(파라메트릭 CAD 어셈블리, 부품 매니페스트, 3D 프린팅 산출물)와 `gadgets/` 아래 인터랙티브 웹 가젯 제작을 담당합니다.
- **[`Mediocre-Maker/mmsim`](https://github.com/Mediocre-Maker/mmsim)**: 기구가 실제로 구동되는 물리·시스템 환경을 구현하는 **물리 시뮬레이션 및 디지털 트윈(Digital Twin)** 을 담당합니다.
- **연동 구조**: `mmgadget`의 부품 치수·파라미터·매니페스트·CAD 메시 산출물을 [`mmsim`](https://github.com/Mediocre-Maker/mmsim)에서 그대로 불러와 구동 환경과 물리 검증을 수행한 뒤 실물 출력으로 이어지도록 구성합니다.
  ```text
  파라메트릭 CAD·DFM 게이트(mmcad) → 기구 어셈블리·매니페스트·메시(mmgadget) → 3D/물리 디지털 트윈 검증(mmsim) → 실물 3D 프린팅 출력
  ```
- **결과물 연계**: 인터랙티브 웹 데모는 [mediocremaker.org](https://mediocremaker.org)에 게시하고, 제작·시뮬레이션·실물 출력 과정은 Mediocre Maker YouTube 콘텐츠로 연결합니다.

## `mmgadget` Agent-First CLI 및 `gadget.toml` 매니페스트

`mmgadget`은 외부 크레이트 의존성이 전혀 없는 순수 Rust 경량 CLI(`crates/mmgadget-cli`)로, Mediocre Maker 공통 Agent-First CLI 규약(`mmcad` ↔ `mmgadget` ↔ `mmsim`)에 맞춰 설계되었습니다.

### 빌드 및 빠른 실행

```bash
cargo build --release
./target/release/mmgadget schema --json
./target/release/mmgadget list --json
./target/release/mmgadget info voice-clone --json
./target/release/mmgadget verify voice-clone --json
```

### 주요 하위 명령 및 종료 코드

- **`mmgadget list [--json]`**: `gadgets/` 하위 가젯 목록과 매니페스트·CAD·시뮬레이션 대상을 요약합니다.
- **`mmgadget info <name> [--json]`**: `gadgets/<name>/gadget.toml`을 검증하고 문서·CAD/DFM·시뮬레이션·번들 설정을 확인합니다.
- **`mmgadget new <name> [--summary "..."] [--cad|--no-cad] [--sim <target>] [--force] [--json]`**: 새 가젯 디렉터리(`gadget.toml`, `README.md`, 기본 `cad/part.forma` 템플릿)를 생성합니다.
- **`mmgadget schema [--json]`**: AI 에이전트용 CLI 및 `gadget.toml` JSON 스키마를 출력합니다.
- **`mmgadget verify <name> [--skip-cad] [--skip-sim] [--mmcad-bin PATH] [--mmsim-bin PATH] [--json]`**:
  1. `manifest`: 스키마, 디렉터리 ID 일치, 안전 상대 경로, 선언 파일 존재 여부 검증
  2. `cad`: `[cad]` 설정 시 `mmcad check --json`(스크립트) 또는 `mmcad inspect --print-check --strict --json`(메시) 실행
  3. `sim`: `[sim]` 설정 시 `mmsim verify <target> --json` 실행(`pipe_cad_geometry = true`일 때 `--params-json -`로 CAD JSON 전달)
- **`mmgadget pack <name> --out <dir> [--skip-verify] [--skip-cad] [--skip-sim] [--json]`**: 검증 통과 후 문서·CAD 산출물(`.3mf`/`.stl`/`.step`/`.glb`/PNG/SVG)·`mmsim` 텔레메트리를 모으고 순수 Rust SHA-256으로 `bundle-manifest.json` 및 `SHA256SUMS.txt`를 생성합니다.
- **`mmgadget version [--json]`**: CLI 버전 및 MIT 라이선스 정보를 출력합니다.

**공통 규약**:
- `--json` 지정 시 `stdout`에는 정확히 하나의 유효한 compact JSON 객체만 출력하고 로그는 `stderr`로 분리합니다.
- 종료 코드: `0`(통과), `1`(인자/매니페스트/도구 누락/런타임 오류), `2`(매니페스트 무결성·CAD/DFM 게이트·`mmsim` 물리 검증 실패).

## 3D 프린팅 워크플로

- **CAD·검증·산출물 생성**: 파라메트릭 CAD 설계, 공차·조립·DFM 자동 검증([`mmcad`](https://github.com/Mediocre-Maker/mmcad)), `.3mf`/`.step`/`.stl` 파일 생성까지 코드 기반으로 재현 가능하게 수행하고 `mmgadget verify` / `mmgadget pack`으로 검증·번들링합니다.
- **슬라이싱·실물 출력**: 생성한 `.3mf`/`.stl` 결과 파일은 슬라이서(예: Bambu Studio)에서 배향·서포트·필라멘트(AMS 등) 설정을 확인한 뒤 출력합니다.
- **공개 배포 (선택)**: 완성된 3D 프린팅 모델은 MakerWorld 등을 통해 함께 배포할 수 있습니다.

## 저장소 구조

```text
mmgadget/
├── Cargo.toml
├── Cargo.lock
├── LICENSE
├── CONTRIBUTING.md
├── CLAUDE.md
├── README.md
├── README.ko.md
├── crates/
│   └── mmgadget-cli/  # 순수 Rust(외부 크레이트 0개) Agent-First CLI (`mmgadget`)
└── gadgets/
    └── voice-clone/   # 1차 가젯: 예문 낭독·녹음 기반 Zero-shot TTS 보이스 클로닝 (concept)
        ├── gadget.toml
        ├── DESIGN.md
        └── ROADMAP.md
```

## 원칙

- **웹 우선(로컬 실행)**: 웹 가젯은 다소 느리더라도 브라우저 WebGPU(및 CPU fallback)에서 직접 동작하는 데모를 우선 목표로 합니다.
- **라이선스 2단 정책**: 웹 배포([mediocremaker.org](https://mediocremaker.org))에는 상업·재배포 이슈가 없는 오픈 라이선스 모델(Apache 2.0 / MIT 등)만 포함하고, 라이선스 제약이 있는 모델은 로컬 실험 및 영상 비교 데모 용도로만 다룹니다.
- **파라메트릭·DFM·디지털 트윈 연계**: 실물 기구 가젯은 파라메트릭 CAD와 공차·조립·DFM 자동 검증(`mmcad`)을 기준으로 삼아, 치수·파라미터·매니페스트·메시 산출물을 [`mmsim`](https://github.com/Mediocre-Maker/mmsim) 시뮬레이션과 실물 3D 프린팅 양쪽에서 그대로 재사용할 수 있게 유지합니다.

## 기여 정책 (Contributing)

버그 제보, 아이디어 제안, 피드백은 **GitHub Issues**로 환영합니다.
저장소 유지보수 정책상 **외부 Pull Request는 받지 않습니다**. 자세한 내용은 [CONTRIBUTING.md](./CONTRIBUTING.md)를 참고해 주세요.

## 라이선스 (License)

이 저장소의 소스 코드와 문서는 [MIT License](./LICENSE)를 따릅니다.
(웹 가젯 등에서 참조하는 외부 AI/TTS 모델 가중치와 서드파티 에셋은 각 원저작자의 라이선스를 따릅니다.)
