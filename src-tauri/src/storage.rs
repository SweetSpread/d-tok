use chrono::{DateTime, Duration, Local, NaiveDateTime};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};

use crate::config::RETENTION_DAYS;
pub use crate::config::get_emoji_dir;

static APP_LOG_LOCK: Mutex<()> = Mutex::new(());

pub fn get_app_log_path() -> PathBuf {
    get_data_dir().join("dtok_app.log")
}

pub fn append_app_log(scope: &str, message: &str) {
    let clean = message.trim().replace(['\r', '\n'], " ");
    if clean.is_empty() {
        return;
    }
    let _guard = APP_LOG_LOCK.lock().ok();
    let path = get_app_log_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > 512 * 1024 {
            let rotated = path.with_extension("log.1");
            let _ = fs::rename(&path, rotated);
        }
    }
    let ts = Local::now().format("%Y-%m-%d %H:%M:%S");
    let line = format!("[{}] [{}] {}\n", ts, scope, clean);
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = file.write_all(line.as_bytes());
    }
}

pub fn get_user_home_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let trimmed = profile.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    PathBuf::from(".")
}

pub fn get_app_root_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    let base = get_user_home_dir().join("Library/Application Support/kr.me.deskon.dtok");

    #[cfg(target_os = "windows")]
    let base = std::env::var("APPDATA")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| get_user_home_dir().join("AppData").join("Roaming"))
        .join("kr.me.deskon.dtok");

    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| get_user_home_dir().join(".local").join("share"))
        .join("kr.me.deskon.dtok");

    let _ = fs::create_dir_all(&base);
    base
}

pub fn get_data_dir() -> PathBuf {
    let data_dir = get_app_root_dir().join("data");
    let _ = fs::create_dir_all(&data_dir);
    data_dir
}

static START_TIMESTAMP: AtomicI64 = AtomicI64::new(0);

pub fn init_start_time() {
    START_TIMESTAMP.store(Local::now().timestamp(), Ordering::SeqCst);
}

pub fn get_start_time() -> DateTime<Local> {
    let ts = START_TIMESTAMP.load(Ordering::SeqCst);
    if ts == 0 {
        let now = Local::now();
        START_TIMESTAMP.store(now.timestamp(), Ordering::SeqCst);
        now
    } else {
        DateTime::from_timestamp(ts, 0)
            .map(|dt| dt.with_timezone(&Local))
            .unwrap_or_else(Local::now)
    }
}

pub fn reset_start_time(new_time: DateTime<Local>) {
    START_TIMESTAMP.store(new_time.timestamp(), Ordering::SeqCst);
}

// ================= 프로필 =================
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserProfile {
    #[serde(default)]
    pub nickname: String,
    #[serde(default)]
    pub has_forgotten_history: bool,
}

impl Default for UserProfile {
    fn default() -> Self {
        Self {
            nickname: String::new(),
            has_forgotten_history: false,
        }
    }
}

pub fn get_profile_path() -> PathBuf {
    get_data_dir().join("dtok_profile.json")
}

pub fn load_profile_json() -> UserProfile {
    let path = get_profile_path();
    if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(prof) = serde_json::from_str::<UserProfile>(&content) {
                return prof;
            }
        }
    }
    UserProfile::default()
}

pub fn load_profile() -> UserProfile {
    if crate::config::is_postgres_storage_active() {
        if let Ok(Some(prof)) = crate::db::pg_kv_get::<UserProfile>("profile") {
            return prof;
        }
    }
    load_profile_json()
}

pub fn save_profile(profile: &UserProfile) {
    if crate::config::is_postgres_storage_active()
        && crate::db::pg_kv_set("profile", profile).is_ok()
    {
        return;
    }
    let path = get_profile_path();
    if let Ok(content) = serde_json::to_string_pretty(profile) {
        let _ = fs::write(path, content);
    }
}

// ================= 세션 =================
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SessionInfo {
    #[serde(default)]
    pub last_start: String,
    #[serde(default)]
    pub last_shutdown: String,
    #[serde(default)]
    pub last_uptime_minutes: i64,
}

pub fn get_session_path() -> PathBuf {
    get_data_dir().join("dtok_session.json")
}

pub fn load_session_info_json() -> SessionInfo {
    let path = get_session_path();
    if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(info) = serde_json::from_str::<SessionInfo>(&content) {
                return info;
            }
        }
    }
    SessionInfo::default()
}

