# voice-clone 설계 초안

예문을 읽고 목소리를 녹음하면 Zero-shot TTS 모델로 내 목소리를 복제해 원하는 문장을 합성하는 도구이자, 브라우저(WebGPU / CPU fallback)에서 직접 동작하는 웹 데모입니다.

## 1. 목표 및 연계 흐름

1. **녹음 → 클로닝 → 합성**: 사용자가 브라우저에서 짧은 한국어/영어 예문을 읽고 녹음하면, 그 음성을 레퍼런스로 Zero-shot TTS를 실행해 임의의 텍스트를 합성합니다.
2. **Rust + Burn (`burn.dev`) 기반 최대 최적화**: 단일 Rust/Burn 코어로 네이티브(개발·검증·벤치마크)와 브라우저 WASM(WebGPU + CPU fallback)을 동시에 지원합니다.
3. **콘텐츠 및 배포 연계**:
   - **웹 배포 (`mediocremaker.org`)**: 정적 번들(Vite + TS + WASM)로 임베드/연동하고, 모델 가중치는 외부 스토리지(HF Hub / R2 등)로 분리해 사이트를 가볍게 유지합니다.
   - **영상 콘텐츠 (Mediocre Maker YouTube)**: 모델 비교, Rust/Burn 포팅, Q4/Q8 양자화·WebGPU 최적화 과정과 데모 결과물을 콘텐츠로 제작합니다.

## 2. 모델 후보 및 라이선스 원칙

모델은 하나로 고정하지 않고 여러 Zero-shot TTS 모델을 비교·실험하되, 라이선스에 따라 활용 범위를 나눕니다.

- **웹 배포 대상 (라이선스 이슈 없는 오픈 모델 — Apache 2.0 / MIT)**
  - **`Qwen3-TTS-12Hz-0.6B-Base`** (Apache 2.0, 0.6B, 한국어 포함 10개 언어): 3초 Zero-shot(x-vector + ICL), 비-DiT 경량 12.5 Hz ConvNet 디코더, Q4 브라우저 WebGPU 실행 사례 존재. **1차 메인 후보.**
  - **`M5-TTS` (`M5-TTS-50M-VoiceClone`)** (Apache 2.0, ~50M, 한국어 지원): 초경량 실시간 CPU 스트리밍 지향. **브라우저 CPU/저사양 환경 핵심 후보.**
  - **`Fun-CosyVoice3-0.5B`** (Apache 2.0, 0.5B, 한국어 포함 9개 언어): 저지연 양방향 스트리밍 및 스타일/발음 제어.
  - **`Chatterbox Multilingual V3`** (MIT, 0.5B, 한국어 지원): 높은 화자 유사도 및 감정 강도 제어.
  - **`VoxCPM2`** (Apache 2.0, 2B, 한국어 포함 30개 언어): 48 kHz 고품질 tokenizer-free. 브라우저에는 무거우나 로컬 고품질 기준선·영상 비교 데모용으로 활용.
  - **`VoxMel` (`0.3B`/`0.6B`)** (Apache 2.0, 영어·중국어 전용): 한국어 미지원으로 한국어 메인에서는 제외하되, 아키텍처(Haar wavelet Mel) 참고·영어 비교용으로 유지.
- **로컬 비교 / 영상 데모 전용 (라이선스 제약 또는 추가 약관 검토 필요)**
  - **`Supertonic 3`** (~66–99M, 한국어 지원, 가중치 Open RAIL-M): 초고속 온디바이스 성능 참고선. 재배포·사용 제한 조항 확인 전까지 웹 배포에서 제외하고, 이슈가 있으면 로컬 결과물만 영상 데모로 활용.
  - 그 외 비상업(NC) 또는 재배포 제한 모델도 동일 원칙 적용.

## 3. 아키텍처 (Model-Pluggable Rust + Burn 워크스페이스)

향후 구현 단계에서 `gadgets/voice-clone/` 아래에 다음 워크스페이스를 구성합니다.

```text
gadgets/voice-clone/
├── crates/
│   ├── voice-core/   # 공통 Trait(VoiceCloner/TtsEngine), 오디오 DSP/Mel, Burn(0.22) 모델 구현체
│   ├── voice-cli/    # 네이티브 실행, 가중치 변환·양자화, Python 기준 출력(Golden test) 대조
│   └── voice-wasm/   # wasm-bindgen + Web Worker용 Burn WebGPU/CPU 추론 브리지
├── scripts/          # Python 기준선 벤치마크, 가중치 변환/검증 스크립트 (uv)
└── web/              # 정적 웹 데모 (Vite + TypeScript: 예문 녹음, 합성, WebGPU/CPU 상태·RTF 표시)
```

- **듀얼 백엔드**: `burn 0.22` 기준 `burn-wgpu`(네이티브 GPU 및 브라우저 WebGPU)를 기본으로 두고, WebGPU 미지원 환경을 위해 Burn CPU 백엔드(`burn-ndarray` 등) fallback을 제공합니다.
- **모델 추상화**: `SpeakerPrompt` 추출(녹음 오디오 + 선택적 예문 텍스트)과 `synthesize(text, prompt)` 인터페이스를 모델 독립적으로 두어, 1차 모델 구현 후 다른 모델을 갈아끼우거나 비교하기 쉽게 설계합니다.

## 4. 웹 최적화 핵심 전략

1. **양자화 (Q4 / Q8) 및 메모리 예산 관리**: WASM32 선형 메모리 한계와 브라우저 WebGPU 버퍼 제한을 넘지 않도록 가중치를 양자화하고, 추론 시 KV-cache·중간 텐서 메모리를 최소화합니다.
2. **청크 스트리밍 로딩 + 브라우저 캐싱**: 가중치를 분할 다운로드하고 Cache API / IndexedDB에 캐시해 재방문 시 즉시 로드합니다.
3. **Web Worker 격리 실행**: 모델 로딩과 추론을 전부 Web Worker에서 돌려 메인 UI 스레드 프리징을 방지하고, 진행률·RTF(실시간 배속)·메모리 수치를 표시합니다.
4. **클로닝 단계화**:
   - 1단계: 경량 화자 임베딩(예: x-vector / `speaker_encoder`)으로 웹 E2E를 먼저 완성.
   - 2단계: 레퍼런스 오디오 + 예문 텍스트를 함께 넣는 ICL(In-Context Learning) 방식으로 음색·억양 유사도 강화.
5. **수치 동등성 검증 (Golden test)**: 각 모델 포팅 시 공식 Python 참조 구현과 단계별 텐서(특징/임베딩/로짓/파형) 오차를 비교해 버그를 조기에 잡습니다.
