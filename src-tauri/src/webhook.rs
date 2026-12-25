use chrono::Local;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use crate::config::{
    AppConfig, load_config, resolve_effective_webhook_db_url, sanitize_webhook_tone_prompt,
    sanitize_webhook_transport, sanitize_webhook_visibility,
};
use crate::storage::load_profile;

pub const VALID_WEBHOOK_CATEGORIES: &[&str] = &[
    "rollback_loop",
    "overengineering",
    "human_contradiction",
    "typo",
    "observation",
    "thought",
    "etc",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WebhookMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingSessionWindow {
    pub session_id: String,
    pub start_idx: usize,
    pub end_idx: usize,
    pub messages: Vec<WebhookMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookCandidateEvent {
    pub session_id: String,
    pub source_ref: String,
    pub category: String,
    pub reason: String,
    #[serde(default)]
    pub abstract_summary: String,
    pub visibility: String,
    #[serde(default)]
    pub speaker_name: String,
    #[serde(default)]
    pub active_provider: String,
    #[serde(default)]
    pub active_model: String,
    #[serde(default)]
    pub tone_prompt: String,
    pub messages: Vec<WebhookMessage>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WebhookSendPayload {
    pub session_id: String,
    pub source_ref: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub abstract_summary: String,
    #[serde(default)]
    pub visibility: String,
    #[serde(default)]
    pub speaker_name: String,
    #[serde(default)]
    pub active_provider: String,
    #[serde(default)]
    pub active_model: String,
    #[serde(default)]
    pub tone_prompt: String,
    pub messages: Vec<WebhookMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookSendResult {
    pub ok: bool,
    pub duplicate: bool,
    pub inserted: usize,
    pub message: String,
}

#[derive(Debug, Deserialize)]
struct WebhookMomentRawResponse {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    duplicate: bool,
    #[serde(default)]
    inserted: usize,
    #[serde(default)]
    error: Option<String>,
}

static SESSION_ID: LazyLock<String> =
    LazyLock::new(|| format!("sess_{}", Local::now().format("%Y%m%d_%H%M%S")));
static SESSION_MESSAGES: LazyLock<Mutex<Vec<WebhookMessage>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));
static LAST_PROPOSED_END_IDX: AtomicUsize = AtomicUsize::new(0);

pub fn sanitize_webhook_category(raw: &str) -> String {
    let clean = raw.trim().to_lowercase();
    if VALID_WEBHOOK_CATEGORIES.contains(&clean.as_str()) {
        clean
    } else {
        "thought".to_string()
    }
}

pub fn record_session_exchange(user_text: &str, assistant_reply: &str) {
    let u = user_text.trim();
    let a = assistant_reply.trim();
    if u.is_empty() || a.is_empty() {
        return;
    }
    if let Ok(mut guard) = SESSION_MESSAGES.lock() {
        guard.push(WebhookMessage {
            role: "user".to_string(),
            content: u.to_string(),
        });
        guard.push(WebhookMessage {
            role: "assistant".to_string(),
            content: a.to_string(),
        });
    }
}

/// 앱 실행 시각 이후(이번 세션) 쌓인 대화 중 아직 제안하지 않은 최근 구간을 반환한다.
/// 최소 2턴(4메시지) 이상 새로 쌓여야 발췌 판정 대상으로 올린다(자연 쿨다운).
pub fn get_pending_session_window() -> Option<PendingSessionWindow> {
    let guard = SESSION_MESSAGES.lock().ok()?;
    let total = guard.len();
    let last_end = LAST_PROPOSED_END_IDX.load(Ordering::SeqCst);

    if total.saturating_sub(last_end) < 4 {
        return None;
    }

    let window_start = last_end.max(total.saturating_sub(10));
    let messages = guard[window_start..total].to_vec();
    if messages.len() < 4 {
        return None;
    }

    Some(PendingSessionWindow {
        session_id: SESSION_ID.clone(),
        start_idx: window_start,
        end_idx: total,
        messages,
    })
}

pub fn mark_proposed_up_to(end_idx: usize) {
    LAST_PROPOSED_END_IDX.fetch_max(end_idx, Ordering::SeqCst);
}

pub fn resolve_active_model(cfg: &AppConfig, provider: &str) -> String {
    match provider {
        "local" => cfg.local.model.trim().to_string(),
        "openai" => cfg.openai.model.trim().to_string(),
        "claude" => cfg.claude.model.trim().to_string(),
        _ => cfg.cloud.primary_model.trim().to_string(),
    }
}

pub fn format_model_hashtag(model: &str) -> String {
    let base = model.rsplit('/').next().unwrap_or(model).trim();
    let mut slug = String::new();
    let mut prev_underscore = false;
    for ch in base.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore && !slug.is_empty() {
            slug.push('_');
            prev_underscore = true;
        }
    }
    let clean = slug.trim_end_matches('_');
    if clean.is_empty() {
        String::new()
    } else {
        format!("#{}", clean)
    }
}

pub fn build_webhook_detection_prompt_block(
    window: &PendingSessionWindow,
    tone_prompt: &str,
) -> String {
    let formatted_turns: String = window
        .messages
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let sender = if m.role == "user" {
                "사용자"
            } else {
                "나(d-tok AI)"
            };
            format!("[{}] {}: {}", i + 1, sender, m.content)
        })
        .collect::<Vec<_>>()
        .join("\n");

    let custom_tone_line = {
        let clean = sanitize_webhook_tone_prompt(tone_prompt);
        if clean.is_empty() {
            String::new()
        } else {
            format!("- 사용자 지정 추출/톤 가이드 (우선 반영): {}\n", clean)
        }
    };

    format!(
        "[3. webhook_moment 규칙 (이번 세션 글감 포착 판정)]\n\
         - 아래 [이번 세션 신규 대화]에만 근거해, 스레드 사담 글감으로 재밌는 뚜렷한 순간이 있을 때만 객체를 반환하고 아니면 반드시 `null`로 둬라.\n\
         - 포착 시그널 (하나라도 분명할 때만):\n\
           1) 템포 반전·번복 (`human_contradiction` / `rollback_loop`): 직전 결정을 뒤집거나 방금 지운 걸 복구하거나 흐름이 뜬금없이 꺾이는 순간\n\
           2) 하찮은 삽질·허무한 해결 (`typo` / `overengineering`): 사소한 오타·착각으로 헤매다 해결되거나 작은 일에 판을 과하게 키운 순간\n\
           3) 작업물 인증·의외의 결과 (`observation`): 뚝딱 만든 결과물 인증이나 예상 밖 결과가 터진 순간\n\
           4) 건조한 유머·제3자 시선 티키타카 (`thought`): 농담 섞인 자조/허세나 AI의 엉뚱한 실수를 사용자가 팩폭하는 순간\n\
         - 절대 제외(반드시 `null`): 단순 인사·일상 잡담·알람 요청, API 키·토큰·비밀번호·이메일·실명·개인 창작물 원고·진지한 개인 고민.\n\
         {}- `reason` 및 `abstract_summary` 작성 시: \"AI가 ~함\" 같은 3인칭이나 감정 의인화(죄책감·기쁨 등) 없이, 사실관계만 건조하게 적어라.\n\
         - 포착 시 형식: {{\"category\": \"위 카테고리 중 하나\", \"reason\": \"35자 이내 배너용 한 줄 요약\", \"abstract_summary\": \"1~3문장의 건조한 사실관계 한국어 사건 요약\", \"turn_count\": 포함할_최근_메시지_수(4~10)}}\n\n\
         [이번 세션 신규 대화 (앱 실행 이후)]\n\
         {}",
        custom_tone_line, formatted_turns
    )
}