pub fn load_session_info() -> SessionInfo {
    if crate::config::is_postgres_storage_active() {
        if let Ok(Some(info)) = crate::db::pg_kv_get::<SessionInfo>("session") {
            return info;
        }
    }
    load_session_info_json()
}

pub fn save_shutdown_time() {
    let now = Local::now();
    let start_time = get_start_time();
    let uptime_min = (now.timestamp() - start_time.timestamp()).max(0) / 60;

    let session = SessionInfo {
        last_start: start_time.format("%Y-%m-%d %H:%M").to_string(),
        last_shutdown: now.format("%Y-%m-%d %H:%M").to_string(),
        last_uptime_minutes: uptime_min,
    };
    if crate::config::is_postgres_storage_active()
        && crate::db::pg_kv_set("session", &session).is_ok()
    {
        return;
    }
    let path = get_session_path();
    if let Ok(content) = serde_json::to_string_pretty(&session) {
        let _ = fs::write(path, content);
    }
}

pub fn format_duration(minutes: i64) -> String {
    if minutes < 60 {
        return format!("{}분", minutes);
    }
    let hours = minutes / 60;
    let mins = minutes % 60;
    if hours >= 24 {
        let days = hours / 24;
        let hrs = hours % 24;
        return format!("{}일 {}시간", days, hrs);
    }
    if mins > 0 {
        format!("{}시간 {}분", hours, mins)
    } else {
        format!("{}시간", hours)
    }
}

// ================= 알람 =================
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlarmItem {
    pub time: String, // "YYYY-MM-DD HH:MM:SS"
    pub task: String,
}

pub fn get_alarm_path() -> PathBuf {
    get_data_dir().join("dtok_alarms.json")
}

pub fn load_alarms_json() -> Vec<AlarmItem> {
    let path = get_alarm_path();
    if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(alarms) = serde_json::from_str::<Vec<AlarmItem>>(&content) {
                return alarms;
            }
        }
    }
    Vec::new()
}

pub fn load_alarms() -> Vec<AlarmItem> {
    if crate::config::is_postgres_storage_active() {
        if let Ok(alarms) = crate::db::pg_load_alarms() {
            return alarms;
        }
    }
    load_alarms_json()
}

pub fn save_alarms(alarms: &[AlarmItem]) {
    if crate::config::is_postgres_storage_active()
        && crate::db::pg_save_alarms(alarms.to_vec()).is_ok()
    {
        return;
    }
    let path = get_alarm_path();
    if let Ok(content) = serde_json::to_string_pretty(alarms) {
        let _ = fs::write(path, content);
    }
}

// ================= 채팅 로그 & 백업 =================
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String, // "user" or "assistant"
    pub content: String,
    pub timestamp: String, // "YYYY-MM-DD HH:MM"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emotion: Option<String>,
}

pub fn get_chat_log_path() -> PathBuf {
    get_data_dir().join("dtok_chat_log.json")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupInfo {
    pub backup_dir: String,
    pub custom_backup_dir: String,
    pub default_backup_dir: String,
    pub has_backup: bool,
    pub backup_count: usize,
    pub last_backup_date: Option<String>,
}

pub fn get_default_backup_dir() -> PathBuf {
    get_data_dir().join("backups")
}

pub fn expand_tilde_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        return get_user_home_dir().join(rest);
    } else if trimmed == "~" {
        return get_user_home_dir();
    }
    PathBuf::from(trimmed)
}

pub fn get_backup_dir() -> PathBuf {
    let cfg = crate::config::load_config();
    let custom = cfg.backup_dir.trim();
    if !custom.is_empty() {
        let custom_path = expand_tilde_path(custom);
        if fs::create_dir_all(&custom_path).is_ok() {
            return custom_path;
        }
    }
    let dir = get_default_backup_dir();
    let _ = fs::create_dir_all(&dir);
    dir
}

fn parse_backup_filename_timestamp(name: &str) -> Option<NaiveDateTime> {
    let stem = name.strip_prefix("dtok_chat_log_")?.strip_suffix(".json")?;
    NaiveDateTime::parse_from_str(stem, "%Y%m%d_%H%M%S").ok()
}

