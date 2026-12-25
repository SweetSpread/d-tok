# Changelog

이 프로젝트의 주요 변경 사항을 기록합니다.  
형식은 [Keep a Changelog](https://keepachangelog.com/ko/1.1.0/)를 따릅니다.

## [Unreleased]

## [0.2.0] - 2026-12-25

### Added
- **데이터 저장소 분기 (로컬 JSON / PostgreSQL)**:
  - 설정창(`⚙`)에 `🗄️ 데이터 저장소` 섹션 추가: 기본 `로컬 JSON` 모드 유지, `PostgreSQL DB` 선택 시 `DTOK_DATABASE_URL`을 `.env`에 `dbstring`으로 저장(비밀번호 마스킹 처리)
  - PostgreSQL 모드 연결 시 기존 JSON 구조 기반 5개 테이블(`dtok_chat_logs`, `dtok_memos`, `dtok_alarms`, `dtok_lora_samples`, `dtok_kv_store`) 자동 초기화 (`sqlx` + `tls-rustls`)
  - `[연결 테스트]` 및 `[JSON → DB 가져오기]` 일괄 마이그레이션 기능 추가
- **외부 연동 (Webhook) — HTTP API / PostgreSQL Direct 분기 및 글감 포착 배너**:
  - 설정창(`⚙`)에 `🔗 외부 연동 (Webhook)` 토글(기본 OFF), 전송 방식(`HTTP API` / `PostgreSQL Direct`), `d-tok DB 연결 재사용` 옵션, 별도 `WEBHOOK_DATABASE_URL`(`.env` 저장) 및 `[연결 테스트]` 추가
  - 사용자 커스텀 `대화 추출 · 톤 프롬프트`와 기본 공개 범위(`private`/`public`) 설정 지원
  - 앱 실행 이후 이번 세션 대화만 대상으로 4대 시그널(템포 반전·번복, 하찮은 삽질·해결, 작업물 인증, 건조한 유머 티키타카)을 백그라운드에서 포착해 원클릭 전송 배너 표시
  - 배너 내 `🔒비공개 / 🌐공개` 1클릭 전환 및 논블로킹 전송(HTTP Mode B / PostgreSQL `threads_inbox` Direct INSERT, 중복 방지 `source_ref` 적용)
  - 전송 대상(HTTP 서버 / PostgreSQL DB)이 꺼져 있거나 연결 불가할 때 상태바와 채팅창 알림으로 **`❌ 전송 실패`** 명확히 표시
- **응답 대기 말풍선 및 요청 중단 / 엔진 전환 취소**:
  - 응답 생성 중 채팅창 내에 엔진별 대기 문구·경과 초(`· Ns`)·점 애니메이션이 표시되는 임시 말풍선을 먼저 생성하고, 실제 응답 도착 시 정식 말풍선으로 교체(상단 상태 줄에 보조 표시 유지)
  - 대기 말풍선 옆 **`[중단]`** 버튼 클릭 또는 대기 중 상단 엔진 전환·설정창 엔진 변경 시, 백엔드 세대 취소(`request_gen` + `tokio::sync::Notify`)로 진행 중인 요청을 즉시 중단하고 로그·메모·닉네임·알람 오염을 방지
- **앱 오류 파일 로깅 (`dtok_app.log`)**:
  - DB·Webhook·LLM 오류 및 패닉 발생 시 로컬 데이터 경로의 `dtok_app.log`에 타임스탬프와 함께 기록(512KB 초과 시 `dtok_app.log.1`로 로테이션, DB URL 비밀번호 마스킹 유지)
- **macOS 원클릭 빌드·등록·정리 스크립트 (`scripts/install_macos.sh`)**:
  - `d-tok.app` 릴리스 빌드 → `/Applications/d-tok.app` 안전 교체(`.new` 스테이징) → `src-tauri/target/release` 자동 정리 및 단계별 오류 안내·macOS 알림 센터 팝업(`--open`, `--keep-release`, `--no-notify` 옵션 지원)

### Changed
- **프롬프트 다이어트 및 KV Prefix 캐싱 최적화**:
  - `system` 프롬프트에서 매 턴 변하는 시간·내적 상태·메모·음악 스냅샷을 분리해 100% 정적으로 유지하고, 동적 맥락은 마지막 `user` 메시지의 `<참고>` 블록으로 이동해 로컬/클라우드 KV 캐싱이 깨지지 않도록 개선
  - 일반 대화에서는 시간·알람·음악 보관함·평온 상태 팁을 생략하고 첫인사·알람·시간/음악 관련 발화 시에만 조건부 주입
  - 메모(확실한 기억 우선 최대 10개 / 500자) 및 히스토리 윈도우(Local 16턴·6,000자 / Cloud 24턴·10,000자) 경량화로 응답 속도 개선

### Fixed
- **Anthropic Claude 연결 오류 수정**: Claude API 요청(대화 호출 및 백그라운드 메모 업데이트)에서 `temperature`·`top_p` 샘플링 파라미터를 제외해 해당 옵션을 허용하지 않는 최신 Claude 모델의 연결 실패(HTTP 400)를 해결하고 설정창 안내 문구를 갱신
- **Local LLM(MLX 등) 연결 안정성 개선**: 로컬 요청 전용 HTTP/1.1 클라이언트(`no_proxy`, `pool_max_idle_per_host(0)`, `Connection: close`), 타임아웃 확대(채팅 300초 / 메모 180초), 400/422 재시도 시 응답 본문 소비, `TimeoutError`·`ConnectError` 오류 안내 분리로 `ConnectionResetError` 및 오인 메시지 완화
- **상단 엔진 전환 상태 문구 수정**: `local` 외 모든 엔진 전환 시 `"Cloud Gemini"`로 고정 표시되던 문제를 실제 선택 엔진명·모델명이 나오도록 수정
- **로컬 추론(reasoning) 모델 응답 잘림 및 `ParseError` 수정**: 로컬 LLM 요청의 `max_tokens`를 `4096`으로 상향하고 `ChoiceMessage.content`를 `Option<String>`으로 변경해, 추론 토큰 소진으로 `content`가 `null`이 반환될 때 `ParseError` 대신 `finish_reason`/`reasoning` 기반의 실제 원인을 안내하도록 개선
- **PostgreSQL Direct 전송 패닉 및 오류 원인 은폐 수정**: `threads_inbox` 삽입 쿼리를 `RETURNING id::text` + `try_get::<String, _>(0)`로 바꿔 `id` 컬럼 타입(`INT4`/`INT8`/`UUID`/`TEXT`) 불일치 패닉을 방지하고, `run_db_async`/`run_db_sync`가 `JoinHandle`을 직접 대기해 패닉 시 실제 원인을 반환·기록하도록 개선
- **재접속·장시간 공백 문맥 꼬임 보정**: 첫인사가 연결 오류로 실패한 뒤 앱 재실행 첫 대화이거나 직전 유효 대화로부터 20분 이상 공백이 생긴 경우, 정적 `system` 프롬프트(KV 캐시)를 깨지 않고 마지막 `user` 메시지의 `<참고>`에 재접속·공백 안내와 현재 시각을 조건부 주입하고 타임아웃 오류 응답도 히스토리 필터 대상에 추가

### Security
- **API 키 `.env` 단일 관리 및 평문 저장 차단**: OpenAI·Claude·Local·사용자 프리셋 API 키를 `.env`에서만 관리하도록 변경하고 `dtok_config.json` 직렬화 시 모든 `api_key`를 제외(구버전 JSON에 남아 있던 평문 키는 실행 시 `.env`로 자동 이관 후 제거)
- **`.env` 파일 권한 강화 (`0600`)**: macOS/Linux 환경에서 `.env` 생성·수정 시 소유자 전용 읽기/쓰기 권한(`0600`)을 강제 적용
- **WebView CSP 활성화**: 테마 초기화 인라인 스크립트를 `ui/theme-init.js`로 분리하고 `tauri.conf.json`에 `script-src 'self'` 기반 Content Security Policy를 적용

## [0.1.0] - 2026-12-19

### Added
- **크로스플랫폼 데스크톱 위젯 UI (Tauri v2 · macOS / Windows)**:
  - 채팅창과 미니 플로팅 모드(`Tab` 전환), 창 크기 조절 및 표정 아바타 연동
  - OS별 로컬 데이터 경로(`Application Support` / `%APPDATA%`), 이모지 번들 경로 및 GitHub Actions 자동 릴리즈 빌드
- **눈 편한 화면 테마 시스템**:
  - 난시 빛번짐(할레이션)을 줄인 `웜 페이퍼(warm-paper)` 기본 테마 적용
  - 5가지 내장 테마 제공: `웜 페이퍼`, `세이지 미스트`, `소프트 라벤더`, `소프트 슬레이트`(저대비 다크), `옵시디언 블랙`(기존 다크 글래스)
  - 사용자 커스텀 테마 생성·수정·삭제(배경색, 기본 글자색, 내 말풍선/폰트색, AI 말풍선/폰트색 개별 지정 및 실시간 미리보기)
- **멀티 LLM 엔진 지원**: Google Gemini, OpenAI(ChatGPT), Anthropic Claude, Local LLM(MLX, Ollama, LM Studio, llama.cpp 및 사용자 커스텀 프리셋)
- **실시간 추론 파라미터 설정**: 설정창(`⚙`)에서 `Temperature`, `Top-P`, `Min-P (Local)` 수정 즉시 반영
- **대화 맥락 & 기억 관리**:
  - 최근 대화 히스토리 정규화(중복 제거, 오류 응답 필터링, 역할 교대 정렬) 및 컨텍스트 윈도우 확대
  - 롤링 대화 흐름 요약(`dtok_context.json`), 감쇄 기반 장기 메모(`dtok_memo.json`), 백그라운드 알람 및 유휴(idle) 말걸기
- **음악 연동**:
  - iTunes Search API 온디맨드 곡 검색
  - Apple Music 즐겨찾기·플레이리스트 **사용자 수동 동기화** (macOS 전용 · 읽기 전용 로컬 스냅샷, AI 직접 실행 없음)
- **대화 백업 & LoRA 데이터 관리**:
  - 상단 `마지막 백업일(YY.MM.DD)` 표기, 설정창에서 사용자 백업 폴더 지정(네이티브 폴더 선택창 / 직접 입력 / 기본값 복원) 및 폴더 바로 열기
  - 우클릭 이모지 교정, `☆` 버튼으로 LoRA 학습용 대화 샘플 저장
