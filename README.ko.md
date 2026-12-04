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

## 3D 프린팅 워크플로

- **CAD·검증·산출물 생성**: 파라메트릭 CAD 설계, 공차·조립·DFM 자동 검증([`mmcad`](https://github.com/Mediocre-Maker/mmcad)), `.3mf`/`.step`/`.stl` 파일 생성까지 코드 기반으로 재현 가능하게 수행합니다.
- **슬라이싱·실물 출력**: 생성한 `.3mf`/`.stl` 결과 파일은 슬라이서(예: Bambu Studio)에서 배향·서포트·필라멘트(AMS 등) 설정을 확인한 뒤 출력합니다.
- **공개 배포 (선택)**: 완성된 3D 프린팅 모델은 MakerWorld 등을 통해 함께 배포할 수 있습니다.

## 저장소 구조

```text
mmgadget/
├── LICENSE
├── CONTRIBUTING.md
├── README.md
├── README.ko.md
└── gadgets/
    └── voice-clone/   # 1차 가젯: 예문 낭독·녹음 기반 Zero-shot TTS 보이스 클로닝 (Rust/Burn + WebGPU/CPU)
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