pub fn get_backup_info() -> BackupInfo {
    let cfg = crate::config::load_config();
    let default_dir = get_default_backup_dir();
    let active_dir = get_backup_dir();

    let mut count = 0usize;
    let mut latest_ts: Option<i64> = None;
    let mut latest_date_str: Option<String> = None;

    if let Ok(entries) = fs::read_dir(&active_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if !(name_str.starts_with("dtok_chat_log") && name_str.ends_with(".json")) {
                continue;
            }
            count += 1;

            let candidate: Option<(i64, String)> =
                if let Some(naive) = parse_backup_filename_timestamp(&name_str) {
                    let ts = naive
                        .and_local_timezone(Local)
                        .single()
                        .map(|dt| dt.timestamp())
                        .unwrap_or_else(|| naive.and_utc().timestamp());
                    Some((ts, naive.format("%y.%m.%d").to_string()))
                } else if let Ok(meta) = entry.metadata() {
                    if let Ok(modified) = meta.modified() {
                        let dt: DateTime<Local> = DateTime::from(modified);
                        Some((dt.timestamp(), dt.format("%y.%m.%d").to_string()))
                    } else {
                        None
                    }
                } else {
                    None
                };

            if let Some((ts, formatted)) = candidate {
                if latest_ts.map(|cur| ts > cur).unwrap_or(true) {
                    latest_ts = Some(ts);
                    latest_date_str = Some(formatted);
                }
            }
        }
    }

    BackupInfo {
        backup_dir: active_dir.to_string_lossy().to_string(),
        custom_backup_dir: cfg.backup_dir.trim().to_string(),
        default_backup_dir: default_dir.to_string_lossy().to_string(),
        has_backup: count > 0,
        backup_count: count,
        last_backup_date: latest_date_str,
    }
}

pub fn has_chat_backup() -> bool {
    get_backup_info().has_backup
}

pub fn create_chat_backup() -> Result<String, String> {
    let dir = get_backup_dir();
    let now = Local::now();
    let ts = now.format("%Y%m%d_%H%M%S").to_string();
    let filename = format!("dtok_chat_log_{}.json", ts);
    let backup_path = dir.join(&filename);

    if crate::config::is_postgres_storage_active() {
        let logs = crate::db::pg_load_chat_logs().unwrap_or_else(|_| load_chat_log_json_raw());
        let serialized = serde_json::to_string_pretty(&logs).map_err(|e| e.to_string())?;
        fs::write(&backup_path, serialized).map_err(|e| e.to_string())?;
        return Ok(filename);
    }

    let chat_log_path = get_chat_log_path();
    if chat_log_path.exists() {
        fs::copy(&chat_log_path, &backup_path).map_err(|e| e.to_string())?;
    } else {
        fs::write(&backup_path, "[]").map_err(|e| e.to_string())?;
    }
    Ok(filename)
}