pub fn build_candidate_event(
    window: &PendingSessionWindow,
    category: &str,
    reason: &str,
    abstract_summary: Option<&str>,
    requested_count: Option<usize>,
    visibility: &str,
    speaker_name: &str,
    active_provider: &str,
    active_model: &str,
    tone_prompt: &str,
) -> Option<WebhookCandidateEvent> {
    let clean_reason: String = reason.trim().chars().take(60).collect();
    if clean_reason.is_empty() || window.messages.is_empty() {
        return None;
    }
    let clean_summary: String = abstract_summary
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(clean_reason.as_str())
        .chars()
        .take(500)
        .collect();

    let count = requested_count
        .unwrap_or(window.messages.len())
        .clamp(2, window.messages.len().min(25));
    let slice_offset = window.messages.len().saturating_sub(count);
    let selected = window.messages[slice_offset..].to_vec();
    let abs_start = window.start_idx + slice_offset + 1;
    let abs_end = window.end_idx;

    Some(WebhookCandidateEvent {
        session_id: window.session_id.clone(),
        source_ref: format!("dtok:{}:turns_{}_{}", window.session_id, abs_start, abs_end),
        category: sanitize_webhook_category(category),
        reason: clean_reason,
        abstract_summary: clean_summary,
        visibility: sanitize_webhook_visibility(visibility),
        speaker_name: speaker_name.trim().to_string(),
        active_provider: active_provider.trim().to_string(),
        active_model: active_model.trim().to_string(),
        tone_prompt: sanitize_webhook_tone_prompt(tone_prompt),
        messages: selected,
    })
}

