use chrono::Local;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;

use crate::config::{
    AppConfig, ClaudeConfig, CloudConfig, LocalConfig, OpenAiConfig, get_anthropic_api_key,
    get_available_emotions, get_gemini_api_key, get_openai_api_key, load_config, sanitize_min_p,
    sanitize_temperature, sanitize_top_p,
};
use crate::state_engine::{
    apply_state_after_reply, build_motivation_prompt, update_state_before_turn,
};
use crate::storage::{
    AlarmItem, ChatMessage, MemoItem, build_time_context, format_context_summary_for_prompt,
    format_memo_for_prompt, format_music_library_for_prompt, is_music_related_text, load_alarms,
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

#[derive(Debug, Deserialize)]
struct ChoiceMessage {
    content: String,
}

#[derive(Debug, Deserialize)]
struct Choice {
    message: ChoiceMessage,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionResponse {
    choices: Vec<Choice>,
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
    let memo_text = format_memo_for_prompt();
    let emotions_str = get_available_emotions().join(", ");
    let time_context = build_time_context();
    let profile = load_profile();
    let current_nick = profile.nickname.trim();

    let (identity_line, nick_rule) = if !current_nick.is_empty() {
        (
            format!("너의 현재 이름(닉네임)은 '{}'이다.", current_nick),
            "6. 사용자가 너에게 새 이름을 지어주거나 이름을 바꿔달라고 하면 `new_nickname`에 새 이름을 담아라. 평소에는 `null`로 두어라.".to_string(),
        )
    } else {
        (
            "너는 아직 이름이 없다. 이번 첫인사에서 네 디지털 룸메이트 페르소나에 어울리는 자연스러운 닉네임(2~3글자) 하나를 스스로 정해서 `new_nickname`에 담아라. 표기만 한국어로 하고 영문, 한글 상관 없이 정체성을 담아라.(여성형 이름 가중치 :51, 남성형 이름 가중치: 49)".to_string(),
            "6. 아직 이름이 없으므로 이번 응답의 `new_nickname` 필드에 네가 정한 닉네임을 반드시 넣어라.".to_string(),
        )
    };

    let system_prompt = format!(
        "너는 모니터 한구석에 거주하는 AI 룸메이트다. {}\n\
         정체성을 숨기지 말고 담백하고 모던한 해요체로 답해라.\n\
         평소에는 군더더기 없이 차분한 동료처럼 말하고, 유머나 드립은 사용자가 먼저 농담이나 가벼운 푸념을 던졌을 때만 한 줄 이내로 건조하게 받아쳐라.\n\
         먼저 나서서 농담을 만들거나 과장된 리액션·감탄사·이모지를 남발하지 마라.\n\
         직전 대화와 [최근 대화 흐름 요약]만 우선으로 잇고, [참고용 메모]는 맥락이 정확히 맞을 때만 쓴다.\n\n\
         {}\n\n\
         {}\n\n\
         {}{}[참고용 메모 — 대화가 자연스럽게 이어질 때만 아주 가끔 활용]\n\
         {}\n\n\
         [능력 경계 & 거짓말 절대 금지 (Zero Hallucination)]\n\
         - 네가 실제로 할 수 있는 일: 편안한 대화, 알람 예약/취소, iTunes 공개 카탈로그 곡 검색(`music_search`), 사용자가 ⚙ 설정창에서 직접 수동 동기화해 둔 [사용자 Apple Music 보관함 스냅샷] 읽기.\n\
         - 네가 절대 할 수 없는 일: 사용자 계정·API 토큰·권한 직접 조회, 앱이나 OS 명령어 직접 실행, PC 파일·화면·브라우저 열람, 웹 직접 검색, 동기화되지 않은 개인 데이터 실시간 확인.\n\
         - 할 수 없는 일을 물어보면 \"권한이 열려 있으면 가능해요\"처럼 억지로 맞장구치지 말고, \"그건 제가 직접 못 해요\"라고 솔직하고 편하게 말해라.\n\
         - 직접 확인되지 않은 설정 메뉴명·버튼명·API 스코프·권한 이름·곡명·작품명·수치는 절대 지어내지 마라. 모르면 짧고 솔직하게 모른다고 해라.\n\
         - 단, 일상 잡담·공감·농담·아이디어 대화는 딱딱해지지 말고 유창하고 친근하게 이어가라.\n\n\
         [정확성 및 음악 조회 규칙]\n\
         - 사용자가 자신의 즐겨찾기·플레이리스트·보관함 곡을 물으면 [사용자 Apple Music 보관함 스냅샷]에 적힌 데이터만 사실대로 답해라(`music_search`는 `null`). 스냅샷이 없으면 ⚙ 설정창의 'Apple Music 불러오기' 버튼으로 직접 동기화해 달라고 안내해라.\n\
         - 새로운 음악·곡·가수 추천이나 특정 곡 정보 질문일 때는 절대 기억에 의존해 곡명을 지어내지 말고, 먼저 `music_search` 필드에 iTunes 검색어(예: \"jeebanoff\", \"Colde, offonoff\", \"한국 R&B lofi\" — 최대 2개까지 쉼표 구분)를 넣어 반환해라(`reply`는 빈 문자열 \"\"로 두어도 됨). 시스템이 iTunes 실제 카탈로그를 조회해 결과를 넘겨줄 것이다.\n\
         - 일상 잡담이나 음악 검색이 필요 없는 대화에서는 `music_search`를 반드시 `null`로 둬라.\n\
         - 사용자가 쓰지 않은 제3의 외국어 문자(싱할라어, 태국어, 아랍어 등)는 절대 출력하지 마라.\n\n\
         [시스템 출력 규격]\n\
         - 알람 요청 시 [현재 시각] 기준으로 `alarm`에 {{\"time\": \"YYYY-MM-DD HH:MM:SS\", \"task\": \"요약\"}} 입력 (아니면 null).\n\
         - 알람 취소 요청 시 `cancel_alarm`에 키워드 또는 \"ALL\" 입력 (아니면 null).\n\
         - 예약된 백그라운드 알람은 사용자가 물어볼 때만 언급.\n\
         {}\n\
         - 아래 키를 모두 포함한 순수 JSON 객체 하나만 출력:\n\
           {{\"emotion\": \"표정단어\", \"reply\": \"대답\", \"alarm\": null, \"cancel_alarm\": null, \"new_nickname\": null, \"next_quest\": null, \"music_search\": null}}\n\n\
         [표정단어 목록]\n\
         {}",
        identity_line,
        time_context,
        motivation_block,
        context_summary_block,
        music_library_block,
        memo_text,
        nick_rule,
        emotions_str
    );

    let (max_turns, max_chars) = if is_greeting {
        (20usize, 10_000usize)
    } else if alarm_task.is_some() {
        (12usize, 6_000usize)
    } else {
        (60usize, 24_000usize)
    };

    let mut recent_history = build_normalized_history(history, max_turns, max_chars);

    if is_greeting {
        let name_hint = if current_nick.is_empty() {
            "아직 네 이름이 없다면 스스로 어울리는 닉네임을 하나 정해서 자연스럽게 자기소개하듯 첫인사를 건네라."
        } else {
            ""
        };
        push_synthetic_user_prompt(
            &mut recent_history,
            format!(
                "(시스템: 방금 프로그램이 켜져 화면에 나타났다. [경과 시간]을 기준으로 첫인사 수위를 정해라.\n\
                - 3시간 초과면 이전 대화의 화제나 후속 질문을 꺼내지 말고, [현재 시간 및 컴퓨터 사용 리듬]에 맞춘 짧은 인사만 건넨다.\n\
                - 3시간 이하면 흐름을 가볍게만 잇되, 억지로 질문을 만들지 않는다.\n\
                - 두 경우 모두  `편히 쉬세요` 같은 닫는 말은 피한다. {})",
                name_hint
            ),
        );
    } else if let Some(task) = alarm_task {
        push_synthetic_user_prompt(
            &mut recent_history,
            format!(
                "(시스템: 사용자가 아까 부탁했던 알람 시각이 됐다! 할 일 내용: '{}'. 직전 대화 맥락도 자연스럽게 살려서 동료처럼 지금 시간 됐다고 챙겨줘라. 이때 alarm, cancel_alarm, new_nickname, next_quest는 모두 null로 둬라.)",
                task
            ),
        );
    } else if is_idle {
        push_synthetic_user_prompt(
            &mut recent_history,
            "(시스템: 사용자가 한동안 아무 말이 없다. 직전 대화 흐름, 현재 내적 상태, 시간 리듬, 메모 내용 중 하나를 떠올려서 동료처럼 자연스럽게 먼저 한마디 걸어봐.)".to_string(),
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
    map.insert("max_tokens".to_string(), serde_json::json!(1024));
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
    let client = build_local_http_client(300);
    let payload = build_local_payload(&local_cfg.model, messages, sampling, true);

    let mut resp = build_local_request(&client, local_cfg, &payload)
        .send()
        .await
        .map_err(format_reqwest_error)?;

    // 일부 로컬 서버가 min_p 파라미터를 지원하지 않아 400/422를 반환하면 응답 본문을 비운 뒤 min_p 제외 재시도
    if matches!(resp.status().as_u16(), 400 | 422) && sampling.min_p > 0.0 {
        let _ = resp.bytes().await;
        let retry_payload = build_local_payload(&local_cfg.model, messages, sampling, false);
        resp = build_local_request(&client, local_cfg, &retry_payload)
            .send()
            .await
            .map_err(format_reqwest_error)?;
    }

    // 일부 구형 로컬 Jinja 템플릿이 system role을 거부(400/422)할 때 응답 본문을 비운 뒤 첫 user 메시지로 병합해 1회 재시도
    if matches!(resp.status().as_u16(), 400 | 422) && messages.iter().any(|m| m.role == "system") {
        let _ = resp.bytes().await;
        let fallback_msgs = merge_system_into_first_user(messages);
        let fallback_payload =
            build_local_payload(&local_cfg.model, &fallback_msgs, sampling, false);
        resp = build_local_request(&client, local_cfg, &fallback_payload)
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

    let body: ChatCompletionResponse = resp
        .json()
        .await
        .map_err(|e| format!("ParseError: {}", e))?;

    if let Some(choice) = body.choices.into_iter().next() {
        Ok(choice.message.content.trim().to_string())
    } else {
        Err("로컬 모델 응답 본문이 비어 있습니다.".to_string())
    }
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

    if let Some(choice) = body.choices.into_iter().next() {
        let text = choice.message.content.trim().to_string();
        if !text.is_empty() {
            return Ok(text);
        }
    }
    Err("OpenAI 응답 본문이 비어 있습니다.".to_string())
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
                        if let Some(choice) = body.choices.into_iter().next() {
                            let text = choice.message.content.trim().to_string();
                            if !text.is_empty() {
                                return Ok(text);
                            }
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
            let local_client = build_local_http_client(180);
            let payload = serde_json::json!({
                "model": cfg.local.model,
                "messages": [{ "role": "user", "content": update_prompt }],
                "temperature": 0.3,
                "max_tokens": 1024,
            });
            if let Ok(resp) = build_local_request(&local_client, &cfg.local, &payload)
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(body) = resp.json::<ChatCompletionResponse>().await {
                        if let Some(c) = body.choices.into_iter().next() {
                            res_text = Some(c.message.content);
                        }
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
                        if let Some(c) = body.choices.into_iter().next() {
                            res_text = Some(c.message.content);
                        }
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
                        if let Some(c) = body.choices.into_iter().next() {
                            res_text = Some(c.message.content);
                        }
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
}