pub fn load_chat_log_json_raw() -> Vec<ChatMessage> {
    let path = get_chat_log_path();
    if !path.exists() {
        return Vec::new();
    }
    let content = match fs::read_to_string(&path) {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    serde_json::from_str::<Vec<ChatMessage>>(&content).unwrap_or_default()
}

pub fn load_chat_log() -> (Vec<ChatMessage>, bool) {
    let use_pg = crate::config::is_postgres_storage_active();
    let raw_logs: Vec<ChatMessage> = if use_pg {
        match crate::db::pg_load_chat_logs() {
            Ok(logs) => logs,
            Err(_) => load_chat_log_json_raw(),
        }
    } else {
        load_chat_log_json_raw()
    };

    if has_chat_backup() {
        return (raw_logs, false);
    }

    let cutoff = Local::now() - Duration::days(RETENTION_DAYS);
    let mut valid_logs = Vec::new();
    let mut forgotten = false;

    for entry in raw_logs {
        let mut keep = true;
        if let Ok(entry_naive) = NaiveDateTime::parse_from_str(&entry.timestamp, "%Y-%m-%d %H:%M") {
            if let Some(entry_dt) = entry_naive.and_local_timezone(Local).single() {
                if entry_dt < cutoff {
                    forgotten = true;
                    keep = false;
                }
            }
        }
        if keep {
            valid_logs.push(entry);
        }
    }

    if forgotten {
        if use_pg {
            let _ = crate::db::pg_replace_chat_logs(valid_logs.clone());
        } else {
            let path = get_chat_log_path();
            if let Ok(serialized) = serde_json::to_string_pretty(&valid_logs) {
                let _ = fs::write(&path, serialized);
            }
        }
        let mut prof = load_profile();
        prof.has_forgotten_history = true;
        save_profile(&prof);
    } else {
        forgotten = load_profile().has_forgotten_history;
    }

    (valid_logs, forgotten)
}

pub fn append_chat_log(role: &str, content: &str, timestamp: Option<&str>, emotion: Option<&str>) {
    let ts = match timestamp {
        Some(t) => t.to_string(),
        None => Local::now().format("%Y-%m-%d %H:%M").to_string(),
    };

    if crate::config::is_postgres_storage_active()
        && crate::db::pg_append_chat_log(role, content, &ts, emotion).is_ok()
    {
        return;
    }

    let (mut logs, _) = load_chat_log();
    logs.push(ChatMessage {
        role: role.to_string(),
        content: content.to_string(),
        timestamp: ts,
        emotion: emotion.map(|e| e.to_string()),
    });

    let path = get_chat_log_path();
    if let Ok(serialized) = serde_json::to_string_pretty(&logs) {
        let _ = fs::write(path, serialized);
    }
}

pub fn update_chat_log_emotion(target_reply: &str, timestamp: &str, new_emotion: &str) {
    if crate::config::is_postgres_storage_active()
        && crate::db::pg_update_chat_log_emotion(target_reply, timestamp, new_emotion).is_ok()
    {
        return;
    }

    let (mut logs, _) = load_chat_log();
    let mut updated = false;

    // Search from newest to oldest for best match
    for entry in logs.iter_mut().rev() {
        if entry.role == "assistant" && entry.content == target_reply {
            if timestamp.is_empty() || entry.timestamp == timestamp {
                entry.emotion = Some(new_emotion.to_string());
                updated = true;
                break;
            }
        }
    }

    if updated {
        let path = get_chat_log_path();
        if let Ok(serialized) = serde_json::to_string_pretty(&logs) {
            let _ = fs::write(path, serialized);
        }
    }
}

// ================= LoRA 파인튜닝 데이터셋 =================
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoraContextMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoraSample {
    pub messages: Vec<LoraContextMessage>,
    pub target_reply: String,
    pub emotion: String,
    pub timestamp: String,
    pub saved_at: String,
}

pub fn get_lora_dataset_path() -> PathBuf {
    get_data_dir().join("lora_train_pool.jsonl")
}

pub fn load_lora_samples_json() -> Vec<LoraSample> {
    let path = get_lora_dataset_path();
    if !path.exists() {
        return Vec::new();
    }
    let mut samples = Vec::new();
    if let Ok(content) = fs::read_to_string(&path) {
        for line in content.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                if let Ok(sample) = serde_json::from_str::<LoraSample>(trimmed) {
                    samples.push(sample);
                }
            }
        }
    }
    samples
}

pub fn load_lora_samples() -> Vec<LoraSample> {
    if crate::config::is_postgres_storage_active() {
        if let Ok(samples) = crate::db::pg_load_lora_samples() {
            return samples;
        }
    }
    load_lora_samples_json()
}

fn write_lora_samples(samples: &[LoraSample]) {
    if crate::config::is_postgres_storage_active()
        && crate::db::pg_write_lora_samples(samples.to_vec()).is_ok()
    {
        return;
    }
    let path = get_lora_dataset_path();
    let mut lines = Vec::new();
    for s in samples {
        if let Ok(json_str) = serde_json::to_string(s) {
            lines.push(json_str);
        }
    }
    let mut output = lines.join("\n");
    if !output.is_empty() {
        output.push('\n');
    }
    let _ = fs::write(path, output);
}

pub fn is_lora_starred(assistant_reply: &str, timestamp: &str) -> bool {
    let samples = load_lora_samples();
    samples.iter().any(|s| {
        s.target_reply == assistant_reply && (timestamp.is_empty() || s.timestamp == timestamp)
    })
}