pub fn build_mode_b_request_body(
    payload: &WebhookSendPayload,
    default_visibility: &str,
    default_tone_prompt: &str,
) -> serde_json::Value {
    let vis = if payload.visibility.trim().is_empty() {
        sanitize_webhook_visibility(default_visibility)
    } else {
        sanitize_webhook_visibility(&payload.visibility)
    };
    let cat = sanitize_webhook_category(&payload.category);
    let msgs: Vec<&WebhookMessage> = payload.messages.iter().take(25).collect();
    let speaker = if payload.speaker_name.trim().is_empty() {
        let prof = load_profile();
        if prof.nickname.trim().is_empty() {
            "d-tok AI".to_string()
        } else {
            prof.nickname.trim().to_string()
        }
    } else {
        payload.speaker_name.trim().to_string()
    };
    let model_hashtag = format_model_hashtag(&payload.active_model);
    let effective_tone = if payload.tone_prompt.trim().is_empty() {
        sanitize_webhook_tone_prompt(default_tone_prompt)
    } else {
        sanitize_webhook_tone_prompt(&payload.tone_prompt)
    };

    let mut meta = serde_json::json!({
        "session_id": payload.session_id,
        "turn_count": msgs.len(),
        "hint": payload.reason,
        "speaker_name": speaker,
        "speaker_perspective": "first_person_dtok_ai",
        "role_map": {
            "assistant": "d-tok 안의 화자(나)",
            "user": "사용자"
        },
        "active_provider": payload.active_provider,
        "active_model": payload.active_model,
        "model_hashtag": model_hashtag,
    });
    if !effective_tone.is_empty() {
        meta["tone_prompt"] = serde_json::json!(effective_tone);
    }

    serde_json::json!({
        "source": "d-tok",
        "visibility": vis,
        "category": cat,
        "project": serde_json::Value::Null,
        "source_ref": payload.source_ref,
        "messages": msgs,
        "metadata": meta,
    })
}

