# Changelog

이 프로젝트의 주요 변경 사항을 기록합니다.  
형식은 [Keep a Changelog](https://keepachangelog.com/ko/1.1.0/)를 따릅니다.

## [0.1.0] - 2026-12-17

### Added
- **macOS 데스크톱 위젯 UI (Tauri v2)**: 다크 글래스 채팅창과 미니 플로팅 모드(`Tab` 전환), 창 크기 조절 및 표정 아바타 연동
- **멀티 LLM 엔진 지원**: Google Gemini, OpenAI(ChatGPT), Anthropic Claude, Local LLM(MLX, Ollama, LM Studio, llama.cpp 및 사용자 커스텀 프리셋)
- **실시간 추론 파라미터 설정**: 설정창(`⚙`)에서 `Temperature`, `Top-P`, `Min-P (Local)` 수정 즉시 반영
- **대화 맥락 & 기억 관리**:
  - 최근 대화 히스토리 정규화(중복 제거, 오류 응답 필터링, 역할 교대 정렬) 및 컨텍스트 윈도우 확대
  - 롤링 대화 흐름 요약(`dtok_context.json`) 및 감쇄 기반 장기 메모(`dtok_memo.json`)
  - 백그라운드 알람 예약/취소 및 유휴(idle) 말걸기
- **애플 뮤직(음악) 연동**:
  - iTunes Search API 온디맨드 곡 검색
  - Apple Music 즐겨찾기·플레이리스트 **사용자 수동 동기화** (읽기 전용 로컬 스냅샷, AI 직접 실행 없음)
- **표정 교정 & LoRA 데이터 수집**: 우클릭 이모지 교정, `☆` 버튼으로 대화 샘플 저장, 대화 기록 스냅샷 백업