pub fn toggle_lora_sample(
    context_messages: &[ChatMessage],
    assistant_reply: &str,
    emotion: Option<&str>,
    timestamp: &str,
) -> (bool, usize) {
    let samples = load_lora_samples();
    let original_len = samples.len();

    let kept: Vec<LoraSample> = samples
        .into_iter()
        .filter(|s| {
            !(s.target_reply == assistant_reply
                && (timestamp.is_empty() || s.timestamp == timestamp))
        })
        .collect();

    if kept.len() < original_len {
        write_lora_samples(&kept);
        return (false, kept.len());
    }

    // Build context up to 4 turns
    let slice_start = if context_messages.len() > 4 {
        context_messages.len() - 4
    } else {
        0
    };
    let mut clean_ctx: Vec<LoraContextMessage> = context_messages[slice_start..]
        .iter()
        .filter(|m| (m.role == "user" || m.role == "assistant") && !m.content.is_empty())
        .map(|m| LoraContextMessage {
            role: m.role.clone(),
            content: m.content.clone(),
        })
        .collect();

    if clean_ctx.is_empty() || clean_ctx[0].role != "user" {
        clean_ctx.insert(
            0,
            LoraContextMessage {
                role: "user".to_string(),
                content: "(대화 시작)".to_string(),
            },
        );
    }

    let emo = emotion.unwrap_or("grinning_face");
    let assistant_payload = serde_json::json!({
        "emotion": emo,
        "reply": assistant_reply,
        "alarm": null,
        "cancel_alarm": null,
        "new_nickname": null,
        "next_quest": null
    });

    clean_ctx.push(LoraContextMessage {
        role: "assistant".to_string(),
        content: assistant_payload.to_string(),
    });

    let now = Local::now();
    let mut new_samples = kept;
    new_samples.push(LoraSample {
        messages: clean_ctx,
        target_reply: assistant_reply.to_string(),
        emotion: emo.to_string(),
        timestamp: timestamp.to_string(),
        saved_at: now.format("%Y-%m-%d %H:%M:%S").to_string(),
    });

    write_lora_samples(&new_samples);
    (true, new_samples.len())
}

pub fn update_lora_sample_emotion(assistant_reply: &str, timestamp: &str, new_emotion: &str) {
    let mut samples = load_lora_samples();
    let mut modified = false;

    for s in &mut samples {
        if s.target_reply == assistant_reply && (timestamp.is_empty() || s.timestamp == timestamp) {
            s.emotion = new_emotion.to_string();
            // Also update the assistant payload in s.messages if present
            if let Some(last_msg) = s.messages.last_mut() {
                if last_msg.role == "assistant" {
                    if let Ok(mut json_val) =
                        serde_json::from_str::<serde_json::Value>(&last_msg.content)
                    {
                        if let Some(obj) = json_val.as_object_mut() {
                            obj.insert("emotion".to_string(), serde_json::json!(new_emotion));
                            last_msg.content = json_val.to_string();
                        }
                    }
                }
            }
            modified = true;
            break;
        }
    }

    if modified {
        write_lora_samples(&samples);
    }
}

// ================= 메모 & 감쇄 =================
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoItem {
    pub fact: String,
    pub score: f64,
    #[serde(default)]
    pub confirmed: bool,
    #[serde(default)]
    pub last_seen: String,
    #[serde(default)]
    pub last_decayed: String,
}

pub fn get_memo_path() -> PathBuf {
    get_data_dir().join("dtok_memo.json")
}

pub fn load_memo_items_json() -> Vec<MemoItem> {
    let path = get_memo_path();
    if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(items) = serde_json::from_str::<Vec<MemoItem>>(&content) {
                return items;
            }
        }
    }
    Vec::new()
}

pub fn load_memo_items() -> Vec<MemoItem> {
    if crate::config::is_postgres_storage_active() {
        if let Ok(items) = crate::db::pg_load_memos() {
            return items;
        }
    }
    load_memo_items_json()
}