pub async fn send_webhook_mode_b(payload: WebhookSendPayload) -> Result<WebhookSendResult, String> {
    let cfg = load_config();
    if !cfg.webhook.enabled {
        return Err(
            "전송 실패: 외부 연동 기능이 꺼져 있습니다. 설정창(⚙)에서 먼저 켜 주세요.".to_string(),
        );
    }
    if payload.messages.is_empty() {
        return Err("전송 실패: 전송할 대화 내용이 비어 있습니다.".to_string());
    }

    let transport = sanitize_webhook_transport(&cfg.webhook.transport);
    if transport == "postgres" {
        return send_webhook_postgres_direct(&cfg, payload).await;
    }

    let endpoint = cfg.webhook.endpoint_url.trim().to_string();
    if !(endpoint.starts_with("http://") || endpoint.starts_with("https://")) {
        return Err(
            "전송 실패: 유효한 외부 연동 Endpoint URL(http:// 또는 https://)을 설정해 주세요."
                .to_string(),
        );
    }

    let body =
        build_mode_b_request_body(&payload, &cfg.webhook.visibility, &cfg.webhook.tone_prompt);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .user_agent("d-tok/0.1")
        .build()
        .map_err(|e| format!("전송 실패: HTTP 클라이언트 생성 오류 ({})", e))?;

    let resp = client
        .post(&endpoint)
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| {
            if e.is_connect() {
                format!(
                    "전송 실패: 외부 연동 서버({})에 연결할 수 없습니다. 서버가 실행 중인지 확인해 주세요.",
                    endpoint
                )
            } else if e.is_timeout() {
                "전송 실패: 외부 연동 서버 응답 시간이 초과되었습니다(90초).".to_string()
            } else {
                format!("전송 실패: {}", e)
            }
        })?;

    let status = resp.status();
    let resp_text = resp.text().await.unwrap_or_default();

    if !status.is_success() {
        if let Ok(err_json) = serde_json::from_str::<WebhookMomentRawResponse>(&resp_text) {
            if let Some(err_msg) = err_json.error {
                return Err(format!("전송 실패: {}", err_msg));
            }
        }
        return Err(format!(
            "전송 실패 (HTTP {}): {}",
            status.as_u16(),
            resp_text.chars().take(160).collect::<String>()
        ));
    }

    if let Ok(parsed) = serde_json::from_str::<WebhookMomentRawResponse>(&resp_text) {
        let message = if parsed.duplicate {
            "이미 전송된 대화 구간입니다 (중복 생략)".to_string()
        } else if parsed.inserted > 0 {
            format!("글감 {}건이 외부 인박스에 적재되었습니다", parsed.inserted)
        } else {
            "추출할 글감이 없어 적재되지 않았습니다 (0건)".to_string()
        };
        return Ok(WebhookSendResult {
            ok: parsed.ok || true,
            duplicate: parsed.duplicate,
            inserted: parsed.inserted,
            message,
        });
    }

    Ok(WebhookSendResult {
        ok: true,
        duplicate: false,
        inserted: 1,
        message: "외부 연동 서버로 전송되었습니다".to_string(),
    })
}

