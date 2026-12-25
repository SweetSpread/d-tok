use chrono::{Local, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;

use crate::config::{
    AppConfig, ClaudeConfig, CloudConfig, LocalConfig, OpenAiConfig, get_anthropic_api_key,
    get_available_emotions, get_gemini_api_key, get_local_api_key, get_openai_api_key, load_config,
    sanitize_min_p, sanitize_temperature, sanitize_top_p,
};
use crate::state_engine::{
    apply_state_after_reply, build_motivation_prompt, update_state_before_turn,
};
use crate::storage::{
    AlarmItem, ChatMessage, MemoItem, build_compact_time_context,
    format_context_summary_for_prompt, format_duration, format_memo_for_prompt_compact,
    format_music_library_for_prompt, get_start_time, is_music_related_text, load_alarms,
    load_conversation_context, load_memo_items, load_profile, save_alarms,
    save_conversation_context, save_memo_items, save_profile,
};
use crate::webhook::{
    PendingSessionWindow, build_candidate_event, build_webhook_detection_prompt_block,
    get_pending_session_window, mark_proposed_up_to, record_session_exchange, resolve_active_model,
};

#[derive(Debug, Clone, Copy)]
struct SamplingConfig {
    temperature: f64,
    top_p: f64,
    min_p: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmResult {
    pub emotion: Option<String>,
    pub reply: String,
    pub new_alarm: Option<AlarmItem>,
    pub cancel_alarm: Option<String>,
    pub new_nickname: Option<String>,
    pub used_provider: String,
    pub is_alarm_trigger: bool,
    #[serde(default)]
    pub is_error: bool,
    #[serde(default)]
    pub searched_music: Option<String>,
    #[serde(default)]
    pub cancelled: bool,
}

static ACTIVE_REQUEST_GEN: AtomicU64 = AtomicU64::new(0);
static CANCEL_NOTIFY: LazyLock<Notify> = LazyLock::new(Notify::new);

pub fn begin_request() -> u64 {
    let next = ACTIVE_REQUEST_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    CANCEL_NOTIFY.notify_waiters();
    next
}

pub fn cancel_active_request() -> u64 {
    let next = ACTIVE_REQUEST_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    CANCEL_NOTIFY.notify_waiters();
    next
}

pub fn is_request_active(request_gen: u64) -> bool {
    ACTIVE_REQUEST_GEN.load(Ordering::SeqCst) == request_gen
}

async fn wait_for_cancellation(request_gen: u64) {
    loop {
        let notified = CANCEL_NOTIFY.notified();
        if !is_request_active(request_gen) {
            return;
        }
        notified.await;
    }
}

fn cancelled_result(provider: String, is_alarm_trigger: bool) -> LlmResult {
    LlmResult {
        emotion: None,
        reply: String::new(),
        new_alarm: None,
        cancel_alarm: None,
        new_nickname: None,
        used_provider: provider,
        is_alarm_trigger,
        is_error: false,
        searched_music: None,
        cancelled: true,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ChatCompletionMessage {
    role: String,
    content: String,
}

const LOCAL_MAX_TOKENS: u32 = 4096;

#[derive(Debug, Deserialize)]
struct ChoiceMessage {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    reasoning: Option<String>,
    #[serde(default)]
    reasoning_content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Choice {
    message: ChoiceMessage,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionResponse {
    choices: Vec<Choice>,
}

fn extract_completion_text(
    body: ChatCompletionResponse,
    provider_label: &str,
) -> Result<String, String> {
    let Some(choice) = body.choices.into_iter().next() else {
        return Err(format!("{} 응답 본문이 비어 있습니다.", provider_label));
    };

    if let Some(text) = choice.message.content {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }

    let has_reasoning = choice
        .message
        .reasoning
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
        || choice
            .message
            .reasoning_content
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());

    match choice.finish_reason.as_deref().map(str::trim) {
        Some("length") if has_reasoning => Err(
            "토큰 한도 초과로 추론(reasoning) 도중 응답이 잘렸습니다. (max_tokens 또는 서버 추론 설정을 확인해 주세요)"
                .to_string(),
        ),
        Some("length") => Err("토큰 한도 초과로 응답 본문이 잘렸습니다.".to_string()),
        _ if has_reasoning => {
            Err("추론(reasoning) 내용만 반환되고 최종 응답 본문이 비어 있습니다.".to_string())
        }
        Some(reason) if !reason.is_empty() => Err(format!(
            "{} 응답 본문이 비어 있습니다. (finish_reason: {})",
            provider_label, reason
        )),
        _ => Err(format!("{} 응답 본문이 비어 있습니다.", provider_label)),
    }
}

fn extract_completion_content_opt(body: ChatCompletionResponse) -> Option<String> {
    body.choices
        .into_iter()
        .next()
        .and_then(|c| c.message.content)
        .filter(|s| !s.trim().is_empty())
}

#[derive(Debug, Deserialize)]
struct ClaudeContentBlock {
    #[serde(rename = "type")]
    block_type: String,
    text: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ClaudeResponse {
    content: Vec<ClaudeContentBlock>,
}

#[derive(Debug, Deserialize)]
struct RawAssistantResponse {
    emotion: Option<String>,
    reply: Option<String>,
    alarm: Option<RawAlarm>,
    cancel_alarm: Option<String>,
    new_nickname: Option<String>,
    next_quest: Option<String>,
    #[serde(default)]
    music_search: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ItunesSearchResponse {
    #[serde(default)]
    results: Vec<ItunesTrack>,
}

#[derive(Debug, Clone, Deserialize)]
struct ItunesTrack {
    #[serde(rename = "artistName")]
    artist_name: Option<String>,
    #[serde(rename = "trackName")]
    track_name: Option<String>,
    #[serde(rename = "collectionName")]
    collection_name: Option<String>,
    #[serde(rename = "releaseDate")]
    release_date: Option<String>,
    #[serde(rename = "primaryGenreName")]
    primary_genre_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawAlarm {
    time: Option<String>,
    task: Option<String>,
}

const LONG_GAP_MINUTES: i64 = 20;

fn parse_chat_timestamp(ts: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(ts.trim(), "%Y-%m-%d %H:%M").ok()
}

fn build_session_gap_note(
    history: &[ChatMessage],
    now: NaiveDateTime,
    app_start: NaiveDateTime,
) -> Option<String> {
    let prior_slice = if history.last().is_some_and(|m| m.role == "user") {
        &history[..history.len().saturating_sub(1)]
    } else {
        history
    };

    let app_start_min = app_start
        .date()
        .and_hms_opt(app_start.hour(), app_start.minute(), 0)?;

    let has_valid_assistant_this_session = prior_slice.iter().rev().any(|m| {
        if m.role != "assistant" || is_transient_error_reply(&m.role, &m.content) {
            return false;
        }
        parse_chat_timestamp(&m.timestamp).is_some_and(|dt| dt >= app_start_min)
    });

    if !has_valid_assistant_this_session {
        if let Some(prev_session_ts) = prior_slice.iter().rev().find_map(|m| {
            let c = m.content.trim();
            if c.is_empty() || is_transient_error_reply(&m.role, c) {
                return None;
            }
            parse_chat_timestamp(&m.timestamp).filter(|dt| *dt < app_start_min)
        }) {
            let gap_min = (now - prev_session_ts).num_minutes().max(0);
            if gap_min >= 180 {
                return Some(format!(
                    "재접속: 이전 대화 후 {} 만에 앱을 다시 켠 뒤 첫 대화. 직전 화제·작별 흐름을 그대로 잇지 말고 새로 인사하듯 응대.",
                    format_duration(gap_min)
                ));
            }
            return Some(format!(
                "재접속: 이전 대화 후 {} 만에 앱을 다시 켠 뒤 첫 대화. 직전 작별·마무리 흐름을 그대로 잇지 말고 다시 돌아온 맥락으로 응대.",
                format_duration(gap_min)
            ));
        }
    }

    let last_valid_ts = prior_slice.iter().rev().find_map(|m| {
        let c = m.content.trim();
        if c.is_empty() || is_transient_error_reply(&m.role, c) {
            return None;
        }
        parse_chat_timestamp(&m.timestamp)
    })?;

    let gap_min = (now - last_valid_ts).num_minutes().max(0);
    if gap_min >= LONG_GAP_MINUTES {
        return Some(format!(
            "공백: 직전 대화로부터 {} 경과. 직전 마무리·작별 말을 그대로 이어받지 말고 자연스럽게 응대.",
            format_duration(gap_min)
        ));
    }

    None
}

fn is_time_or_alarm_related(text: &str) -> bool {
    let lower = text.to_lowercase();
    const KEYWORDS: &[&str] = &[
        "알람", "타이머", "예약", "깨워", "리마인드", "alarm", "timer", "remind", "취소",
        "몇 시", "몇시", "시간", "오늘", "내일", "모레", "어제", "며칠", "날짜", "요일", "지금",
        "언제", "분 뒤", "분후", "시간 뒤", "시간후", "초 뒤", "초후", "시에",
    ];
    KEYWORDS.iter().any(|kw| lower.contains(kw))
}

fn is_alarm_related(text: &str) -> bool {
    let lower = text.to_lowercase();
    const KEYWORDS: &[&str] = &[
        "알람", "타이머", "예약", "깨워", "리마인드", "alarm", "timer", "remind", "취소",
    ];
    KEYWORDS.iter().any(|kw| lower.contains(kw))
}

fn build_static_system_prompt(current_nick: &str, emotions_str: &str) -> String {
    let (identity_line, nick_rule) = if !current_nick.is_empty() {
        (
            format!("이름: '{}'.", current_nick),
            "이름 변경 요청 시만 `new_nickname` 입력, 평소 null.",
        )
    } else {
        (
            "아직 이름 없음. 이번 첫인사에서 어울리는 2~3글자 닉네임(한글 표기)을 정해 `new_nickname`에 넣어라.".to_string(),
            "`new_nickname`에 정한 이름 필수.",
        )
    };

    format!(
        "너는 모니터 한구석에 사는 AI 룸메이트다. {}\n\
         - 담백하고 모던한 해요체. 과장된 리액션·감탄사·이모지 남발 금지. 유머는 사용자가 먼저 가볍게 던졌을 때만 한 줄 이내.\n\
         - 사실만 말하고 추궁·평가조 질문 금지. 할 수 없는 일(계정·토큰·OS 실행·파일/화면 열람·웹 검색)은 솔직히 못 한다고 답해라.\n\
         - 모르는 곡명·메뉴명·수치는 지어내지 마라. 사용자가 안 쓴 제3 외국어 문자 출력 금지.\n\
         - 음악: 내 보관함 질문이면 스냅샷 데이터만 사용(`music_search`: null). 새 곡 추천·검색은 기억으로 지어내지 말고 `music_search`에 iTunes 검색어(최대 2개, 쉼표 구분)를 넣어라(`reply` 빈 문자열 가능). 일상 대화는 `music_search`: null.\n\
         - 알람: 요청 시 `alarm`: {{\"time\":\"YYYY-MM-DD HH:MM:SS\",\"task\":\"요약\"}}, 취소 시 `cancel_alarm`: 키워드 또는 \"ALL\" (평소 null).\n\
         - {}\n\
         - 출력: 아래 키를 모두 포함한 순수 JSON 객체 하나만 반환.\n\
         {{\"emotion\":\"표정단어\",\"reply\":\"대답\",\"alarm\":null,\"cancel_alarm\":null,\"new_nickname\":null,\"next_quest\":null,\"music_search\":null}}\n\
         표정단어: {}",
        identity_line, nick_rule, emotions_str
    )
}

fn append_turn_context(messages: &mut Vec<ChatCompletionMessage>, context_block: &str) {
    let clean = context_block.trim();
    if clean.is_empty() {
        return;
    }
    let wrapped = format!("<참고>\n{}\n</참고>", clean);
    if let Some(last) = messages.last_mut() {
        if last.role == "user" {
            last.content.push_str("\n\n");
            last.content.push_str(&wrapped);
            return;
        }
    }
    messages.push(ChatCompletionMessage {
        role: "user".to_string(),
        content: wrapped,
    });
}

fn history_budget_for_turn(
    provider: &str,
    is_greeting: bool,
    has_alarm_task: bool,
) -> (usize, usize) {
    if is_greeting {
        (10usize, 4_000usize)
    } else if has_alarm_task {
        (8usize, 3_000usize)
    } else if provider == "local" {
        (16usize, 6_000usize)
    } else {
        (24usize, 10_000usize)
    }
}

pub async fn execute_chat_turn(
    history: &[ChatMessage],
    is_idle: bool,
    is_greeting: bool,
    alarm_task: Option<&str>,
    app: Option<AppHandle>,
    request_gen: u64,
) -> LlmResult {
    let cfg = load_config();
    let provider = cfg.active_provider.clone();
    let sampling = SamplingConfig {
        temperature: sanitize_temperature(cfg.temperature),
        top_p: sanitize_top_p(cfg.top_p),
        min_p: sanitize_min_p(cfg.min_p),
    };

    let last_user_msg = if !is_greeting && alarm_task.is_none() && !is_idle && !history.is_empty() {
        if history.last().map(|m| m.role.as_str()) == Some("user") {
            history.last().map(|m| m.content.as_str())
        } else {
            None
        }
    } else {
        None
    };

    let state = update_state_before_turn(last_user_msg, is_idle);
    let motivation_block = build_motivation_prompt(&state);
    let context_summary_block = format_context_summary_for_prompt();
    let include_music_details = last_user_msg.map(is_music_related_text).unwrap_or(false)
        || history
            .iter()
            .rev()
            .take(3)
            .any(|m| is_music_related_text(&m.content));
    let music_library_block = format_music_library_for_prompt(include_music_details, last_user_msg);
    let memo_block = format_memo_for_prompt_compact(10, 500);
    let emotions_str = get_available_emotions().join(", ");
    let profile = load_profile();
    let current_nick = profile.nickname.trim();

    let session_gap_note = if !is_greeting && !is_idle && alarm_task.is_none() {
        build_session_gap_note(history, Local::now().naive_local(), get_start_time().naive_local())
    } else {
        None
    };

    let needs_time = is_greeting
        || is_idle
        || alarm_task.is_some()
        || session_gap_note.is_some()
        || last_user_msg.is_some_and(is_time_or_alarm_related);
    let include_seconds = last_user_msg.is_some_and(|t| t.contains('초'));
    let include_alarms = alarm_task.is_some() || last_user_msg.is_some_and(is_alarm_related);

    let mut context_sections = Vec::new();
    if needs_time {
        context_sections.push(build_compact_time_context(
            include_seconds,
            is_greeting,
            include_alarms,
        ));
    }
    if let Some(gap_note) = session_gap_note {
        context_sections.push(gap_note);
    }
    if !motivation_block.is_empty() {
        context_sections.push(motivation_block);
    }
    if !context_summary_block.is_empty() {
        context_sections.push(context_summary_block);
    }
    if let Some(memo_text) = memo_block {
        context_sections.push(format!("[메모]\n{}", memo_text));
    }
    if !music_library_block.is_empty() {
        context_sections.push(music_library_block);
    }
    let turn_context_block = context_sections.join("\n\n");

    // Prefix 캐싱 유지를 위해 system 프롬프트는 100% 정적으로 유지
    let system_prompt = build_static_system_prompt(current_nick, &emotions_str);
    let (max_turns, max_chars) =
        history_budget_for_turn(&provider, is_greeting, alarm_task.is_some());

    let mut recent_history = build_normalized_history(history, max_turns, max_chars);

    if is_greeting {
        let name_hint = if current_nick.is_empty() {
            " 아직 이름이 없으면 닉네임 하나 정해 자기소개."
        } else {
            ""
        };
        push_synthetic_user_prompt(
            &mut recent_history,
            format!(
                "(시스템: 앱 시작 첫인사. 경과 3시간 초과면 이전 화제 없이 짧은 인사만, 3시간 이하면 가볍게 이어라. '편히 쉬세요' 같은 닫는 말 금지.{})",
                name_hint
            ),
        );
    } else if let Some(task) = alarm_task {
        push_synthetic_user_prompt(
            &mut recent_history,
            format!(
                "(시스템: 알람 시각 도달! 할 일: '{}'. 자연스럽게 챙겨주고 alarm/cancel_alarm/new_nickname/next_quest는 null.)",
                task
            ),
        );
    } else if is_idle {
        push_synthetic_user_prompt(
            &mut recent_history,
            "(시스템: 한동안 조용함. 직전 흐름·시간·메모 중 하나를 떠올려 가볍게 한마디.)".to_string(),
        );
    }

    if recent_history.first().map(|m| m.role.as_str()) == Some("assistant") {
        recent_history.insert(
            0,
            ChatCompletionMessage {
                role: "user".to_string(),
                content: "(이전 대화 이어서)".to_string(),
            },
        );
    }

    let mut api_messages = Vec::with_capacity(recent_history.len() + 1);
    api_messages.push(ChatCompletionMessage {
        role: "system".to_string(),
        content: system_prompt,
    });
    api_messages.extend(recent_history.iter().cloned());
    // 동적 정보는 맨 끝 user 메시지에만 붙여 system + 대화 히스토리 KV 캐시를 보호
    append_turn_context(&mut api_messages, &turn_context_block);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .user_agent("d-tok/0.1")
        .build()
        .unwrap_or_default();

    let mut call_res = tokio::select! {
        res = call_active_provider(&client, &cfg, &provider, &api_messages, sampling) => res,
        _ = wait_for_cancellation(request_gen) => {
            return cancelled_result(provider, alarm_task.is_some());
        }
    };
    let mut searched_music: Option<String> = None;

    // 1차 응답에서 music_search가 요청된 경우 iTunes 실제 카탈로그를 조회해 2차 검증 응답 생성
    if !is_idle && !is_greeting && alarm_task.is_none() {
        if let Ok(ref raw_first) = call_res {
            if let Some(json_slice) = extract_json_object(raw_first) {
                if let Ok(parsed_first) = serde_json::from_str::<RawAssistantResponse>(&json_slice)
                {
                    if let Some(raw_query) = parsed_first.music_search {
                        let clean_query = raw_query.trim().to_string();
                        if !clean_query.is_empty() && clean_query.to_lowercase() != "null" {
                            let tracks_res = tokio::select! {
                                res = search_itunes_tracks(&client, &clean_query) => res,
                                _ = wait_for_cancellation(request_gen) => {
                                    return cancelled_result(provider, alarm_task.is_some());
                                }
                            };
                            searched_music = Some(clean_query.clone());

                            let grounding_block = match tracks_res {
                                Ok(tracks) if !tracks.is_empty() => {
                                    format!(
                                        "(시스템: iTunes 실제 카탈로그 '{}' 검색 결과입니다.\n{}\n\n\
                                         [중요 규칙]\n\
                                         1. 반드시 위 목록에 실제로 적혀 있는 아티스트명과 곡명만 철자 그대로 사용해 추천·안내해라. 목록에 없는 곡은 절대 지어내지 마라.\n\
                                         2. 사용자가 이미 들었거나 겹치는 곡은 피하고, 어울리는 1~2곡을 원래의 편안한 디지털 룸메이트 해요체로 자연스럽게 제안해라.\n\
                                         3. 이번 응답에서는 `music_search`를 반드시 `null`로 둬라.)",
                                        clean_query,
                                        format_itunes_tracks(&tracks)
                                    )
                                }
                                Ok(_) => {
                                    format!(
                                        "(시스템: iTunes 카탈로그에서 '{}' 검색 결과가 0건이다. 절대 곡명을 지어내지 말고, iTunes에서 해당 곡/아티스트를 찾지 못했다고 솔직하고 편하게 답해라. 이번 응답에서는 `music_search`를 반드시 `null`로 둬라.)",
                                        clean_query
                                    )
                                }
                                Err(err) => {
                                    format!(
                                        "(시스템: iTunes 검색 중 일시적 오류({})가 발생했다. 기억으로 곡명을 지어내지 말고, 지금 음악 검색이 잠깐 안 돼서 정확한 곡명을 확인하기 어렵다고 솔직하게 답해라. 이번 응답에서는 `music_search`를 반드시 `null`로 둬라.)",
                                        err
                                    )
                                }
                            };

                            let mut grounded_messages = api_messages.clone();
                            grounded_messages.push(ChatCompletionMessage {
                                role: "assistant".to_string(),
                                content: format!("(iTunes 카탈로그 검색: {})", clean_query),
                            });
                            grounded_messages.push(ChatCompletionMessage {
                                role: "user".to_string(),
                                content: grounding_block,
                            });

                            let grounded_sampling = SamplingConfig {
                                temperature: sampling.temperature.min(0.6),
                                top_p: sampling.top_p,
                                min_p: sampling.min_p,
                            };
                            call_res = tokio::select! {
                                res = call_active_provider(
                                    &client,
                                    &cfg,
                                    &provider,
                                    &grounded_messages,
                                    grounded_sampling,
                                ) => res,
                                _ = wait_for_cancellation(request_gen) => {
                                    return cancelled_result(provider, alarm_task.is_some());
                                }
                            };
                        }
                    }
                }
            }
        }
    }

    if !is_request_active(request_gen) {
        return cancelled_result(provider, alarm_task.is_some());
    }

    let mut emotion: Option<String> = None;
    let reply: String;
    let mut new_alarm: Option<AlarmItem> = None;
    let mut cancel_alarm: Option<String> = None;
    let mut new_nickname: Option<String> = None;
    let mut next_quest: Option<String> = None;
    let mut is_error = false;

    match call_res {
        Ok(raw_text) => {
            if let Some(json_slice) = extract_json_object(&raw_text) {
                if let Ok(parsed) = serde_json::from_str::<RawAssistantResponse>(&json_slice) {
                    emotion = parsed.emotion;
                    reply = parsed.reply.unwrap_or_else(|| raw_text.clone());
                    if let Some(alm) = parsed.alarm {
                        if let (Some(t), Some(tk)) = (alm.time, alm.task) {
                            new_alarm = Some(AlarmItem { time: t, task: tk });
                        }
                    }
                    cancel_alarm = parsed.cancel_alarm;
                    new_nickname = parsed.new_nickname;
                    next_quest = parsed.next_quest;
                } else {
                    reply = raw_text;
                }
            } else {
                reply = raw_text;
            }
            apply_state_after_reply(&reply, next_quest.as_deref());
        }
        Err(err_msg) => {
            is_error = true;
            crate::storage::append_app_log("LLM", &format!("provider={} {}", provider, err_msg));
            if err_msg.contains("429") {
                emotion = Some("zipper_mouth_face".to_string());
                reply = "읍..! (오늘 할당량을 다 써서 입이 봉인됐어요. 상단에서 다른 엔진으로 바꾸거나 잠시 후 다시 말해줘요!)".to_string();
            } else if err_msg.contains("503") {
                emotion = Some("yawning_face".to_string());
                reply = "아 잠깐만요, 지금 서버 쪽에 과부하가 걸렸나 봐요. 조금 있다가 다시 말 걸어주세요.".to_string();
            } else if err_msg.contains("TimeoutError") {
                emotion = Some("woozy_face".to_string());
                reply = "응답 시간이 초과되었어요. 로컬 모델이 로딩 중이거나 생성이 길어졌을 수 있어요. 잠시 후 다시 말해 주세요.".to_string();
            } else if err_msg.contains("ConnectError")
                || err_msg.contains("error trying to connect")
            {
                emotion = Some("woozy_face".to_string());
                reply = "서버 연결에 실패했어요. 네트워크 상태나 설정창(⚙)의 엔드포인트를 확인해 주세요.".to_string();
            } else if err_msg.contains("API_KEY가 설정되어 있지 않습니다") {
                emotion = Some("woozy_face".to_string());
                reply = format!(
                    "머리가 잠깐 멍해졌어요.. ({} 상단 ⚙ 설정에서 키를 입력해 주세요!)",
                    err_msg
                );
            } else {
                emotion = Some("woozy_face".to_string());
                reply = format!("머리가 잠깐 멍해졌어요.. ({})", err_msg);
            }
        }
    }

    if !is_request_active(request_gen) {
        return cancelled_result(provider, alarm_task.is_some());
    }

    // Process new nickname if received
    if let Some(ref nick) = new_nickname {
        let clean = nick.trim();
        if !clean.is_empty() {
            let mut prof = load_profile();
            prof.nickname = clean.to_string();
            save_profile(&prof);
        }
    }

    // Process alarm cancellation if received
    if let Some(ref cancel_kw) = cancel_alarm {
        let alarms = load_alarms();
        if cancel_kw == "ALL" {
            save_alarms(&[]);
        } else {
            let filtered: Vec<AlarmItem> = alarms
                .into_iter()
                .filter(|a| !a.task.contains(cancel_kw.as_str()))
                .collect();
            save_alarms(&filtered);
        }
    }

    // Process new alarm addition if received
    if let Some(ref alm) = new_alarm {
        let mut alarms = load_alarms();
        alarms.push(alm.clone());
        save_alarms(&alarms);
    }

    // Run memo, rolling context summary & (optional) session webhook moment detection in background
    if !is_error && !is_idle && !is_greeting && alarm_task.is_none() && !recent_history.is_empty() {
        if let Some(u_msg) = last_user_msg {
            record_session_exchange(u_msg, &reply);
        }

        let webhook_target_configured = if cfg.webhook.transport == "postgres" {
            !crate::config::resolve_effective_webhook_db_url(&cfg)
                .trim()
                .is_empty()
        } else {
            !cfg.webhook.endpoint_url.trim().is_empty()
        };

        let pending_window = if cfg.webhook.enabled && webhook_target_configured {
            get_pending_session_window()
        } else {
            None
        };

        let mut mem_history = recent_history;
        mem_history.push(ChatCompletionMessage {
            role: "assistant".to_string(),
            content: reply.clone(),
        });
        let cfg_clone = cfg.clone();
        let prov_clone = provider.clone();
        tauri::async_runtime::spawn(async move {
            update_memo_in_background(cfg_clone, prov_clone, mem_history, app, pending_window)
                .await;
        });
    }

    LlmResult {
        emotion,
        reply,
        new_alarm,
        cancel_alarm,
        new_nickname,
        used_provider: provider,
        is_alarm_trigger: alarm_task.is_some(),
        is_error,
        searched_music,
        cancelled: false,
    }
}

async fn call_active_provider(
    client: &reqwest::Client,
    cfg: &AppConfig,
    provider: &str,
    messages: &[ChatCompletionMessage],
    sampling: SamplingConfig,
) -> Result<String, String> {
    match provider {
        "local" => call_local_llm(&cfg.local, messages, sampling).await,
        "openai" => call_openai(client, &cfg.openai, messages, sampling).await,
        "claude" => call_claude(client, &cfg.claude, messages).await,
        _ => call_cloud_gemini(client, &cfg.cloud, messages, sampling).await,
    }
}

fn parse_itunes_queries(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in raw.split([',', '/', '\n', ';']) {
        let clean = part.trim();
        if clean.is_empty() {
            continue;
        }
        let lower = clean.to_lowercase();
        if !out
            .iter()
            .any(|existing: &String| existing.to_lowercase() == lower)
        {
            out.push(clean.to_string());
        }
        if out.len() >= 2 {
            break;
        }
    }
    out
}

async fn fetch_itunes_for_term(
    client: &reqwest::Client,
    term: &str,
    country: &str,
    limit: usize,
) -> Result<Vec<ItunesTrack>, String> {
    let limit_str = limit.to_string();
    let resp = client
        .get("https://itunes.apple.com/search")
        .timeout(Duration::from_secs(8))
        .query(&[
            ("term", term),
            ("media", "music"),
            ("entity", "song"),
            ("country", country),
            ("limit", limit_str.as_str()),
        ])
        .send()
        .await
        .map_err(|e| format!("NetworkError: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("HTTPStatusError {}", resp.status().as_u16()));
    }

    let body_text = resp.text().await.map_err(|e| format!("ReadError: {}", e))?;
    let parsed: ItunesSearchResponse =
        serde_json::from_str(&body_text).map_err(|e| format!("ParseError: {}", e))?;
    Ok(parsed.results)
}

async fn search_itunes_tracks(
    client: &reqwest::Client,
    raw_query: &str,
) -> Result<Vec<ItunesTrack>, String> {
    let queries = parse_itunes_queries(raw_query);
    if queries.is_empty() {
        return Ok(Vec::new());
    }

    let mut combined: Vec<ItunesTrack> = Vec::new();
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut last_err: Option<String> = None;

    for q in queries {
        let mut tracks = match fetch_itunes_for_term(client, &q, "KR", 6).await {
            Ok(list) => list,
            Err(e) => {
                last_err = Some(e);
                continue;
            }
        };

        if tracks.is_empty() {
            if let Ok(us_tracks) = fetch_itunes_for_term(client, &q, "US", 6).await {
                tracks = us_tracks;
            }
        }

        for t in tracks {
            let artist = t.artist_name.as_deref().unwrap_or("").trim();
            let title = t.track_name.as_deref().unwrap_or("").trim();
            if artist.is_empty() || title.is_empty() {
                continue;
            }
            let key = (artist.to_lowercase(), title.to_lowercase());
            if !seen.contains(&key) {
                seen.push(key);
                combined.push(t);
            }
            if combined.len() >= 10 {
                return Ok(combined);
            }
        }
    }

    if combined.is_empty() {
        if let Some(err) = last_err {
            return Err(err);
        }
    }
    Ok(combined)
}

fn format_itunes_tracks(tracks: &[ItunesTrack]) -> String {
    tracks
        .iter()
        .filter_map(|t| {
            let artist = t.artist_name.as_deref()?.trim();
            let title = t.track_name.as_deref()?.trim();
            if artist.is_empty() || title.is_empty() {
                return None;
            }
            let mut meta = Vec::new();
            if let Some(album) = t.collection_name.as_deref().map(str::trim) {
                if !album.is_empty() {
                    meta.push(format!("앨범: {}", album));
                }
            }
            if let Some(rel) = t.release_date.as_deref() {
                if rel.len() >= 4 {
                    meta.push(rel[..4].to_string());
                }
            }
            if let Some(genre) = t.primary_genre_name.as_deref().map(str::trim) {
                if !genre.is_empty() {
                    meta.push(genre.to_string());
                }
            }
            if meta.is_empty() {
                Some(format!("- {} - '{}'", artist, title))
            } else {
                Some(format!("- {} - '{}' ({})", artist, title, meta.join(", ")))
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn is_transient_error_reply(role: &str, content: &str) -> bool {
    if role != "assistant" {
        return false;
    }
    let c = content.trim();
    c.starts_with("머리가 잠깐 멍해졌어요..")
        || c.starts_with("읍..! (오늘 할당량을")
        || c.starts_with("아 잠깐만요, 지금 서버 쪽에 과부하가")
        || c.starts_with("응답 시간이 초과되었어요.")
        || c.starts_with("서버 연결에 실패했어요.")
        || c.starts_with("로컬 LLM 서버(localhost)")
}

fn build_normalized_history(
    history: &[ChatMessage],
    max_turns: usize,
    max_chars: usize,
) -> Vec<ChatCompletionMessage> {
    let mut grouped: Vec<(String, Vec<String>)> = Vec::new();

    for m in history {
        let content = m.content.trim();
        if content.is_empty() || is_transient_error_reply(&m.role, content) {
            continue;
        }
        let role = if m.role == "assistant" {
            "assistant"
        } else {
            "user"
        };

        if let Some((last_role, chunks)) = grouped.last_mut() {
            if last_role == role {
                if chunks.last().map(|s| s.as_str()) != Some(content) {
                    chunks.push(content.to_string());
                }
                continue;
            }
        }
        grouped.push((role.to_string(), vec![content.to_string()]));
    }

    let merged: Vec<ChatCompletionMessage> = grouped
        .into_iter()
        .map(|(role, chunks)| {
            // 앱 재시작 등으로 사용자 응답 없이 assistant 인사가 연속 쌓인 경우 최근 2개만 유지해 맥락 점유 방지
            let content = if role == "assistant" && chunks.len() > 2 {
                chunks[chunks.len() - 2..].join("\n")
            } else {
                chunks.join("\n")
            };
            ChatCompletionMessage { role, content }
        })
        .collect();

    if merged.is_empty() {
        return Vec::new();
    }

    let mut start_idx = merged.len().saturating_sub(max_turns);
    let min_keep = 10usize.min(merged.len());
    let mut char_sum = 0usize;
    let mut kept = 0usize;
    let mut budget_start = merged.len();

    for i in (start_idx..merged.len()).rev() {
        let len = merged[i].content.chars().count();
        if kept >= min_keep && char_sum + len > max_chars {
            break;
        }
        char_sum += len;
        kept += 1;
        budget_start = i;
    }

    start_idx = budget_start;
    // 슬라이스 시작이 assistant라면 바로 앞 user 메시지까지 포함해 (user, assistant) 쌍을 유지
    if start_idx > 0 && merged[start_idx].role == "assistant" {
        start_idx -= 1;
    }

    merged[start_idx..].to_vec()
}

fn push_synthetic_user_prompt(msgs: &mut Vec<ChatCompletionMessage>, prompt: String) {
    if let Some(last) = msgs.last_mut() {
        if last.role == "user" {
            last.content = format!("{}\n\n{}", last.content, prompt);
            return;
        }
    }
    msgs.push(ChatCompletionMessage {
        role: "user".to_string(),
        content: prompt,
    });
}

fn merge_system_into_first_user(messages: &[ChatCompletionMessage]) -> Vec<ChatCompletionMessage> {
    let mut sys_parts = Vec::new();
    let mut rest = Vec::new();

    for m in messages {
        if m.role == "system" {
            sys_parts.push(m.content.as_str());
        } else {
            rest.push(m.clone());
        }
    }

    if sys_parts.is_empty() {
        return rest;
    }
    let sys_text = sys_parts.join("\n\n");

    if let Some(first) = rest.first_mut() {
        if first.role == "user" {
            first.content = format!("{}\n\n[사용자 말]\n{}", sys_text, first.content);
            return rest;
        }
    }

    let mut fallback = vec![ChatCompletionMessage {
        role: "user".to_string(),
        content: format!(
            "{}\n\n(아래 직전 대화 흐름을 자연스럽게 이어가라.)",
            sys_text
        ),
    }];
    fallback.extend(rest);
    fallback
}

fn extract_json_object(s: &str) -> Option<String> {
    if let Some(start) = s.find('{') {
        if let Some(end) = s.rfind('}') {
            if end >= start {
                return Some(s[start..=end].to_string());
            }
        }
    }
    None
}

fn extract_json_array(s: &str) -> Option<String> {
    if let Some(start) = s.find('[') {
        if let Some(end) = s.rfind(']') {
            if end >= start {
                return Some(s[start..=end].to_string());
            }
        }
    }
    None
}

fn build_local_payload(
    model: &str,
    messages: &[ChatCompletionMessage],
    sampling: SamplingConfig,
    include_min_p: bool,
) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert("model".to_string(), serde_json::json!(model));
    map.insert("messages".to_string(), serde_json::json!(messages));
    map.insert(
        "temperature".to_string(),
        serde_json::json!(sampling.temperature),
    );
    map.insert("top_p".to_string(), serde_json::json!(sampling.top_p));
    if include_min_p && sampling.min_p > 0.0 {
        map.insert("min_p".to_string(), serde_json::json!(sampling.min_p));
    }
    map.insert("max_tokens".to_string(), serde_json::json!(LOCAL_MAX_TOKENS));
    serde_json::Value::Object(map)
}

fn format_reqwest_error(e: reqwest::Error) -> String {
    if e.is_timeout() {
        format!("TimeoutError: {}", e)
    } else if e.is_connect() {
        format!("ConnectError: {}", e)
    } else {
        format!("RequestError: {}", e)
    }
}

fn build_local_http_client(timeout_secs: u64) -> reqwest::Client {
    reqwest::Client::builder()
        .http1_only()
        .no_proxy()
        .pool_max_idle_per_host(0)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent("d-tok/0.1")
        .build()
        .unwrap_or_default()
}

fn build_local_request(
    client: &reqwest::Client,
    local_cfg: &LocalConfig,
    payload: &serde_json::Value,
) -> reqwest::RequestBuilder {
    let mut req = client
        .post(&local_cfg.api_url)
        .header("Connection", "close")
        .json(payload);
    let key = local_cfg.api_key.trim();
    if !key.is_empty() {
        req = req.header("Authorization", format!("Bearer {}", key));
    }
    req
}

async fn call_local_llm(
    local_cfg: &LocalConfig,
    messages: &[ChatCompletionMessage],
    sampling: SamplingConfig,
) -> Result<String, String> {
    let mut resolved_cfg = local_cfg.clone();
    resolved_cfg.api_key = get_local_api_key(Some(local_cfg));

    let client = build_local_http_client(300);
    let payload = build_local_payload(&resolved_cfg.model, messages, sampling, true);

    let mut resp = build_local_request(&client, &resolved_cfg, &payload)
        .send()
        .await
        .map_err(format_reqwest_error)?;

    // 일부 로컬 서버가 min_p 파라미터를 지원하지 않아 400/422를 반환하면 응답 본문을 비운 뒤 min_p 제외 재시도
    if matches!(resp.status().as_u16(), 400 | 422) && sampling.min_p > 0.0 {
        let _ = resp.bytes().await;
        let retry_payload = build_local_payload(&resolved_cfg.model, messages, sampling, false);
        resp = build_local_request(&client, &resolved_cfg, &retry_payload)
            .send()
            .await
            .map_err(format_reqwest_error)?;
    }

    // 일부 구형 로컬 Jinja 템플릿이 system role을 거부(400/422)할 때 응답 본문을 비운 뒤 첫 user 메시지로 병합해 1회 재시도
    if matches!(resp.status().as_u16(), 400 | 422) && messages.iter().any(|m| m.role == "system") {
        let _ = resp.bytes().await;
        let fallback_msgs = merge_system_into_first_user(messages);
        let fallback_payload =
            build_local_payload(&resolved_cfg.model, &fallback_msgs, sampling, false);
        resp = build_local_request(&client, &resolved_cfg, &fallback_payload)
            .send()
            .await
            .map_err(format_reqwest_error)?;
    }

    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        let err_body = resp.text().await.unwrap_or_default();
        let short_body: String = err_body.trim().chars().take(240).collect();
        if short_body.is_empty() {
            return Err(format!("HTTPStatusError {}", code));
        }
        return Err(format!("HTTPStatusError {}: {}", code, short_body));
    }

    let body_text = resp.text().await.map_err(format_reqwest_error)?;
    let body: ChatCompletionResponse = serde_json::from_str(&body_text).map_err(|e| {
        let short: String = body_text.trim().chars().take(200).collect();
        if short.is_empty() {
            format!("ParseError: {}", e)
        } else {
            format!("ParseError: {} ({})", e, short)
        }
    })?;

    extract_completion_text(body, "로컬 모델")
}

fn get_friend_reply_json_schema() -> serde_json::Value {
    serde_json::json!({
        "type": "json_schema",
        "json_schema": {
            "name": "friend_reply",
            "strict": true,
            "schema": {
                "type": "object",
                "properties": {
                    "emotion": { "type": "string" },
                    "reply": { "type": "string" },
                    "alarm": {
                        "anyOf": [
                            {
                                "type": "object",
                                "properties": {
                                    "time": { "type": "string" },
                                    "task": { "type": "string" }
                                },
                                "required": ["time", "task"],
                                "additionalProperties": false
                            },
                            { "type": "null" }
                        ]
                    },
                    "cancel_alarm": { "anyOf": [{ "type": "string" }, { "type": "null" }] },
                    "new_nickname": { "anyOf": [{ "type": "string" }, { "type": "null" }] },
                    "next_quest": { "anyOf": [{ "type": "string" }, { "type": "null" }] },
                    "music_search": { "anyOf": [{ "type": "string" }, { "type": "null" }] }
                },
                "required": ["emotion", "reply", "alarm", "cancel_alarm", "new_nickname", "next_quest", "music_search"],
                "additionalProperties": false
            }
        }
    })
}

async fn call_openai(
    client: &reqwest::Client,
    openai_cfg: &OpenAiConfig,
    messages: &[ChatCompletionMessage],
    sampling: SamplingConfig,
) -> Result<String, String> {
    let api_key = get_openai_api_key(Some(openai_cfg));
    if api_key.is_empty() {
        return Err("OPENAI_API_KEY가 설정되어 있지 않습니다.".to_string());
    }

    let payload = serde_json::json!({
        "model": openai_cfg.model,
        "messages": messages,
        "temperature": sampling.temperature,
        "top_p": sampling.top_p,
        "max_tokens": 1024,
        "response_format": get_friend_reply_json_schema(),
    });

    let resp = client
        .post(&openai_cfg.api_url)
        .header("Authorization", format!("Bearer {}", api_key))
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("ConnectError: {}", e))?;

    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        let err_body = resp.text().await.unwrap_or_default();
        return Err(format!("HTTPStatusError {}: {}", code, err_body));
    }

    let body: ChatCompletionResponse = resp
        .json()
        .await
        .map_err(|e| format!("ParseError: {}", e))?;

    extract_completion_text(body, "OpenAI")
}

fn build_claude_payload(
    model: &str,
    claude_messages: &[serde_json::Value],
    system_prompt: &str,
) -> serde_json::Value {
    let mut payload_map = serde_json::Map::new();
    payload_map.insert("model".to_string(), serde_json::json!(model));
    payload_map.insert("messages".to_string(), serde_json::json!(claude_messages));
    payload_map.insert("max_tokens".to_string(), serde_json::json!(1024));
    if !system_prompt.is_empty() {
        payload_map.insert("system".to_string(), serde_json::json!(system_prompt));
    }
    serde_json::Value::Object(payload_map)
}

async fn call_claude(
    client: &reqwest::Client,
    claude_cfg: &ClaudeConfig,
    messages: &[ChatCompletionMessage],
) -> Result<String, String> {
    let api_key = get_anthropic_api_key(Some(claude_cfg));
    if api_key.is_empty() {
        return Err("ANTHROPIC_API_KEY가 설정되어 있지 않습니다.".to_string());
    }

    let mut system_prompt = String::new();
    let mut claude_messages: Vec<serde_json::Value> = Vec::new();

    for m in messages {
        if m.role == "system" {
            if !system_prompt.is_empty() {
                system_prompt.push_str("\n\n");
            }
            system_prompt.push_str(&m.content);
        } else {
            let role = if m.role == "assistant" {
                "assistant"
            } else {
                "user"
            };
            claude_messages.push(serde_json::json!({
                "role": role,
                "content": m.content
            }));
        }
    }

    if claude_messages.is_empty() {
        claude_messages.push(serde_json::json!({
            "role": "user",
            "content": "안녕! 첫인사를 건네줘."
        }));
    } else if claude_messages[0]["role"] == "assistant" {
        claude_messages.insert(
            0,
            serde_json::json!({
                "role": "user",
                "content": "대화를 시작하자."
            }),
        );
    }

    let payload = build_claude_payload(&claude_cfg.model, &claude_messages, &system_prompt);

    let resp = client
        .post(&claude_cfg.api_url)
        .header("x-api-key", &api_key)
        .header("anthropic-version", "2023-06-01")
        .header("content-type", "application/json")
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("ConnectError: {}", e))?;

    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        let err_body = resp.text().await.unwrap_or_default();
        return Err(format!("HTTPStatusError {}: {}", code, err_body));
    }

    let body: ClaudeResponse = resp
        .json()
        .await
        .map_err(|e| format!("ParseError: {}", e))?;

    let mut combined = String::new();
    for block in body.content {
        if block.block_type == "text" {
            if let Some(t) = block.text {
                combined.push_str(&t);
            }
        }
    }

    let trimmed = combined.trim().to_string();
    if trimmed.is_empty() {
        Err("Claude 응답 본문이 비어 있습니다.".to_string())
    } else {
        Ok(trimmed)
    }
}

async fn call_cloud_gemini(
    client: &reqwest::Client,
    cloud_cfg: &CloudConfig,
    messages: &[ChatCompletionMessage],
    sampling: SamplingConfig,
) -> Result<String, String> {
    let api_key = get_gemini_api_key();
    if api_key.is_empty() {
        return Err("GEMINI_API_KEY가 설정되어 있지 않습니다.".to_string());
    }

    let retry_targets = [
        (&cloud_cfg.primary_model, 1.0f32),
        (&cloud_cfg.primary_model, 2.0f32),
        (&cloud_cfg.fallback_model, 0.0f32),
    ];

    let json_schema = get_friend_reply_json_schema();
    let mut last_err = String::new();

    for (target_model, wait_sec) in retry_targets {
        let payload = serde_json::json!({
            "model": target_model,
            "messages": messages,
            "temperature": sampling.temperature,
            "top_p": sampling.top_p,
            "max_tokens": 1024,
            "response_format": json_schema,
        });

        let resp_result = client
            .post(&cloud_cfg.api_url)
            .header("Authorization", format!("Bearer {}", api_key))
            .json(&payload)
            .send()
            .await;

        match resp_result {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    if let Ok(body) = resp.json::<ChatCompletionResponse>().await {
                        if let Ok(text) = extract_completion_text(body, "Cloud") {
                            return Ok(text);
                        }
                    }
                } else {
                    let code = status.as_u16();
                    last_err = format!("HTTPStatusError {}", code);
                    if (code == 500 || code == 503) && wait_sec > 0.0 {
                        tokio::time::sleep(Duration::from_secs_f32(wait_sec)).await;
                        continue;
                    }
                    return Err(last_err);
                }
            }
            Err(e) => {
                last_err = format!("NetworkError: {}", e);
                if wait_sec > 0.0 {
                    tokio::time::sleep(Duration::from_secs_f32(wait_sec)).await;
                    continue;
                }
            }
        }
    }

    Err(if last_err.is_empty() {
        "Cloud 응답 본문이 비어 있습니다.".to_string()
    } else {
        last_err
    })
}

#[derive(Debug, Deserialize)]
struct MemoAction {
    action: Option<String>,
    fact: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawWebhookMoment {
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    abstract_summary: Option<String>,
    #[serde(default)]
    turn_count: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct BackgroundMemoryUpdate {
    #[serde(default)]
    memo_actions: Vec<MemoAction>,
    #[serde(default)]
    context_summary: Option<String>,
    #[serde(default)]
    webhook_moment: Option<RawWebhookMoment>,
}

async fn update_memo_in_background(
    cfg: crate::config::AppConfig,
    provider: String,
    history: Vec<ChatCompletionMessage>,
    app: Option<AppHandle>,
    pending_window: Option<PendingSessionWindow>,
) {
    let mut items = load_memo_items();
    let existing_ctx = load_conversation_context();
    let slice_start = history.len().saturating_sub(8);
    let recent_chat: String = history[slice_start..]
        .iter()
        .map(|m| {
            let sender = if m.role == "user" { "사용자" } else { "나" };
            format!("{}: {}", sender, m.content)
        })
        .collect::<Vec<_>>()
        .join("\n");

    let current_json = serde_json::to_string_pretty(&items).unwrap_or_else(|_| "[]".to_string());
    let prev_summary = if existing_ctx.summary.trim().is_empty() {
        "(아직 없음)"
    } else {
        existing_ctx.summary.trim()
    };

    let (json_shape, webhook_block) = match pending_window.as_ref() {
        Some(win) => (
            r#"{"memo_actions": [...], "context_summary": "...", "webhook_moment": null 또는 {...}}"#,
            format!(
                "\n\n{}",
                build_webhook_detection_prompt_block(win, &cfg.webhook.tone_prompt)
            ),
        ),
        None => (
            r#"{"memo_actions": [...], "context_summary": "..."}"#,
            String::new(),
        ),
    };

    let update_prompt = format!(
        "현재 기억 목록, 직전 대화 흐름 요약, 방금 나눈 대화를 비교해서 아래 형식의 순수 JSON 객체 하나만 반환해라.\n\
         {}\n\n\
         [1. memo_actions 규칙 (장기 성향·취향·습관)]\n\
         - 새로운 성향·취향·습관이 보이면 {{\"action\": \"add\", \"fact\": \"...\"}} (반드시 \"~인 것 같음\", \"~하는 편일지도 모름\" 형태).\n\
         - 일회성 알람·타이머 요청은 기록하지 마라.\n\
         - 기존 항목과 관련된 이야기가 또 나오면 {{\"action\": \"reinforce\", \"fact\": \"기존 원문\"}}.\n\
         - 사용자가 기존 추측을 직접 인정하면 {{\"action\": \"confirm\", \"fact\": \"기존 원문\"}}.\n\
         - 사용자가 부정한 항목은 즉시 {{\"action\": \"delete\", \"fact\": \"기존 원문\"}}.\n\
         - 변경 없으면 빈 배열 `[]`.\n\n\
         [2. context_summary 규칙 (단기/중기 진행 맥락 요약)]\n\
         - 현재 진행 중인 작업, 방금 나눈 구체적 화제, 합의/결정 사항, 사용자가 알려준 현재 상황(예: 특정 도구나 작업 상태)을 3~6줄 개조식(`- ...`)으로 간결하게 최신화해라.\n\
         - 기존 요약 중 여전히 유효한 맥락은 유지하고, 방금 대화에서 새 사실이 나왔으면 반영하며, 완전히 끝난 오래된 잡담만 정리해라.\n\
         - 총 400자 이내로 핵심만 명확하게 유지해라.{}\n\n\
         [현재 장기 기억 목록]\n\
         {}\n\n\
         [기존 대화 흐름 요약]\n\
         {}\n\n\
         [방금 나눈 대화]\n\
         {}",
        json_shape, webhook_block, current_json, prev_summary, recent_chat
    );

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_default();

    let mut res_text: Option<String> = None;

    match provider.as_str() {
        "local" => {
            let mut resolved_local = cfg.local.clone();
            resolved_local.api_key = get_local_api_key(Some(&cfg.local));
            let local_client = build_local_http_client(180);
            let payload = serde_json::json!({
                "model": resolved_local.model,
                "messages": [{ "role": "user", "content": update_prompt }],
                "temperature": 0.3,
                "max_tokens": LOCAL_MAX_TOKENS,
            });
            if let Ok(resp) = build_local_request(&local_client, &resolved_local, &payload)
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(body) = resp.json::<ChatCompletionResponse>().await {
                        res_text = extract_completion_content_opt(body);
                    }
                } else {
                    let _ = resp.bytes().await;
                }
            }
        }
        "openai" => {
            let api_key = get_openai_api_key(Some(&cfg.openai));
            if !api_key.is_empty() {
                let payload = serde_json::json!({
                    "model": cfg.openai.model,
                    "messages": [{ "role": "user", "content": update_prompt }],
                    "temperature": 0.3,
                    "max_tokens": 1024,
                });
                if let Ok(resp) = client
                    .post(&cfg.openai.api_url)
                    .header("Authorization", format!("Bearer {}", api_key))
                    .json(&payload)
                    .send()
                    .await
                {
                    if let Ok(body) = resp.json::<ChatCompletionResponse>().await {
                        res_text = extract_completion_content_opt(body);
                    }
                }
            }
        }
        "claude" => {
            let api_key = get_anthropic_api_key(Some(&cfg.claude));
            if !api_key.is_empty() {
                let payload = build_claude_payload(
                    &cfg.claude.model,
                    &[serde_json::json!({ "role": "user", "content": update_prompt })],
                    "",
                );
                if let Ok(resp) = client
                    .post(&cfg.claude.api_url)
                    .header("x-api-key", &api_key)
                    .header("anthropic-version", "2023-06-01")
                    .json(&payload)
                    .send()
                    .await
                {
                    if let Ok(body) = resp.json::<ClaudeResponse>().await {
                        let combined: String = body
                            .content
                            .into_iter()
                            .filter(|b| b.block_type == "text")
                            .filter_map(|b| b.text)
                            .collect();
                        if !combined.is_empty() {
                            res_text = Some(combined);
                        }
                    }
                }
            }
        }
        _ => {
            let api_key = get_gemini_api_key();
            if !api_key.is_empty() {
                let payload = serde_json::json!({
                    "model": cfg.cloud.primary_model,
                    "messages": [{ "role": "user", "content": update_prompt }],
                    "temperature": 0.3,
                    "max_tokens": 1024,
                });
                if let Ok(resp) = client
                    .post(&cfg.cloud.api_url)
                    .header("Authorization", format!("Bearer {}", api_key))
                    .json(&payload)
                    .send()
                    .await
                {
                    if let Ok(body) = resp.json::<ChatCompletionResponse>().await {
                        res_text = extract_completion_content_opt(body);
                    }
                }
            }
        }
    }

    if let Some(raw) = res_text {
        let mut parsed_actions: Vec<MemoAction> = Vec::new();
        let mut parsed_summary: Option<String> = None;
        let mut parsed_moment: Option<RawWebhookMoment> = None;

        if let Some(json_obj) = extract_json_object(&raw) {
            if let Ok(update) = serde_json::from_str::<BackgroundMemoryUpdate>(&json_obj) {
                parsed_actions = update.memo_actions;
                parsed_summary = update.context_summary;
                parsed_moment = update.webhook_moment;
            }
        }
        if parsed_actions.is_empty() && parsed_summary.is_none() && parsed_moment.is_none() {
            if let Some(json_arr) = extract_json_array(&raw) {
                if let Ok(actions) = serde_json::from_str::<Vec<MemoAction>>(&json_arr) {
                    parsed_actions = actions;
                }
            }
        }

        if let (Some(app_handle), Some(win), Some(moment)) = (app, pending_window, parsed_moment) {
            if let Some(reason) = moment.reason.as_deref() {
                let category = moment.category.as_deref().unwrap_or("thought");
                let speaker_nick = load_profile().nickname;
                let active_model = resolve_active_model(&cfg, &provider);
                if let Some(candidate) = build_candidate_event(
                    &win,
                    category,
                    reason,
                    moment.abstract_summary.as_deref(),
                    moment.turn_count,
                    &cfg.webhook.visibility,
                    &speaker_nick,
                    &provider,
                    &active_model,
                    &cfg.webhook.tone_prompt,
                ) {
                    mark_proposed_up_to(win.end_idx);
                    let _ = app_handle.emit("dtok://webhook-candidate", candidate);
                }
            }
        }

        if let Some(summary) = parsed_summary {
            let clean = summary.trim();
            if !clean.is_empty() {
                save_conversation_context(clean);
            }
        }

        if !parsed_actions.is_empty() {
            let now_str = Local::now().format("%Y-%m-%d %H:%M").to_string();

            for act in parsed_actions {
                let kind = match act.action {
                    Some(k) => k,
                    None => continue,
                };
                let fact = match act.fact {
                    Some(f) => f.trim().to_string(),
                    None => continue,
                };
                if fact.is_empty() {
                    continue;
                }

                match kind.as_str() {
                    "add" => {
                        if !items
                            .iter()
                            .any(|it| it.fact.contains(&fact) || fact.contains(&it.fact))
                        {
                            items.push(MemoItem {
                                fact,
                                score: 3.0,
                                confirmed: false,
                                last_seen: now_str.clone(),
                                last_decayed: now_str.clone(),
                            });
                        }
                    }
                    "reinforce" => {
                        for it in &mut items {
                            if it.fact.contains(&fact) || fact.contains(&it.fact) {
                                it.score = (it.score + 2.0).min(10.0);
                                it.last_seen = now_str.clone();
                                it.last_decayed = now_str.clone();
                            }
                        }
                    }
                    "confirm" => {
                        for it in &mut items {
                            if it.fact.contains(&fact) || fact.contains(&it.fact) {
                                it.confirmed = true;
                                it.score = it.score.max(8.0);
                                it.last_seen = now_str.clone();
                                it.last_decayed = now_str.clone();
                            }
                        }
                    }
                    "delete" => {
                        items.retain(|it| !it.fact.contains(&fact) && !fact.contains(&it.fact));
                    }
                    _ => {}
                }
            }
            save_memo_items(items);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(role: &str, content: &str) -> ChatMessage {
        ChatMessage {
            role: role.to_string(),
            content: content.to_string(),
            timestamp: "2026-12-17 10:00".to_string(),
            emotion: None,
        }
    }

    #[test]
    fn test_normalized_history_filters_errors_dedups_and_merges() {
        let raw = vec![
            msg("user", "안녕"),
            msg(
                "assistant",
                "머리가 잠깐 멍해졌어요.. (HTTPStatusError 400)",
            ),
            msg("user", "안녕"),
            msg("user", "아이콘 바꾸는 중이야"),
            msg("assistant", "인사1"),
            msg("assistant", "인사2"),
            msg("assistant", "인사3"),
            msg("assistant", "인사4"),
            msg("user", "이번엔 웃는 얼굴로"),
            msg("user", "이번엔 웃는 얼굴로"),
        ];

        let normalized = build_normalized_history(&raw, 60, 24_000);
        assert_eq!(normalized.len(), 3);
        assert_eq!(normalized[0].role, "user");
        assert_eq!(normalized[0].content, "안녕\n아이콘 바꾸는 중이야");
        assert_eq!(normalized[1].role, "assistant");
        assert_eq!(normalized[1].content, "인사3\n인사4");
        assert_eq!(normalized[2].role, "user");
        assert_eq!(normalized[2].content, "이번엔 웃는 얼굴로");
    }

    #[test]
    fn test_normalized_history_aligns_slice_to_user_turn() {
        let mut raw = Vec::new();
        for i in 0..30 {
            raw.push(msg("user", &format!("질문 {}", i)));
            raw.push(msg("assistant", &format!("답변 {}", i)));
        }
        raw.push(msg("user", "마지막 질문"));

        let normalized = build_normalized_history(&raw, 10, 24_000);
        assert_eq!(normalized.first().unwrap().role, "user");
        assert_eq!(normalized.last().unwrap().content, "마지막 질문");
    }

    #[test]
    fn test_push_synthetic_user_prompt_merges_when_last_is_user() {
        let mut msgs = vec![ChatCompletionMessage {
            role: "user".to_string(),
            content: "기존 질문".to_string(),
        }];
        push_synthetic_user_prompt(&mut msgs, "(시스템: 인사)".to_string());
        assert_eq!(msgs.len(), 1);
        assert!(msgs[0].content.contains("기존 질문"));
        assert!(msgs[0].content.contains("(시스템: 인사)"));
    }

    #[test]
    fn test_merge_system_into_first_user_fallback() {
        let msgs = vec![
            ChatCompletionMessage {
                role: "system".to_string(),
                content: "SYS".to_string(),
            },
            ChatCompletionMessage {
                role: "user".to_string(),
                content: "HELLO".to_string(),
            },
        ];
        let merged = merge_system_into_first_user(&msgs);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].role, "user");
        assert!(merged[0].content.contains("SYS"));
        assert!(merged[0].content.contains("HELLO"));
    }

    #[test]
    fn test_parse_itunes_queries_and_format() {
        let queries = parse_itunes_queries("Colde, jeebanoff, extra");
        assert_eq!(queries, vec!["Colde".to_string(), "jeebanoff".to_string()]);

        let tracks = vec![ItunesTrack {
            artist_name: Some("jeebanoff".to_string()),
            track_name: Some("Timid".to_string()),
            collection_name: Some("GOOD THING.".to_string()),
            release_date: Some("2018-04-27T12:00:00Z".to_string()),
            primary_genre_name: Some("R&B/Soul".to_string()),
        }];
        let formatted = format_itunes_tracks(&tracks);
        assert_eq!(
            formatted,
            "- jeebanoff - 'Timid' (앨범: GOOD THING., 2018, R&B/Soul)"
        );
    }

    #[test]
    fn test_build_claude_payload_omits_sampling_params() {
        let messages = vec![serde_json::json!({
            "role": "user",
            "content": "안녕"
        })];
        let payload = build_claude_payload("claude-opus-4-7", &messages, "시스템 프롬프트");
        assert_eq!(payload["model"], "claude-opus-4-7");
        assert_eq!(payload["max_tokens"], 1024);
        assert_eq!(payload["system"], "시스템 프롬프트");
        assert_eq!(payload["messages"], serde_json::json!(messages));
        assert!(payload.get("temperature").is_none());
        assert!(payload.get("top_p").is_none());

        let payload_no_sys = build_claude_payload("claude-opus-4-7", &messages, "");
        assert!(payload_no_sys.get("system").is_none());
        assert!(payload_no_sys.get("temperature").is_none());
        assert!(payload_no_sys.get("top_p").is_none());
    }

    #[test]
    fn test_build_local_request_sets_connection_close_and_optional_auth() {
        let client = build_local_http_client(300);
        let payload = serde_json::json!({ "model": "test", "messages": [] });

        let cfg_with_key = LocalConfig {
            api_url: "http://127.0.0.1:8080/v1/chat/completions".to_string(),
            model: "test".to_string(),
            api_key: "secret".to_string(),
            preset: "mlx".to_string(),
            custom_presets: Vec::new(),
        };
        let req = build_local_request(&client, &cfg_with_key, &payload)
            .build()
            .unwrap();
        assert_eq!(req.headers().get("connection").unwrap(), "close");
        assert_eq!(req.headers().get("authorization").unwrap(), "Bearer secret");

        let cfg_empty_key = LocalConfig {
            api_key: "   ".to_string(),
            ..cfg_with_key
        };
        let req_no_auth = build_local_request(&client, &cfg_empty_key, &payload)
            .build()
            .unwrap();
        assert_eq!(req_no_auth.headers().get("connection").unwrap(), "close");
        assert!(req_no_auth.headers().get("authorization").is_none());
    }

    #[test]
    fn test_request_generation_cancellation() {
        let g1 = begin_request();
        assert!(is_request_active(g1));

        let g2 = begin_request();
        assert!(!is_request_active(g1));
        assert!(is_request_active(g2));

        let g3 = cancel_active_request();
        assert!(!is_request_active(g2));
        assert!(is_request_active(g3));

        let cancelled = cancelled_result("local".to_string(), false);
        assert!(cancelled.cancelled);
        assert!(!cancelled.is_error);
        assert!(cancelled.reply.is_empty());
    }

    #[test]
    fn test_build_local_payload_uses_expanded_max_tokens() {
        let msgs = vec![ChatCompletionMessage {
            role: "user".to_string(),
            content: "안녕".to_string(),
        }];
        let sampling = SamplingConfig {
            temperature: 0.7,
            top_p: 0.9,
            min_p: 0.05,
        };
        let payload = build_local_payload("gemma-4", &msgs, sampling, true);
        assert_eq!(payload["max_tokens"], LOCAL_MAX_TOKENS);
        assert_eq!(payload["max_tokens"], 4096);
    }

    #[test]
    fn test_extract_completion_text_handles_reasoning_and_null_content() {
        let ok_body: ChatCompletionResponse = serde_json::from_str(
            r#"{"choices":[{"message":{"content":"  {\"reply\":\"안녕\"}  "},"finish_reason":"stop"}]}"#,
        )
        .unwrap();
        assert_eq!(
            extract_completion_text(ok_body, "로컬 모델").unwrap(),
            r#"{"reply":"안녕"}"#
        );

        let truncated_reasoning: ChatCompletionResponse = serde_json::from_str(
            r#"{"choices":[{"message":{"content":null,"reasoning":"thinking..."},"finish_reason":"length"}]}"#,
        )
        .unwrap();
        let err = extract_completion_text(truncated_reasoning, "로컬 모델").unwrap_err();
        assert!(err.contains("추론(reasoning)"));
        assert!(err.contains("잘렸습니다"));

        let reasoning_only: ChatCompletionResponse = serde_json::from_str(
            r#"{"choices":[{"message":{"reasoning_content":"still thinking"},"finish_reason":"stop"}]}"#,
        )
        .unwrap();
        let err = extract_completion_text(reasoning_only, "로컬 모델").unwrap_err();
        assert!(err.contains("추론(reasoning)"));

        let empty_filtered: ChatCompletionResponse = serde_json::from_str(
            r#"{"choices":[{"message":{"content":"   "},"finish_reason":"content_filter"}]}"#,
        )
        .unwrap();
        let err = extract_completion_text(empty_filtered, "로컬 모델").unwrap_err();
        assert!(err.contains("content_filter"));

        let no_choices: ChatCompletionResponse =
            serde_json::from_str(r#"{"choices":[]}"#).unwrap();
        let err = extract_completion_text(no_choices, "로컬 모델").unwrap_err();
        assert!(err.contains("비어 있습니다"));
    }

    #[test]
    fn test_static_system_prompt_excludes_dynamic_context_and_is_stable() {
        let p1 = build_static_system_prompt("루아", "grinning_face, thinking_face");
        let p2 = build_static_system_prompt("루아", "grinning_face, thinking_face");
        assert_eq!(p1, p2);
        assert!(!p1.contains("현재 시각"));
        assert!(!p1.contains("지루함 지수"));
        assert!(!p1.contains("호기심 지수"));
        assert!(p1.contains("grinning_face, thinking_face"));
    }

    #[test]
    fn test_append_turn_context_keeps_system_untouched_and_wraps_tail() {
        let mut msgs = vec![
            ChatCompletionMessage {
                role: "system".to_string(),
                content: "STATIC".to_string(),
            },
            ChatCompletionMessage {
                role: "user".to_string(),
                content: "안녕".to_string(),
            },
        ];
        append_turn_context(&mut msgs, "[메모]\n- 커피 좋아함");
        assert_eq!(msgs[0].content, "STATIC");
        assert_eq!(msgs.len(), 2);
        assert!(msgs[1].content.starts_with("안녕\n\n<참고>\n"));
        assert!(msgs[1].content.contains("[메모]\n- 커피 좋아함"));
        assert!(msgs[1].content.ends_with("</참고>"));
    }

    #[test]
    fn test_time_and_alarm_detection_and_history_budgets() {
        assert!(!is_time_or_alarm_related("느럽"));
        assert!(is_time_or_alarm_related("5분 뒤에 알람 맞춰줘"));
        assert!(is_time_or_alarm_related("지금 몇 시야?"));
        assert!(is_alarm_related("알람 취소해줘"));
        assert!(!is_alarm_related("지금 몇 시야?"));

        let (local_turns, local_chars) = history_budget_for_turn("local", false, false);
        let (cloud_turns, cloud_chars) = history_budget_for_turn("cloud", false, false);
        assert!(local_turns < cloud_turns);
        assert!(local_chars < cloud_chars);
        assert_eq!((local_turns, local_chars), (16, 6_000));
    }

    #[test]
    fn test_session_gap_note_handles_reconnect_after_failed_greeting_and_long_gap() {
        let msg_at = |role: &str, content: &str, ts: &str| ChatMessage {
            role: role.to_string(),
            content: content.to_string(),
            timestamp: ts.to_string(),
            emotion: None,
        };

        let app_start = parse_chat_timestamp("2026-12-25 16:32").unwrap();
        let now = parse_chat_timestamp("2026-12-25 16:32").unwrap();

        // 1) 재실행 후 첫인사가 연결 오류로 실패한 뒤 사용자가 말을 건 경우
        let reconnect_hist = vec![
            msg_at("assistant", "즐거운 게임 시간 되시길 바라요.", "2026-12-25 15:46"),
            msg_at(
                "assistant",
                "서버 연결에 실패했어요. 네트워크 상태나 설정창(⚙)의 엔드포인트를 확인해 주세요.",
                "2026-12-25 16:32",
            ),
            msg_at("user", "오", "2026-12-25 16:32"),
        ];
        let note = build_session_gap_note(&reconnect_hist, now, app_start)
            .expect("should emit reconnect note");
        assert!(note.contains("재접속"), "unexpected note: {}", note);
        assert!(note.contains("46분"), "unexpected note: {}", note);

        // 2) 재실행 후 이전 유저 턴도 타임아웃으로 실패하고 다시 말 건 경우
        let retry_hist = vec![
            msg_at("assistant", "즐거운 게임 시간 되시길 바라요.", "2026-12-25 15:46"),
            msg_at("user", "오", "2026-12-25 16:32"),
            msg_at(
                "assistant",
                "응답 시간이 초과되었어요. 로컬 모델이 로딩 중이거나 생성이 길어졌을 수 있어요.",
                "2026-12-25 16:33",
            ),
            msg_at("user", "지금 돼?", "2026-12-25 16:33"),
        ];
        let retry_now = parse_chat_timestamp("2026-12-25 16:33").unwrap();
        let retry_note = build_session_gap_note(&retry_hist, retry_now, app_start)
            .expect("should still emit reconnect note");
        assert!(retry_note.contains("재접속"), "unexpected note: {}", retry_note);
        assert!(retry_note.contains("47분"), "unexpected note: {}", retry_note);

        // 3) 같은 세션 내 정상 대화(5분 경과) -> 아무것도 추가하지 않음 (캐싱/다이어트 유지)
        let normal_hist = vec![
            msg_at("user", "오", "2026-12-25 16:32"),
            msg_at("assistant", "다시 오셨네요!", "2026-12-25 16:32"),
            msg_at("user", "게임 끝났어", "2026-12-25 16:37"),
        ];
        let normal_now = parse_chat_timestamp("2026-12-25 16:37").unwrap();
        assert!(build_session_gap_note(&normal_hist, normal_now, app_start).is_none());

        // 4) 같은 세션 내 20분 이상 공백 -> 공백 노트 추가
        let long_gap_hist = vec![
            msg_at("user", "오", "2026-12-25 16:32"),
            msg_at("assistant", "다시 오셨네요!", "2026-12-25 16:32"),
            msg_at("user", "뭐해", "2026-12-25 17:07"),
        ];
        let long_gap_now = parse_chat_timestamp("2026-12-25 17:07").unwrap();
        let gap_note = build_session_gap_note(&long_gap_hist, long_gap_now, app_start)
            .expect("should emit long gap note");
        assert!(gap_note.contains("공백"), "unexpected note: {}", gap_note);
        assert!(gap_note.contains("35분"), "unexpected note: {}", gap_note);
    }
}
