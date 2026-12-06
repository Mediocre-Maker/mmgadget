# mmgadget

[English](README.md)

Mediocre Maker의 **물리 하드웨어 프로토타입, 기계 CAD 어셈블리, 3D 프린팅 가젯**을 모아 두는 모노레포입니다.
파라메트릭 CAD·DFM 검증(`mmcad`), 물리 시뮬레이션·디지털 트윈(`mmsim`), 슬라이서 번들 패키징(`mmgadget pack`)과 실물 3D 프린팅 과정·결과물은 Mediocre Maker YouTube 콘텐츠로 공유합니다.

> **소프트웨어·AI·웹 전용 도구(`voice-clone` 포함)를 찾고 계신가요?** 해당 프로젝트들은 [`Mediocre-Maker/mmtools`](https://github.com/Mediocre-Maker/mmtools)로 이전되었습니다.

## 공개 생태계 및 디지털 트윈 연동

- **[`Mediocre-Maker/mmcad`](https://github.com/Mediocre-Maker/mmcad)**: 헤드리스 파라메트릭 CAD, `.3mf`·`.step`·`.stl`·`.glb` 산출물 생성, 공차·조립·DFM 자동 검증 게이트를 담당합니다.
- **`Mediocre-Maker/mmgadget`** (이 저장소): 물리 하드웨어 프로토타입, 기계 CAD 어셈블리, 선언형 `gadget.toml` 매니페스트, 3D 프린팅용 슬라이서 번들을 `gadgets/` 아래에서 관리합니다.
- **[`Mediocre-Maker/mmsim`](https://github.com/Mediocre-Maker/mmsim)**: 기구가 실제로 구동되는 물리·시스템 환경을 구현하는 **물리 시뮬레이션 및 디지털 트윈(Digital Twin)** 을 담당합니다.
- **[`Mediocre-Maker/mmtools`](https://github.com/Mediocre-Maker/mmtools)**: 소프트웨어·AI·웹 전용 도구(`voice-clone` 포함)를 관리합니다.
- **연동 구조**: `mmgadget`의 부품 치수·파라미터·매니페스트·CAD 메시 산출물을 [`mmsim`](https://github.com/Mediocre-Maker/mmsim)에서 그대로 불러와 구동 환경과 물리 검증을 수행한 뒤 실물 출력으로 이어지도록 구성합니다.
  ```text
  파라메트릭 CAD·DFM 게이트(mmcad) → 기구 어셈블리·매니페스트·메시(mmgadget) → 3D/물리 디지털 트윈 검증(mmsim) → 슬라이서 번들 및 실물 3D 프린팅 출력
  ```

## `mmgadget` Agent-First CLI 및 `gadget.toml` 매니페스트

`mmgadget`은 외부 크레이트 의존성이 전혀 없는 순수 Rust 경량 CLI(`crates/mmgadget-cli`)로, Mediocre Maker 공통 Agent-First CLI 규약(`mmcad` ↔ `mmgadget` ↔ `mmsim`)에 맞춰 설계되었습니다.

### 빌드 및 빠른 실행

```bash
cargo build --release
./target/release/mmgadget schema --json
./target/release/mmgadget list --json
./target/release/mmgadget new demo-bracket --sim rubber-band --json
./target/release/mmgadget info demo-bracket --json
./target/release/mmgadget verify demo-bracket --json
```

### 주요 하위 명령 및 종료 코드

- **`mmgadget list [--json]`**: `gadgets/` 하위 물리 가젯 목록과 매니페스트·CAD·시뮬레이션 대상을 요약합니다.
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

## 하드웨어·CAD 및 3D 프린팅 워크플로

- **CAD·검증·산출물 생성**: 파라메트릭 CAD 설계, 공차·조립·DFM 자동 검증([`mmcad`](https://github.com/Mediocre-Maker/mmcad)), `.3mf`/`.step`/`.stl`/`.glb` 파일 생성까지 코드 기반으로 재현 가능하게 수행하고 `mmgadget verify`로 검증합니다.
- **물리 시뮬레이션·디지털 트윈 검증**: `[sim]` 구성을 통해 [`mmsim`](https://github.com/Mediocre-Maker/mmsim)으로 물리·음향 동작을 사전 검증하며, 필요 시 `pipe_cad_geometry = true`로 CAD 형상 JSON을 전달합니다.
- **슬라이서 번들 및 Windows Bambu Studio 출력**: `mmgadget pack <name> --out <dir>`로 검증된 CAD 산출물, 프리뷰 렌더, 도면, 시뮬레이션 텔레메트리, `bundle-manifest.json`, `SHA256SUMS.txt`를 묶은 뒤, 생성한 `.3mf`/`.stl` 파일을 **Windows용 Bambu Studio**에서 열어 배향·서포트·필라멘트(AMS 등) 설정을 확인하고 출력합니다.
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
    └── README.md      # 물리 하드웨어·3D 프린팅 가젯 디렉터리 (`gadgets/<name>/gadget.toml`)
```

## 원칙

- **물리 하드웨어 집중**: `mmgadget`은 물리 하드웨어 프로토타입, 기계 CAD 어셈블리, 3D 프린팅 가젯에 전념하며, 소프트웨어·AI·웹 전용 도구(`voice-clone` 포함)는 [`Mediocre-Maker/mmtools`](https://github.com/Mediocre-Maker/mmtools)에서 관리합니다.
- **파라메트릭·DFM·디지털 트윈 연계**: 모든 기구 가젯은 파라메트릭 CAD와 공차·조립·DFM 자동 검증(`mmcad`)을 기준으로 삼아, 치수·파라미터·매니페스트·메시 산출물을 [`mmsim`](https://github.com/Mediocre-Maker/mmsim) 시뮬레이션과 실물 3D 프린팅 양쪽에서 그대로 재사용할 수 있게 유지합니다.
- **에이전트 친화적 재현성**: 선언형 `gadget.toml` 매니페스트, 결정적 종료 코드(`0`/`1`/`2`), 단일 `--json` 출력, 순수 Rust SHA-256 번들 무결성 검증을 통해 모든 하드웨어 빌드를 투명하게 재현합니다.

## 기여 정책 (Contributing)

버그 제보, 아이디어 제안, 피드백은 **GitHub Issues**로 환영합니다.
저장소 유지보수 정책상 **외부 Pull Request는 받지 않습니다**. 자세한 내용은 [CONTRIBUTING.md](./CONTRIBUTING.md)를 참고해 주세요.

## 라이선스 (License)

이 저장소의 소스 코드와 문서는 [MIT License](./LICENSE)를 따릅니다.
