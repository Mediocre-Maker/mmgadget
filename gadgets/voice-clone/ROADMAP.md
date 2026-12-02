# voice-clone 로드맵

큰 설계보다 빠른 검증과 측정 가능한 마일스톤 중심으로 진행합니다.

## M0. 로컬 기준선 벤치마크 & 1차 포팅 모델 확정
- [ ] 한국어/영어 공통 낭독 예문 세트(3~10초) 및 평가 문장 세트 준비
- [ ] 로컬 Python(`uv`) 환경에서 후보 모델(`Qwen3-TTS-12Hz-0.6B-Base`, `M5-TTS-50M-VoiceClone`, `Fun-CosyVoice3-0.5B`, 필요 시 `Chatterbox`·`VoxCPM2`·`Supertonic 3`)의 한국어 보이스 클로닝 품질·속도·메모리·라이선스 원문 재확인
- [ ] 웹 배포 1차 포팅 타깃(예: 고품질 `Qwen3-TTS-0.6B` 또는 초경량 `M5-TTS-50M`) 및 영상 비교 데모용 모델 목록 확정
- [ ] Golden test용 기준 입력/중간 텐서/출력 WAV 픽스처 생성

## M1. Rust/Burn 워크스페이스 스캐폴딩 & 네이티브 추론 개통
- [ ] `gadgets/voice-clone` Cargo 워크스페이스(`voice-core`, `voice-cli`, `voice-wasm`) 및 `burn 0.22` 기본 설정
- [ ] 1차 확정 모델의 가중치 변환 파이프라인 및 네이티브(`burn-wgpu` / CPU) 추론 구현
- [ ] M0 Golden test 대비 수치·오디오 동등성 통과 및 네이티브 RTF 측정

## M2. 양자화 & WASM(WebGPU / CPU fallback) 최적화
- [ ] `wasm-pack` 구성 및 `voice-wasm` `wasm32-unknown-unknown` 빌드 개통
- [ ] Q4/Q8 양자화 적용, 가중치 분할 로딩 + 브라우저 캐시(Cache API / IndexedDB) 구현
- [ ] WebGPU 가속 경로와 CPU fallback 경로 각각 동작 및 메모리 피크·RTF 계측

## M3. 브라우저 웹 데모 (`web/`) 완성
- [ ] 예문 프롬프트 표시 + 마이크 녹음(Web Audio API, 리샘플링·트리밍·파형 미리보기)
- [ ] Web Worker 기반 모델 로딩 진행률, 백엔드(WebGPU/CPU) 표시, 텍스트 입력 → 음성 합성·재생·WAV 다운로드
- [ ] 실제 브라우저(주요 데스크톱 브라우저)에서 E2E 녹음→클로닝→합성 검증

## M4. 웹 게시(`mediocremaker.org`) & 영상 콘텐츠화
- [ ] 가중치 외부 호스팅 연결 및 `mediocremaker.org` 페이지/임베드 통합
- [ ] Mediocre Maker YouTube 영상용 모델 비교 오디오 샘플, WebGPU vs CPU 벤치마크, Rust/Burn 최적화 스토리 정리
