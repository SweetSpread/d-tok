# d-tok

macOS 데스크톱 한구석에 띄워두는 AI 디지털 룸메이트 위젯입니다.  
Tauri v2(Rust)와 순수 HTML/CSS/JS로 제작되었습니다.

## 주요 기능

- **채팅 & 미니 플로팅 모드**: 채팅창과 미니 플로팅 위젯을 `Tab`으로 즉시 전환
- **눈 편한 화면 테마**:
  - 난시 빛번짐을 줄인 `웜 페이퍼` 기본 테마 포함 5가지 내장 테마(`웜 페이퍼`, `세이지 미스트`, `소프트 라벤더`, `소프트 슬레이트`, `옵시디언 블랙`)
  - 설정창에서 배경·기본 글자·내 말풍선/폰트·AI 말풍선/폰트 색상을 각각 지정해 사용자 테마 생성·수정·삭제 및 실시간 미리보기 지원
- **멀티 LLM 지원**: Google Gemini, OpenAI(ChatGPT), Anthropic Claude, Local LLM(MLX, Ollama, LM Studio, llama.cpp, 사용자 커스텀 프리셋)
- **실시간 추론 파라미터 조절**: 설정창(`⚙`)에서 `Temperature`, `Top-P`, `Min-P (Local)` 수정 시 즉시 반영
- **맥락 유지 & 기억 관리**: 대화 히스토리 정규화, 롤링 대화 흐름 요약, 장기 메모 감쇄 관리, 백그라운드 알람
- **음악 연동**:
  - iTunes Search API 온디맨드 곡 검색
  - Apple Music 즐겨찾기·플레이리스트 **사용자 수동 동기화** (읽기 전용 로컬 스냅샷, AI 직접 실행 없음)
- **표정 & 학습 데이터 · 백업 관리**: 우클릭 이모지 교정, `☆` 버튼으로 LoRA 학습용 대화 샘플 저장, 마지막 백업일(`YY.MM.DD`) 표시 및 설정창 백업 폴더 지정·Finder 열기 지원

## 실행 및 빌드

### 요구 사항
- macOS
- Rust (Edition 2024 / 1.92+)
- `cargo-tauri` CLI (`cargo install tauri-cli`)

### 개발 실행
```bash
cd src-tauri
cargo run
```

### macOS 앱 번들 빌드 (`.app`)
```bash
cd src-tauri
cargo tauri build --bundles app
```
빌드 결과물은 `src-tauri/target/release/bundle/macos/d-tok.app`에 생성됩니다.

## 설정 및 데이터 경로

- 앱 상단 `⚙` 설정창에서 화면 테마, 활성 엔진, API 키, 모델, 샘플링 파라미터를 바로 설정할 수 있습니다.
- 사용자 설정, `.env`, 대화 로그, 메모, 음악 스냅샷은 아래 로컬 경로에 저장됩니다:
  ```text
  ~/Library/Application Support/kr.me.deskon.dtok/
  ```

## 변경 이력

주요 변경 사항은 [CHANGELOG.md](./CHANGELOG.md)에서 확인할 수 있습니다.

## 라이선스

- 소스 코드: [MIT License](./LICENSE)
- 이모지 에셋: [Microsoft Fluent Emoji](https://github.com/microsoft/fluentui-emoji) (MIT License)
