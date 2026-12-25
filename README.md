# d-tok

데스크톱 한구석에 띄워두는 AI 디지털 룸메이트 위젯입니다. (**macOS / Windows 지원**)  
Tauri v2(Rust)와 순수 HTML/CSS/JS로 제작되었습니다.

## 다운로드

[GitHub Releases](https://github.com/SweetSpread/d-tok/releases)에서 OS에 맞는 설치 파일을 받아 바로 실행할 수 있습니다.
- **macOS (Apple Silicon)**: `.dmg` 설치 후 첫 실행 시 보안 경고가 뜨면 터미널에서 `xattr -cr /Applications/d-tok.app` 실행
- **Windows (x64)**: `.exe` 또는 `.msi` 설치 파일 실행

## 주요 기능

- **채팅 & 미니 플로팅 모드**: 채팅창과 미니 플로팅 위젯을 `Tab`으로 즉시 전환
- **눈 편한 화면 테마**:
  - 난시 빛번짐을 줄인 `웜 페이퍼` 기본 테마 포함 5가지 내장 테마(`웜 페이퍼`, `세이지 미스트`, `소프트 라벤더`, `소프트 슬레이트`, `옵시디언 블랙`)
  - 설정창에서 배경·기본 글자·내 말풍선/폰트·AI 말풍선/폰트 색상을 각각 지정해 사용자 테마 생성·수정·삭제 및 실시간 미리보기 지원
- **멀티 LLM 지원**: Google Gemini, OpenAI(ChatGPT), Anthropic Claude, Local LLM(MLX, Ollama, LM Studio, llama.cpp, 사용자 커스텀 프리셋) · 응답 대기 말풍선(경과 초 표시), `[중단]` 버튼 및 대기 중 엔진 전환 시 이전 요청 자동 취소 지원
- **실시간 추론 파라미터 조절**: 설정창(`⚙`)에서 `Temperature`, `Top-P`, `Min-P (Local)` 수정 시 즉시 반영 (Anthropic Claude는 샘플링 파라미터 미전송 · 모델 기본값 사용)
- **맥락 유지 & 기억 관리**: 정적 시스템 프롬프트(KV 캐싱 유지)와 조건부 컨텍스트 주입(시간·알람·음악), 대화 히스토리 정규화, 롤링 대화 흐름 요약, 장기 메모 감쇄 관리, 백그라운드 알람
- **음악 연동**:
  - iTunes Search API 온디맨드 곡 검색
  - Apple Music 즐겨찾기·플레이리스트 **사용자 수동 동기화** (macOS 전용 · 읽기 전용 로컬 스냅샷, AI 직접 실행 없음)
- **데이터 저장소 분기 (JSON / PostgreSQL)**: 기본값은 설치 없이 바로 쓰는 로컬 JSON이며, 설정창(`⚙`)에서 PostgreSQL 모드로 전환해 대화·메모·알람·LoRA·상태를 DB(`dtok_*` 5개 테이블)에 저장하고 기존 JSON 데이터를 가져올 수 있음
- **표정 & 학습 데이터 · 백업 관리**: 우클릭 이모지 교정, `☆` 버튼으로 LoRA 학습용 대화 샘플 저장, 마지막 백업일(`YY.MM.DD`) 표시 및 설정창 백업 폴더 지정·열기 지원
- **외부 연동 (Webhook · 옵션)**: 설정창에서 토글 활성화 후 **HTTP API** 또는 **PostgreSQL Direct** 방식을 선택해, 앱 실행 이후 대화의 주요 장면을 원클릭 배너(`🔒비공개 / 🌐공개` 전환, 사용자 지정 톤 프롬프트 지원)로 논블로킹 전송

## 직접 실행 및 빌드

### 요구 사항
- macOS 또는 Windows
- Rust (Edition 2024 / 1.92+)
- `cargo-tauri` CLI (`cargo install tauri-cli`)

### 개발 실행
```bash
cd src-tauri
cargo run
```

### 앱 번들 빌드
```bash
cd src-tauri
cargo tauri build
```
- macOS: `src-tauri/target/release/bundle/macos/d-tok.app` / `dmg/*.dmg`
- Windows: `src-tauri/target/release/bundle/nsis/*.exe` / `msi/*.msi`

#### macOS 원클릭 빌드·등록·정리 스크립트
```bash
./scripts/install_macos.sh [--open] [--keep-release] [--no-notify]
```
- `d-tok.app` 빌드 → 실행 중인 앱 종료 후 `/Applications/d-tok.app` 안전 교체 → `src-tauri/target/release` 임시 파일 자동 정리 및 완료/오류 시 macOS 알림 센터 팝업 표시

## 외부 연동 (Webhook · 주요 대화 자동 추출)

기본값은 **OFF**이며, `⚙` 설정창의 **🔗 외부 연동 (Webhook)** 토글을 켜고 **HTTP API** 또는 **PostgreSQL Direct** 방식을 선택해 사용할 수 있습니다.

- **전송 방식 선택**:
  - **HTTP API**: 지정한 HTTP Endpoint URL로 대화 원문 및 메타데이터를 `POST` 전송합니다.
  - **PostgreSQL Direct**: 외부 서버가 꺼져 있어도 지정한 PostgreSQL DB(또는 d-tok DB 연결 재사용)의 `threads_inbox` 테이블에 건조한 사실 요약(`abstract_summary`)과 메타데이터를 직접 `INSERT`합니다.
  - 전송 대상(HTTP 서버 또는 PostgreSQL DB)이 꺼져 있거나 연결할 수 없는 경우 상태바와 채팅창 알림으로 **`❌ 전송 실패`**를 명확히 표시합니다.
- **추출 시간 기준**: 앱을 실행한 시각 이후의 **이번 세션 대화만** 대상으로 분석합니다. (이전 세션의 과거 대화는 제외)
- **자동 포착 & 1클릭 승인**: 대화 중 반전·번복, 삽질·해결, 작업물 인증, 유머 티키타카 같은 주요 장면이 포착되면 입력창 위에 `✨ 글감 포착` 배너가 표시됩니다. 배너에서 `🔒비공개 / 🌐공개`를 1클릭으로 전환한 뒤 **전송**을 누르면 대화가 멈추지 않고 백그라운드로 전송됩니다.
- **사용자 톤 프롬프트**: 설정창의 `대화 추출 · 톤 프롬프트`에 원하는 기준이나 말투(예: *1인칭 데드팬 관찰자 톤, 사실 위주 단문*)를 적어두면, 포착 판단과 전송 페이로드(`metadata.tone_prompt`)에 모두 반영됩니다.
- **HTTP 전송 형식 (`POST <Endpoint URL>`, `Content-Type: application/json`)**:
  ```json
  {
    "source": "d-tok",
    "visibility": "private",
    "category": "observation",
    "project": null,
    "source_ref": "dtok:sess_20261219_213000:turns_3_6",
    "messages": [
      { "role": "user", "content": "..." },
      { "role": "assistant", "content": "..." }
    ],
    "metadata": {
      "session_id": "sess_20261219_213000",
      "turn_count": 4,
      "hint": "포착 요약",
      "speaker_name": "루아",
      "speaker_perspective": "first_person_dtok_ai",
      "active_provider": "cloud",
      "active_model": "gemini-3.5-flash",
      "model_hashtag": "#gemini_3_5_flash",
      "tone_prompt": "사용자 지정 톤 프롬프트(입력 시 포함)"
    }
  }
  ```

## 설정 및 데이터 경로

- 앱 상단 `⚙` 설정창에서 화면 테마, 데이터 저장소(JSON / PostgreSQL), 백업 폴더, 외부 연동(HTTP / PostgreSQL Direct), 활성 엔진, API 키, 모델, 샘플링 파라미터를 바로 설정할 수 있습니다.
- API 키 및 PostgreSQL 접속 문자열(`DTOK_DATABASE_URL`, `WEBHOOK_DATABASE_URL`)은 로컬 `.env` 파일에만 저장됩니다.
- 사용자 설정, `.env`, 대화 로그, 메모, 음악 스냅샷, 오류 로그(`data/dtok_app.log`)는 아래 로컬 경로에 저장됩니다:
  - **macOS**: `~/Library/Application Support/kr.me.deskon.dtok/`
  - **Windows**: `%APPDATA%\kr.me.deskon.dtok\`

## 변경 이력

주요 변경 사항은 [CHANGELOG.md](./CHANGELOG.md)에서 확인할 수 있습니다.

## 라이선스

- 소스 코드: [MIT License](./LICENSE)
- 이모지 에셋: [Microsoft Fluent Emoji](https://github.com/microsoft/fluentui-emoji) (MIT License)