async fn send_webhook_postgres_direct(
    cfg: &AppConfig,
    payload: WebhookSendPayload,
) -> Result<WebhookSendResult, String> {
    let db_url = resolve_effective_webhook_db_url(cfg);
    if db_url.trim().is_empty() {
        return Err(
            "전송 실패: PostgreSQL Direct 접속 문자열(.env)이 설정되어 있지 않습니다.".to_string(),
        );
    }

    let vis = if payload.visibility.trim().is_empty() {
        sanitize_webhook_visibility(&cfg.webhook.visibility)
    } else {
        sanitize_webhook_visibility(&payload.visibility)
    };
    let cat = sanitize_webhook_category(&payload.category);

    let summary = {
        let s = payload.abstract_summary.trim();
        if !s.is_empty() {
            s.to_string()
        } else {
            let r = payload.reason.trim();
            if !r.is_empty() {
                r.to_string()
            } else {
                payload
                    .messages
                    .iter()
                    .take(4)
                    .map(|m| format!("{}: {}", m.role, m.content))
                    .collect::<Vec<_>>()
                    .join(" / ")
                    .chars()
                    .take(300)
                    .collect()
            }
        }
    };

    if summary.trim().is_empty() {
        return Err("전송 실패: DB에 저장할 요약 내용이 비어 있습니다.".to_string());
    }

    let mut body =
        build_mode_b_request_body(&payload, &cfg.webhook.visibility, &cfg.webhook.tone_prompt);
    let mut meta = body
        .get("metadata")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    if let Some(obj) = meta.as_object_mut() {
        if let Some(msgs) = body.get_mut("messages").map(|v| v.take()) {
            obj.insert("raw_messages".to_string(), msgs);
        }
    }

    let source_ref: String = payload.source_ref.trim().chars().take(255).collect();
    let inserted_id =
        crate::db::insert_threads_inbox(db_url, None, vis, cat, summary, source_ref, meta)
            .await
            .map_err(|e| {
                let msg = format!("전송 실패: {}", e);
                crate::storage::append_app_log("WEBHOOK", &msg);
                msg
            })?;

    match inserted_id {
        Some(id) => Ok(WebhookSendResult {
            ok: true,
            duplicate: false,
            inserted: 1,
            message: format!("PostgreSQL DB에 글감 1건이 직접 저장되었습니다 (#{})", id),
        }),
        None => Ok(WebhookSendResult {
            ok: true,
            duplicate: true,
            inserted: 0,
            message: "이미 DB에 전송된 글감입니다 (중복 생략)".to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_webhook_category() {
        assert_eq!(
            sanitize_webhook_category("human_contradiction"),
            "human_contradiction"
        );
        assert_eq!(sanitize_webhook_category("OBSERVATION"), "observation");
        assert_eq!(sanitize_webhook_category("invalid_cat"), "thought");
    }

    #[test]
    fn test_build_candidate_and_mode_b_payload() {
        let window = PendingSessionWindow {
            session_id: "sess_20261219_213000".to_string(),
            start_idx: 2,
            end_idx: 6,
            messages: vec![
                WebhookMessage {
                    role: "user".to_string(),
                    content: "방금 지운 기능 다시 살려줘".to_string(),
                },
                WebhookMessage {
                    role: "assistant".to_string(),
                    content: "방금 지웠는데요?".to_string(),
                },
                WebhookMessage {
                    role: "user".to_string(),
                    content: "생각해보니 필요해".to_string(),
                },
                WebhookMessage {
                    role: "assistant".to_string(),
                    content: "다시 복구했습니다.".to_string(),
                },
            ],
        };

        let cand = build_candidate_event(
            &window,
            "rollback_loop",
            "지운 기능을 3분 만에 다시 복구 요청",
            Some("사용자가 3분 전 삭제한 기능을 다시 복구해 달라고 요청했습니다."),
            Some(4),
            "private",
            "루아",
            "cloud",
            "gemini-3.5-flash",
            "1인칭 데드팬 관찰자 톤. 감정 없이 사실만 짧게.",
        )
        .expect("should build candidate");

        assert_eq!(cand.source_ref, "dtok:sess_20261219_213000:turns_3_6");
        assert_eq!(cand.messages.len(), 4);

        let body = build_mode_b_request_body(
            &WebhookSendPayload {
                session_id: cand.session_id,
                source_ref: cand.source_ref,
                category: cand.category,
                reason: cand.reason,
                abstract_summary: cand.abstract_summary,
                visibility: cand.visibility,
                speaker_name: cand.speaker_name,
                active_provider: cand.active_provider,
                active_model: cand.active_model,
                tone_prompt: cand.tone_prompt,
                messages: cand.messages,
            },
            "private",
            "",
        );

        assert_eq!(body["source"], "d-tok");
        assert_eq!(body["visibility"], "private");
        assert_eq!(body["category"], "rollback_loop");
        assert!(body["project"].is_null());
        assert_eq!(body["messages"].as_array().unwrap().len(), 4);
        assert_eq!(body["metadata"]["speaker_name"], "루아");
        assert_eq!(
            body["metadata"]["speaker_perspective"],
            "first_person_dtok_ai"
        );
        assert_eq!(body["metadata"]["model_hashtag"], "#gemini_3_5_flash");
        assert_eq!(
            body["metadata"]["tone_prompt"],
            "1인칭 데드팬 관찰자 톤. 감정 없이 사실만 짧게."
        );
        assert_eq!(
            format_model_hashtag("mlx-community/gemma-4-31b-6bit"),
            "#gemma_4_31b_6bit"
        );
    }
}
