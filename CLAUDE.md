# mmgadget

Mediocre Maker의 멀티 가젯 모노레포(`Mediocre-Maker/mmgadget`). 실제 기구·장치(파라메트릭 CAD, 공차·조립 자동 검증, 3D 프린팅 산출물)와 인터랙티브 웹 가젯을 `gadgets/` 아래 가젯 단위로 구성한다(현재 1차 가젯: `gadgets/voice-clone/`).

## 생태계 역할 분담 및 연동
- `mmgadget` (`Mediocre-Maker/mmgadget`): 기구·장치 제작(파라메트릭 CAD, 자동 검증, `.3mf`/`.stl` 산출물)과 인터랙티브 웹 가젯 담당.
- `mmsim` (`Mediocre-Maker/mmsim`): 기구가 구동되는 물리·시스템 환경을 구현하는 Digital Twin 시뮬레이션 담당.
- **디지털 트윈 연동**: 기구 가젯은 부품 치수·파라미터·매니페스트·CAD 메시 산출물을 `mmsim` 시뮬레이터에서 그대로 불러와 구동 환경·물리 검증을 수행할 수 있는 구조로 유지한다(`기구 설계 → 자동 검증 → mmsim 3D/물리 연동 → 실물 출력`).
- **결과물 연계**: 웹 데모는 `mediocremaker.org`, 제작·시뮬레이션·실물 출력 과정은 Mediocre Maker YouTube 콘텐츠로 연결한다.

## 3D 프린팅 워크플로
- 파라메트릭 CAD 설계·공차/조립 자동 검증·`.3mf`/`.stl` 생성을 코드 기반으로 재현 가능하게 수행한다.
- 생성한 `.3mf`/`.stl` 산출물은 슬라이서(예: Bambu Studio)에서 배향·서포트·필라멘트(AMS 등) 설정을 확인한 뒤 출력한다(완성본 공개 시 MakerWorld 배포 가능).

## 작업 규칙
- **웹 가젯 원칙**: 브라우저 WebGPU(및 CPU fallback) 로컬 실행을 우선 목표로 하며, 라이선스 2단 구분을 지킨다(`mediocremaker.org` 웹 배포는 Apache 2.0 / MIT 등 오픈 라이선스 모델만 허용; 제약 모델은 로컬 실험·영상 비교 데모 전용).
- **오픈소스 및 기여 정책**: 저장소는 MIT 라이선스(`LICENSE`)로 공개 운영하며, 외부 PR은 받지 않고 GitHub Issues로만 버그 제보·아이디어·피드백을 접수한다(`CONTRIBUTING.md` 참조).
- **공개 저장소 위생**: 코드·문서·커밋에 개인정보(실명, 개인 이메일), 로컬 절대경로, 머신 호스트명, 시크릿·토큰, 비공개 운영 정보를 포함하지 않는다.