pub fn save_memo_items(mut items: Vec<MemoItem>) {
    items.sort_by(|a, b| {
        b.confirmed.cmp(&a.confirmed).then_with(|| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });
    items.truncate(30);

    if crate::config::is_postgres_storage_active()
        && crate::db::pg_save_memos(items.clone()).is_ok()
    {
        return;
    }

    let path = get_memo_path();
    if let Ok(content) = serde_json::to_string_pretty(&items) {
        let _ = fs::write(path, content);
    }
}

pub fn apply_memory_decay() -> Vec<MemoItem> {
    let items = load_memo_items();
    if items.is_empty() {
        return Vec::new();
    }

    let now = Local::now();
    let now_str = now.format("%Y-%m-%d %H:%M").to_string();
    let mut updated = Vec::new();
    let mut changed = false;

    for mut item in items {
        let ref_ts = if !item.last_decayed.trim().is_empty() {
            item.last_decayed.as_str()
        } else {
            item.last_seen.as_str()
        };

        let elapsed_hours =
            if let Ok(last_dt) = NaiveDateTime::parse_from_str(ref_ts, "%Y-%m-%d %H:%M") {
                if let Some(dt) = last_dt.and_local_timezone(Local).single() {
                    ((now.timestamp() - dt.timestamp()) as f64 / 3600.0).max(0.0)
                } else {
                    0.0
                }
            } else {
                0.0
            };

        if elapsed_hours < 0.5 {
            if item.last_decayed.trim().is_empty() {
                item.last_decayed = if !item.last_seen.trim().is_empty() {
                    item.last_seen.clone()
                } else {
                    now_str.clone()
                };
                changed = true;
            }
            updated.push(item);
            continue;
        }

        // 이전에는 턴마다 (now - last_seen) 전체를 반복 차감해 기억이 순식간에 소실됐음.
        // last_decayed 기준으로 경과 시간당 한 번만 완만하게 감쇄한다.
        let decay_rate = if item.confirmed {
            1.0 / 240.0 // 확인된 기억은 10일당 1점 감쇄
        } else {
            1.0 / 72.0 // 추측 기억은 3일당 1점 감쇄
        };
        let new_score = item.score - (elapsed_hours * decay_rate);
        item.last_decayed = now_str.clone();
        changed = true;

        if item.confirmed {
            item.score = ((new_score.max(4.0) * 100.0).round()) / 100.0;
            updated.push(item);
        } else if new_score > 0.5 {
            item.score = ((new_score * 100.0).round()) / 100.0;
            updated.push(item);
        }
    }

    if changed {
        save_memo_items(updated.clone());
    }
    updated
}

pub fn format_memo_for_prompt() -> String {
    format_memo_for_prompt_compact(10, 500)
        .unwrap_or_else(|| "아직 기억나는 정보 없음.".to_string())
}

pub fn format_memo_for_prompt_compact(max_items: usize, max_chars: usize) -> Option<String> {
    let mut items = apply_memory_decay();
    if items.is_empty() || max_items == 0 || max_chars == 0 {
        return None;
    }

    // 확실한(확인됨/고점수) 기억을 우선 배치
    items.sort_by(|a, b| {
        b.confirmed
            .cmp(&a.confirmed)
            .then_with(|| b.score.total_cmp(&a.score))
    });

    let mut lines = Vec::new();
    let mut used_chars = 0usize;

    for it in items.iter().take(max_items) {
        let fact = it.fact.trim();
        if fact.is_empty() {
            continue;
        }
        let line = if !it.confirmed && it.score < 5.0 {
            format!("- {}(흐릿)", fact)
        } else {
            format!("- {}", fact)
        };
        let line_len = line.chars().count() + 1;
        if used_chars + line_len > max_chars && !lines.is_empty() {
            break;
        }
        used_chars += line_len;
        lines.push(line);
    }

    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

// ================= 최근 대화 흐름 요약 (롤링 컨텍스트) =================
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConversationContext {
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub updated_at: String,
}

pub fn get_context_path() -> PathBuf {
    get_data_dir().join("dtok_context.json")
}

pub fn load_conversation_context_json() -> ConversationContext {
    let path = get_context_path();
    if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(ctx) = serde_json::from_str::<ConversationContext>(&content) {
                return ctx;
            }
        }
    }
    ConversationContext::default()
}

pub fn load_conversation_context() -> ConversationContext {
    if crate::config::is_postgres_storage_active() {
        if let Ok(Some(ctx)) = crate::db::pg_kv_get::<ConversationContext>("context") {
            return ctx;
        }
    }
    load_conversation_context_json()
}

pub fn save_conversation_context(summary: &str) {
    let clean = summary.trim();
    if clean.is_empty() {
        return;
    }
    let truncated: String = clean.chars().take(900).collect();
    let ctx = ConversationContext {
        summary: truncated,
        updated_at: Local::now().format("%Y-%m-%d %H:%M").to_string(),
    };
    if crate::config::is_postgres_storage_active() && crate::db::pg_kv_set("context", &ctx).is_ok()
    {
        return;
    }
    let path = get_context_path();
    if let Ok(content) = serde_json::to_string_pretty(&ctx) {
        let _ = fs::write(path, content);
    }
}

