# Changelog

이 프로젝트의 주요 변경 사항을 기록합니다.  
형식은 [Keep a Changelog](https://keepachangelog.com/ko/1.1.0/)를 따릅니다.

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