pub fn format_context_summary_for_prompt() -> String {
    let ctx = load_conversation_context();
    let clean = ctx.summary.trim();
    if clean.is_empty() {
        String::new()
    } else {
        format!("[흐름]\n{}", clean)
    }
}

// ================= Apple Music 보관함 스냅샷 (사용자 수동 동기화 전용) =================
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MusicTrackItem {
    pub artist: String,
    pub title: String,
    #[serde(default)]
    pub album: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MusicPlaylistItem {
    pub name: String,
    #[serde(default)]
    pub tracks: Vec<MusicTrackItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MusicLibrarySnapshot {
    #[serde(default)]
    pub synced_at: String,
    #[serde(default)]
    pub favorites: Vec<MusicTrackItem>,
    #[serde(default)]
    pub playlists: Vec<MusicPlaylistItem>,
}

pub fn get_music_library_path() -> PathBuf {
    get_data_dir().join("dtok_music_library.json")
}

pub fn load_music_library_json() -> Option<MusicLibrarySnapshot> {
    let path = get_music_library_path();
    if !path.exists() {
        return None;
    }
    let content = fs::read_to_string(&path).ok()?;
    let snap: MusicLibrarySnapshot = serde_json::from_str(&content).ok()?;
    if snap.synced_at.is_empty() && snap.favorites.is_empty() && snap.playlists.is_empty() {
        return None;
    }
    Some(snap)
}

pub fn load_music_library() -> Option<MusicLibrarySnapshot> {
    if crate::config::is_postgres_storage_active() {
        if let Ok(Some(snap)) = crate::db::pg_kv_get::<MusicLibrarySnapshot>("music_library") {
            if !snap.synced_at.is_empty()
                || !snap.favorites.is_empty()
                || !snap.playlists.is_empty()
            {
                return Some(snap);
            }
            return None;
        }
    }
    load_music_library_json()
}

pub fn save_music_library(snapshot: &MusicLibrarySnapshot) -> Result<(), String> {
    if crate::config::is_postgres_storage_active()
        && crate::db::pg_kv_set("music_library", snapshot).is_ok()
    {
        return Ok(());
    }
    let path = get_music_library_path();
    let content = serde_json::to_string_pretty(snapshot).map_err(|e| e.to_string())?;
    fs::write(path, content).map_err(|e| e.to_string())
}

pub fn clear_music_library() -> Result<(), String> {
    if crate::config::is_postgres_storage_active() {
        let _ = crate::db::pg_kv_delete("music_library");
    }
    let path = get_music_library_path();
    if path.exists() {
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn is_music_related_text(text: &str) -> bool {
    let lower = text.to_lowercase();
    const KEYWORDS: &[&str] = &[
        "노래",
        "음악",
        "곡",
        "플리",
        "플레이리스트",
        "재생목록",
        "재생 목록",
        "즐겨찾기",
        "보관함",
        "앨범",
        "가수",
        "아티스트",
        "애플뮤직",
        "애플 뮤직",
        "뮤직",
        "아이튠즈",
        "apple music",
        "itunes",
        "music",
        "playlist",
        "song",
        "track",
        "lofi",
        "r&b",
        "알앤비",
        "재즈",
        "힙합",
        "발라드",
        "인디",
        "추천",
        "들려",
        "듣고",
        "들을",
        "취향",
    ];
    KEYWORDS.iter().any(|kw| lower.contains(kw))
}

fn format_track_line(t: &MusicTrackItem) -> String {
    let artist = t.artist.trim();
    let title = t.title.trim();
    if artist.is_empty() {
        format!("- '{}'", title)
    } else {
        format!("- {} - '{}'", artist, title)
    }
}

pub fn format_music_library_for_prompt(include_details: bool, query_hint: Option<&str>) -> String {
    if !include_details {
        return String::new();
    }

    let Some(snap) = load_music_library() else {
        return "[Apple Music 보관함] 동기화된 데이터 없음. 즐겨찾기·플레이리스트 질문 시 ⚙ 설정의 'Apple Music 불러오기'로 동기화해 달라고 안내.".to_string();
    };

    let pl_summary: String = if snap.playlists.is_empty() {
        "없음".to_string()
    } else {
        snap.playlists
            .iter()
            .take(12)
            .map(|p| format!("{}({}곡)", p.name, p.tracks.len()))
            .collect::<Vec<_>>()
            .join(", ")
    };

    let hint_lower = query_hint.unwrap_or("").to_lowercase();
    let mut out = format!(
        "[Apple Music 보관함 스냅샷({}) — 목록에 있는 곡만 사실대로 답변]",
        snap.synced_at
    );

    if !snap.favorites.is_empty() {
        out.push_str(&format!(
            "\n즐겨찾기({}곡 중 최대 40):\n",
            snap.favorites.len()
        ));
        for t in snap.favorites.iter().take(40) {
            out.push_str(&format_track_line(t));
            out.push('\n');
        }
    }

    if !snap.playlists.is_empty() {
        out.push_str(&format!(
            "플레이리스트({}개): {}\n",
            snap.playlists.len(),
            pl_summary
        ));

        let mut char_budget = 2_500usize;
        for pl in &snap.playlists {
            if char_budget == 0 {
                break;
            }
            let pl_matched = !hint_lower.is_empty() && hint_lower.contains(&pl.name.to_lowercase());
            let max_tracks = if pl_matched { 35 } else { 10 };
            let mut section = format!("* '{}'({}곡):\n", pl.name, pl.tracks.len());
            for t in pl.tracks.iter().take(max_tracks) {
                section.push_str("  ");
                section.push_str(&format_track_line(t));
                section.push('\n');
            }
            let sec_len = section.chars().count();
            if sec_len <= char_budget {
                out.push_str(&section);
                char_budget = char_budget.saturating_sub(sec_len);
            } else if pl_matched {
                let truncated: String = section.chars().take(char_budget).collect();
                out.push_str(&truncated);
                out.push('\n');
                break;
            }
        }
    }

    out.trim_end().to_string()
}

#[cfg(test)]
mod music_tests {
    use super::*;

    #[test]
    fn test_is_music_related_text() {
        assert!(is_music_related_text("내가 즐겨찾기 한 노래 뭐 있었지?"));
        assert!(is_music_related_text("내 플레이리스트에서 추천해줘"));
        assert!(is_music_related_text("Apple Music 보관함 확인"));
        assert!(!is_music_related_text("오늘 저녁 뭐 먹지?"));
        assert!(!is_music_related_text("5분 뒤에 알람 맞춰줘"));
    }

    #[test]
    fn test_parse_backup_filename_timestamp() {
        let parsed = parse_backup_filename_timestamp("dtok_chat_log_20261219_143022.json");
        assert!(parsed.is_some());
        assert_eq!(parsed.unwrap().format("%y.%m.%d").to_string(), "26.12.19");
        assert!(parse_backup_filename_timestamp("dtok_chat_log.json").is_none());
    }
}

pub fn build_compact_time_context(
    include_seconds: bool,
    include_session_gap: bool,
    include_alarms: bool,
) -> String {
    let now = Local::now();
    let weekdays = ["월", "화", "수", "목", "금", "토", "일"];
    let weekday_idx = now
        .format("%u")
        .to_string()
        .parse::<usize>()
        .unwrap_or(1)
        .saturating_sub(1);
    let weekday_str = weekdays.get(weekday_idx).unwrap_or(&"월");
    let time_fmt = if include_seconds { "%H:%M:%S" } else { "%H:%M" };

    let mut parts = vec![format!(
        "현재: {}({}) {}",
        now.format("%Y-%m-%d"),
        weekday_str,
        now.format(time_fmt)
    )];

    if include_session_gap {
        let start_time = get_start_time();
        let prev = load_session_info();
        if !prev.last_shutdown.is_empty() {
            if let Ok(last_end) =
                NaiveDateTime::parse_from_str(&prev.last_shutdown, "%Y-%m-%d %H:%M")
            {
                if let Some(dt) = last_end.and_local_timezone(Local).single() {
                    let gap_min = ((start_time.timestamp() - dt.timestamp()) / 60).max(0);
                    parts.push(format!("경과: 직전 종료 후 {}", format_duration(gap_min)));
                }
            }
        }
    }

    if include_alarms {
        let alarms = load_alarms();
        if !alarms.is_empty() {
            let list = alarms
                .iter()
                .map(|a| format!("{} {}", a.time, a.task))
                .collect::<Vec<_>>()
                .join(", ");
            parts.push(format!("알람: {}", list));
        }
    }

    parts.join(" | ")
}

pub fn build_time_context() -> String {
    build_compact_time_context(false, true, true)
}
