pub mod config;
pub mod db;
pub mod llm;
pub mod music;
pub mod state_engine;
pub mod storage;
pub mod timers;
pub mod webhook;

use chrono::Local;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::config::{
    AppConfig, CustomTheme, EmojiItem, MAX_RENDER_BUBBLES, StorageConfig, WebhookConfig,
    build_theme_template_json, get_all_emojis, get_anthropic_api_key, get_custom_preset_api_key,
    get_dtok_database_url, get_emoji_data_url, get_gemini_api_key, get_local_api_key,
    get_openai_api_key, get_webhook_database_url, load_config, parse_theme_pack_json,
    remove_custom_preset_api_key, sanitize_custom_theme, sanitize_min_p, sanitize_storage_mode,
    sanitize_temperature, sanitize_theme_with_custom, sanitize_top_p,
    sanitize_webhook_tone_prompt, sanitize_webhook_transport, sanitize_webhook_visibility,
    save_config, update_anthropic_api_key, update_custom_preset_api_key, update_dtok_database_url,
    update_gemini_api_key, update_local_api_key, update_openai_api_key, update_webhook_database_url,
};
use crate::db::{
    MigrationSummary, migrate_json_to_postgres, reset_app_pool, test_app_db_connection,
    test_webhook_db_connection,
};
use crate::llm::{
    LlmResult, begin_request, cancel_active_request, execute_chat_turn, is_request_active,
};
use crate::music::{
    MusicLibraryStatus, clear_apple_music_library, get_music_library_status as fetch_music_status,
    sync_apple_music_library,
};
use crate::state_engine::load_internal_state_json;
use crate::storage::{
    BackupInfo, ChatMessage, UserProfile, append_chat_log, create_chat_backup, expand_tilde_path,
    get_backup_dir, get_backup_info as fetch_backup_info, get_user_home_dir, init_start_time,
    is_lora_starred, load_alarms_json, load_chat_log, load_chat_log_json_raw,
    load_conversation_context_json, load_lora_samples_json, load_memo_items_json,
    load_music_library_json, load_profile, load_profile_json, load_session_info_json,
    save_shutdown_time, toggle_lora_sample, update_chat_log_emotion, update_lora_sample_emotion,
};
use crate::timers::{start_background_timers, touch_activity};
use crate::webhook::{WebhookSendPayload, WebhookSendResult, send_webhook_mode_b};

// State to remember chat window size when toggling to mini mode
struct WindowState {
    saved_chat_width: f64,
    saved_chat_height: f64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct InitialData {
    pub profile: UserProfile,
    pub config: AppConfig,
    pub chat_history: Vec<ChatMessage>,
    pub total_chat_count: usize,
    pub has_backup: bool,
    pub last_backup_date: Option<String>,
    pub had_forgotten: bool,
    pub all_emojis: Vec<EmojiItem>,
    pub default_emotion: String,
    pub platform: String,
}

#[tauri::command]
fn get_initial_data() -> InitialData {
    let profile = load_profile();
    let config = load_config();
    let (logs, had_forgotten) = load_chat_log();
    let backup_info = fetch_backup_info();
    let total_chat_count = logs.len();

    let start_idx = if total_chat_count > MAX_RENDER_BUBBLES {
        total_chat_count - MAX_RENDER_BUBBLES
    } else {
        0
    };
    let chat_history = logs[start_idx..].to_vec();
    let all_emojis = get_all_emojis();

    InitialData {
        profile,
        config,
        chat_history,
        total_chat_count,
        has_backup: backup_info.has_backup,
        last_backup_date: backup_info.last_backup_date,
        had_forgotten,
        all_emojis,
        default_emotion: "grinning_face".to_string(),
        platform: std::env::consts::OS.to_string(),
    }
}

#[tauri::command]
async fn send_user_message(
    app: AppHandle,
    text: String,
    history: Vec<ChatMessage>,
) -> Result<LlmResult, String> {
    let clean = text.trim();
    if clean.is_empty() {
        return Err("메시지가 비어 있습니다.".to_string());
    }

    touch_activity();
    let now_str = Local::now().format("%Y-%m-%d %H:%M").to_string();

    // Append user message to log
    append_chat_log("user", clean, Some(&now_str), None);

    let mut current_history = history;
    let already_appended = current_history
        .last()
        .map(|m| m.role == "user" && m.content.trim() == clean)
        .unwrap_or(false);
    if !already_appended {
        current_history.push(ChatMessage {
            role: "user".to_string(),
            content: clean.to_string(),
            timestamp: now_str.clone(),
            emotion: None,
        });
    }

    let request_gen = begin_request();
    let result = execute_chat_turn(
        &current_history,
        false,
        false,
        None,
        Some(app),
        request_gen,
    )
    .await;

    // Append assistant reply to log only on non-error, non-cancelled turns
    if !result.is_error && !result.cancelled && is_request_active(request_gen) {
        let res_emotion = result.emotion.as_deref().unwrap_or("grinning_face");
        append_chat_log(
            "assistant",
            &result.reply,
            Some(&now_str),
            Some(res_emotion),
        );
    }

    Ok(result)
}

#[tauri::command]
async fn trigger_greeting_turn(history: Vec<ChatMessage>) -> Result<LlmResult, String> {
    let request_gen = begin_request();
    let result = execute_chat_turn(&history, false, true, None, None, request_gen).await;
    if !result.is_error && !result.cancelled && is_request_active(request_gen) {
        let now_str = Local::now().format("%Y-%m-%d %H:%M").to_string();
        let res_emotion = result.emotion.as_deref().unwrap_or("grinning_face");
        append_chat_log(
            "assistant",
            &result.reply,
            Some(&now_str),
            Some(res_emotion),
        );
    }
    Ok(result)
}

#[tauri::command]
async fn trigger_idle_turn(history: Vec<ChatMessage>) -> Result<LlmResult, String> {
    let request_gen = begin_request();
    let result = execute_chat_turn(&history, true, false, None, None, request_gen).await;
    if !result.is_error && !result.cancelled && is_request_active(request_gen) {
        let now_str = Local::now().format("%Y-%m-%d %H:%M").to_string();
        let res_emotion = result.emotion.as_deref().unwrap_or("grinning_face");
        append_chat_log(
            "assistant",
            &result.reply,
            Some(&now_str),
            Some(res_emotion),
        );
    }
    Ok(result)
}

#[tauri::command]
async fn trigger_alarm_turn(
    history: Vec<ChatMessage>,
    alarm_task: String,
) -> Result<LlmResult, String> {
    let request_gen = begin_request();
    let result =
        execute_chat_turn(&history, false, false, Some(&alarm_task), None, request_gen).await;
    if !result.is_error && !result.cancelled && is_request_active(request_gen) {
        let now_str = Local::now().format("%Y-%m-%d %H:%M").to_string();
        let res_emotion = result.emotion.as_deref().unwrap_or("grinning_face");
        append_chat_log(
            "assistant",
            &result.reply,
            Some(&now_str),
            Some(res_emotion),
        );
    }
    Ok(result)
}

#[tauri::command]
fn cancel_active_chat_request() -> u64 {
    cancel_active_request()
}

#[tauri::command]
fn toggle_provider() -> AppConfig {
    cancel_active_request();
    let mut cfg = load_config();
    let next = match cfg.active_provider.as_str() {
        "cloud" | "gemini" => "openai",
        "openai" => "claude",
        "claude" => "local",
        "local" => "gemini",
        _ => "gemini",
    };
    cfg.active_provider = next.to_string();
    save_config(&cfg);
    cfg
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CreateBackupResponse {
    pub filename: String,
    pub backup_info: BackupInfo,
}

#[tauri::command]
fn create_backup() -> Result<CreateBackupResponse, String> {
    let filename = create_chat_backup()?;
    let backup_info = fetch_backup_info();
    Ok(CreateBackupResponse {
        filename,
        backup_info,
    })
}

#[tauri::command]
fn get_backup_info() -> BackupInfo {
    fetch_backup_info()
}

#[tauri::command]
fn set_backup_dir(dir: String) -> Result<BackupInfo, String> {
    let trimmed = dir.trim();
    let mut cfg = load_config();
    if trimmed.is_empty() {
        cfg.backup_dir = String::new();
        save_config(&cfg);
        return Ok(fetch_backup_info());
    }

    let expanded = expand_tilde_path(trimmed);
    if expanded == crate::storage::get_default_backup_dir() {
        cfg.backup_dir = String::new();
        save_config(&cfg);
        return Ok(fetch_backup_info());
    }
    std::fs::create_dir_all(&expanded).map_err(|e| {
        format!(
            "백업 폴더를 생성/접근할 수 없습니다 ({}): {}",
            expanded.display(),
            e
        )
    })?;
    if !expanded.is_dir() {
        return Err("선택한 경로가 폴더가 아닙니다.".to_string());
    }

    cfg.backup_dir = expanded.to_string_lossy().to_string();
    save_config(&cfg);
    Ok(fetch_backup_info())
}

#[tauri::command]
async fn pick_backup_dir() -> Result<Option<BackupInfo>, String> {
    let picked = tokio::task::spawn_blocking(|| -> Result<Option<String>, String> {
        #[cfg(target_os = "macos")]
        {
            let output = std::process::Command::new("osascript")
                .args([
                    "-e",
                    r#"POSIX path of (choose folder with prompt "d-tok 대화 백업 폴더를 선택하세요")"#,
                ])
                .output()
                .map_err(|e| format!("폴더 선택 창을 열지 못했습니다: {}", e))?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                if stderr.contains("-128") || stderr.to_lowercase().contains("user canceled") {
                    return Ok(None);
                }
                return Err(format!("폴더 선택 오류: {}", stderr.trim()));
            }

            let path = String::from_utf8_lossy(&output.stdout)
                .trim()
                .trim_end_matches('/')
                .to_string();
            if path.is_empty() {
                Ok(None)
            } else {
                Ok(Some(path))
            }
        }

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;

            let ps_script = concat!(
                "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; ",
                "Add-Type -AssemblyName System.Windows.Forms; ",
                "$dlg = New-Object System.Windows.Forms.FolderBrowserDialog; ",
                "$dlg.Description = 'd-tok 대화 백업 폴더를 선택하세요'; ",
                "if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { ",
                "Write-Output $dlg.SelectedPath }"
            );
            let output = std::process::Command::new("powershell")
                .args(["-NoProfile", "-STA", "-Command", ps_script])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| format!("폴더 선택 창을 열지 못했습니다: {}", e))?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(format!("폴더 선택 오류: {}", stderr.trim()));
            }

            let path = String::from_utf8_lossy(&output.stdout)
                .trim()
                .trim_end_matches(['\\', '/'])
                .to_string();
            if path.is_empty() {
                Ok(None)
            } else {
                Ok(Some(path))
            }
        }

        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let output = std::process::Command::new("zenity")
                .args([
                    "--file-selection",
                    "--directory",
                    "--title=d-tok 대화 백업 폴더를 선택하세요",
                ])
                .output()
                .map_err(|_| {
                    "폴더 선택 창을 열지 못했습니다. 아래 입력칸에 폴더 경로를 직접 입력해 적용해 주세요."
                        .to_string()
                })?;

            if !output.status.success() {
                return Ok(None);
            }

            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if path.is_empty() {
                Ok(None)
            } else {
                Ok(Some(path))
            }
        }
    })
    .await
    .map_err(|e| format!("폴더 선택 작업 오류: {}", e))??;

    match picked {
        Some(path) => set_backup_dir(path).map(Some),
        None => Ok(None),
    }
}

#[tauri::command]
fn open_backup_dir() -> Result<String, String> {
    let dir = get_backup_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("백업 폴더를 열 수 없습니다: {}", e))?;

    #[cfg(target_os = "macos")]
    std::process::Command::new("open")
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("Finder에서 폴더를 열지 못했습니다: {}", e))?;

    #[cfg(target_os = "windows")]
    std::process::Command::new("explorer")
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("탐색기에서 폴더를 열지 못했습니다: {}", e))?;

    #[cfg(all(unix, not(target_os = "macos")))]
    std::process::Command::new("xdg-open")
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("파일 관리자에서 폴더를 열지 못했습니다: {}", e))?;

    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
fn check_lora_starred(reply: String, timestamp: String) -> bool {
    is_lora_starred(&reply, &timestamp)
}

#[derive(Serialize)]
pub struct LoraToggleResponse {
    pub starred: bool,
    pub total_count: usize,
}

#[tauri::command]
fn toggle_lora(
    context_messages: Vec<ChatMessage>,
    reply: String,
    emotion: Option<String>,
    timestamp: String,
) -> LoraToggleResponse {
    let (starred, total_count) =
        toggle_lora_sample(&context_messages, &reply, emotion.as_deref(), &timestamp);
    LoraToggleResponse {
        starred,
        total_count,
    }
}

#[tauri::command]
fn update_message_emotion(reply: String, timestamp: String, new_emotion: String) {
    update_chat_log_emotion(&reply, &timestamp, &new_emotion);
    update_lora_sample_emotion(&reply, &timestamp, &new_emotion);
}

#[tauri::command]
fn get_emoji(name: String) -> Option<String> {
    get_emoji_data_url(&name)
}

#[tauri::command]
fn resize_window_for_mode(
    window: WebviewWindow,
    mode: String,
    state: tauri::State<'_, Mutex<WindowState>>,
) -> Result<(), String> {
    let mut ws = state.lock().map_err(|e| e.to_string())?;

    // Always ensure unmaximized, non-fullscreen, and shadowless state
    let _ = window.unmaximize();
    let _ = window.set_fullscreen(false);
    let _ = window.set_shadow(false);

    if mode == "mini" {
        // Save current window size if in chat mode
        if let Ok(size) = window.inner_size() {
            let scale_factor = window.scale_factor().unwrap_or(1.0);
            let logical_w = size.width as f64 / scale_factor;
            let logical_h = size.height as f64 / scale_factor;
            if logical_w >= 400.0 && logical_w <= 850.0 && logical_h >= 400.0 && logical_h <= 950.0
            {
                ws.saved_chat_width = logical_w;
                ws.saved_chat_height = logical_h;
            }
        }
        let _ = window.set_min_size(Some(tauri::Size::Logical(tauri::LogicalSize {
            width: 200.0,
            height: 150.0,
        })));
        let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize {
            width: 320.0,
            height: 380.0,
        }));
    } else {
        // Restore saved chat size clamped to standard desktop dimensions
        let target_w = ws.saved_chat_width.clamp(480.0, 680.0);
        let target_h = ws.saved_chat_height.clamp(480.0, 750.0);
        let _ = window.set_min_size(Some(tauri::Size::Logical(tauri::LogicalSize {
            width: 380.0,
            height: 400.0,
        })));
        let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize {
            width: target_w,
            height: target_h,
        }));
    }
    Ok(())
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SettingsPayload {
    pub active_provider: String,
    #[serde(default = "crate::config::default_theme")]
    pub theme: String,
    #[serde(default)]
    pub custom_themes: Vec<CustomTheme>,
    #[serde(default)]
    pub backup_dir: String,
    #[serde(default)]
    pub storage_mode: String,
    #[serde(default)]
    pub dtok_database_url: String,
    #[serde(default)]
    pub webhook_enabled: bool,
    #[serde(default)]
    pub webhook_transport: String,
    #[serde(default)]
    pub webhook_use_app_db: bool,
    #[serde(default)]
    pub webhook_endpoint_url: String,
    #[serde(default)]
    pub webhook_database_url: String,
    #[serde(default)]
    pub webhook_visibility: String,
    #[serde(default)]
    pub webhook_tone_prompt: String,
    #[serde(default = "crate::config::default_temperature")]
    pub temperature: f64,
    #[serde(default = "crate::config::default_top_p")]
    pub top_p: f64,
    #[serde(default = "crate::config::default_min_p")]
    pub min_p: f64,
    // Gemini
    pub cloud_api_url: String,
    pub cloud_primary_model: String,
    pub cloud_fallback_model: String,
    pub gemini_api_key: String,
    // OpenAI / ChatGPT
    #[serde(default)]
    pub openai_api_url: String,
    #[serde(default)]
    pub openai_model: String,
    #[serde(default)]
    pub openai_api_key: String,
    // Claude / Anthropic
    #[serde(default)]
    pub claude_api_url: String,
    #[serde(default)]
    pub claude_model: String,
    #[serde(default)]
    pub claude_api_key: String,
    // Local
    pub local_preset: String,
    pub local_api_url: String,
    pub local_model: String,
    pub local_api_key: String,
    pub custom_presets: Vec<crate::config::CustomPreset>,
}

#[tauri::command]
fn get_settings() -> SettingsPayload {
    let cfg = load_config();
    let gemini_key = get_gemini_api_key();
    let openai_key = get_openai_api_key(Some(&cfg.openai));
    let claude_key = get_anthropic_api_key(Some(&cfg.claude));
    let local_key = get_local_api_key(Some(&cfg.local));
    let hydrated_presets = cfg
        .local
        .custom_presets
        .into_iter()
        .map(|mut cp| {
            cp.api_key = get_custom_preset_api_key(&cp.id, &cp.api_key);
            cp
        })
        .collect();
    let resolved_theme = sanitize_theme_with_custom(&cfg.theme, &cfg.custom_themes);
    SettingsPayload {
        active_provider: cfg.active_provider,
        theme: resolved_theme,
        custom_themes: cfg.custom_themes,
        backup_dir: cfg.backup_dir,
        storage_mode: sanitize_storage_mode(&cfg.storage.mode),
        dtok_database_url: get_dtok_database_url(),
        webhook_enabled: cfg.webhook.enabled,
        webhook_transport: sanitize_webhook_transport(&cfg.webhook.transport),
        webhook_use_app_db: cfg.webhook.use_app_db,
        webhook_endpoint_url: cfg.webhook.endpoint_url,
        webhook_database_url: get_webhook_database_url(),
        webhook_visibility: sanitize_webhook_visibility(&cfg.webhook.visibility),
        webhook_tone_prompt: sanitize_webhook_tone_prompt(&cfg.webhook.tone_prompt),
        temperature: sanitize_temperature(cfg.temperature),
        top_p: sanitize_top_p(cfg.top_p),
        min_p: sanitize_min_p(cfg.min_p),
        cloud_api_url: cfg.cloud.api_url,
        cloud_primary_model: cfg.cloud.primary_model,
        cloud_fallback_model: cfg.cloud.fallback_model,
        gemini_api_key: gemini_key,
        openai_api_url: cfg.openai.api_url,
        openai_model: cfg.openai.model,
        openai_api_key: openai_key,
        claude_api_url: cfg.claude.api_url,
        claude_model: cfg.claude.model,
        claude_api_key: claude_key,
        local_preset: cfg.local.preset,
        local_api_url: cfg.local.api_url,
        local_model: cfg.local.model,
        local_api_key: local_key,
        custom_presets: hydrated_presets,
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SamplingParamsPayload {
    pub temperature: f64,
    pub top_p: f64,
    pub min_p: f64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CustomThemeMutationResult {
    pub theme: String,
    pub custom_themes: Vec<CustomTheme>,
    #[serde(default)]
    pub applied_name: String,
}

#[tauri::command]
fn set_theme(theme: String) -> String {
    let mut cfg = load_config();
    let clean = sanitize_theme_with_custom(&theme, &cfg.custom_themes);
    cfg.theme = clean.clone();
    save_config(&cfg);
    clean
}

#[tauri::command]
fn export_theme_template(base_theme: Option<String>) -> Result<String, String> {
    let cfg = load_config();
    let base = base_theme.unwrap_or_else(|| cfg.theme.clone());
    let json_content = build_theme_template_json(&base, &cfg.custom_themes);

    let home = get_user_home_dir();
    let downloads_dir = home.join("Downloads");
    let target_dir = if downloads_dir.exists() {
        downloads_dir
    } else {
        let desktop_dir = home.join("Desktop");
        if desktop_dir.exists() {
            desktop_dir
        } else {
            crate::storage::get_data_dir()
        }
    };

    let target_path = target_dir.join("d-tok-theme-template.dtoktheme");
    std::fs::write(&target_path, json_content)
        .map_err(|e| format!("테마 템플릿 저장에 실패했습니다: {}", e))?;

    Ok(target_path.to_string_lossy().to_string())
}

#[tauri::command]
fn import_theme_file(json_content: String) -> Result<CustomThemeMutationResult, String> {
    let mut cleaned = parse_theme_pack_json(&json_content)?;
    if cleaned.id.is_empty() {
        cleaned.id = format!("theme-{}", Local::now().timestamp_millis());
    }

    let mut cfg = load_config();
    if let Some(existing) = cfg.custom_themes.iter_mut().find(|t| t.id == cleaned.id) {
        *existing = cleaned.clone();
    } else {
        if cfg.custom_themes.len() >= 20 {
            return Err("사용자 테마는 최대 20개까지 저장할 수 있습니다.".to_string());
        }
        cfg.custom_themes.push(cleaned.clone());
    }

    cfg.theme = format!("custom:{}", cleaned.id);
    save_config(&cfg);
    Ok(CustomThemeMutationResult {
        theme: cfg.theme,
        custom_themes: cfg.custom_themes,
        applied_name: cleaned.name,
    })
}

#[tauri::command]
fn save_custom_theme(custom_theme: CustomTheme) -> Result<CustomThemeMutationResult, String> {
    let mut cleaned = sanitize_custom_theme(&custom_theme);
    if cleaned.id.is_empty() {
        cleaned.id = format!("theme-{}", Local::now().timestamp_millis());
    }

    let mut cfg = load_config();
    if let Some(existing) = cfg.custom_themes.iter_mut().find(|t| t.id == cleaned.id) {
        *existing = cleaned.clone();
    } else {
        if cfg.custom_themes.len() >= 20 {
            return Err("사용자 테마는 최대 20개까지 저장할 수 있습니다.".to_string());
        }
        cfg.custom_themes.push(cleaned.clone());
    }

    cfg.theme = format!("custom:{}", cleaned.id);
    save_config(&cfg);
    Ok(CustomThemeMutationResult {
        theme: cfg.theme,
        custom_themes: cfg.custom_themes,
        applied_name: cleaned.name,
    })
}

#[tauri::command]
fn delete_custom_theme(id: String) -> CustomThemeMutationResult {
    let target_id = id.trim();
    let mut cfg = load_config();
    cfg.custom_themes.retain(|t| t.id != target_id);
    cfg.theme = sanitize_theme_with_custom(&cfg.theme, &cfg.custom_themes);
    save_config(&cfg);
    CustomThemeMutationResult {
        theme: cfg.theme,
        custom_themes: cfg.custom_themes,
        applied_name: String::new(),
    }
}

#[tauri::command]
fn set_storage_config(mode: String, database_url: String) -> Result<StorageConfig, String> {
    let clean_mode = sanitize_storage_mode(&mode);
    let clean_url = database_url.trim();
    if clean_mode == "postgres" {
        if clean_url.is_empty() {
            return Err("PostgreSQL 모드에서는 Connection String을 입력해 주세요.".to_string());
        }
        if !(clean_url.starts_with("postgres://") || clean_url.starts_with("postgresql://")) {
            return Err(
                "Connection String은 postgres:// 또는 postgresql:// 로 시작해야 합니다."
                    .to_string(),
            );
        }
    }

    update_dtok_database_url(clean_url);
    reset_app_pool();

    let mut cfg = load_config();
    cfg.storage.mode = clean_mode;
    save_config(&cfg);
    Ok(cfg.storage)
}

#[tauri::command]
async fn test_app_db(database_url: String) -> Result<String, String> {
    let target = if database_url.trim().is_empty() {
        get_dtok_database_url()
    } else {
        database_url
    };
    test_app_db_connection(target).await
}

#[tauri::command]
async fn migrate_json_to_db(database_url: String) -> Result<MigrationSummary, String> {
    let target = if database_url.trim().is_empty() {
        get_dtok_database_url()
    } else {
        database_url
    };
    let chat_logs = load_chat_log_json_raw();
    let memos = load_memo_items_json();
    let alarms = load_alarms_json();
    let lora_samples = load_lora_samples_json();
    let profile = load_profile_json();
    let state = load_internal_state_json();
    let context = load_conversation_context_json();
    let session = load_session_info_json();
    let music_library = load_music_library_json();

    migrate_json_to_postgres(
        target,
        chat_logs,
        memos,
        alarms,
        lora_samples,
        profile,
        state,
        context,
        session,
        music_library,
    )
    .await
}

#[tauri::command]
async fn test_webhook_db(use_app_db: bool, database_url: String) -> Result<String, String> {
    let target = if use_app_db {
        get_dtok_database_url()
    } else if database_url.trim().is_empty() {
        get_webhook_database_url()
    } else {
        database_url
    };
    test_webhook_db_connection(target).await
}

#[tauri::command]
fn set_webhook_config(
    enabled: bool,
    endpoint_url: String,
    visibility: String,
    tone_prompt: Option<String>,
    transport: Option<String>,
    use_app_db: Option<bool>,
    database_url: Option<String>,
) -> WebhookConfig {
    let mut cfg = load_config();
    cfg.webhook.enabled = enabled;
    cfg.webhook.endpoint_url = endpoint_url.trim().to_string();
    cfg.webhook.visibility = sanitize_webhook_visibility(&visibility);
    if let Some(tp) = tone_prompt {
        cfg.webhook.tone_prompt = sanitize_webhook_tone_prompt(&tp);
    }
    if let Some(tr) = transport {
        cfg.webhook.transport = sanitize_webhook_transport(&tr);
    }
    if let Some(reuse) = use_app_db {
        cfg.webhook.use_app_db = reuse;
    }
    if let Some(db_url) = database_url {
        update_webhook_database_url(&db_url);
    }
    save_config(&cfg);
    cfg.webhook
}

#[tauri::command]
async fn send_webhook_inbox(payload: WebhookSendPayload) -> Result<WebhookSendResult, String> {
    send_webhook_mode_b(payload).await
}

#[tauri::command]
fn set_temperature(temperature: f64) -> f64 {
    let clean = sanitize_temperature(temperature);
    let mut cfg = load_config();
    cfg.temperature = clean;
    save_config(&cfg);
    clean
}

#[tauri::command]
fn set_sampling_params(temperature: f64, top_p: f64, min_p: f64) -> SamplingParamsPayload {
    let clean_temp = sanitize_temperature(temperature);
    let clean_top_p = sanitize_top_p(top_p);
    let clean_min_p = sanitize_min_p(min_p);
    let mut cfg = load_config();
    cfg.temperature = clean_temp;
    cfg.top_p = clean_top_p;
    cfg.min_p = clean_min_p;
    save_config(&cfg);
    SamplingParamsPayload {
        temperature: clean_temp,
        top_p: clean_top_p,
        min_p: clean_min_p,
    }
}

#[tauri::command]
fn save_settings(settings: SettingsPayload) -> AppConfig {
    let mut cfg = load_config();
    let provider_changed = cfg.active_provider != settings.active_provider;
    cfg.active_provider = settings.active_provider;
    if provider_changed {
        cancel_active_request();
    }
    let cleaned_custom_themes: Vec<CustomTheme> = settings
        .custom_themes
        .iter()
        .map(sanitize_custom_theme)
        .filter(|t| !t.id.is_empty())
        .take(20)
        .collect();
    cfg.custom_themes = cleaned_custom_themes;
    cfg.theme = sanitize_theme_with_custom(&settings.theme, &cfg.custom_themes);
    let trimmed_backup = settings.backup_dir.trim();
    if trimmed_backup.is_empty() {
        cfg.backup_dir = String::new();
    } else {
        let expanded = expand_tilde_path(trimmed_backup);
        if expanded == crate::storage::get_default_backup_dir() {
            cfg.backup_dir = String::new();
        } else if std::fs::create_dir_all(&expanded).is_ok() && expanded.is_dir() {
            cfg.backup_dir = expanded.to_string_lossy().to_string();
        }
    }
    cfg.storage.mode = sanitize_storage_mode(&settings.storage_mode);
    if !settings.dtok_database_url.trim().is_empty() || cfg.storage.mode == "json" {
        if !settings.dtok_database_url.trim().is_empty() {
            update_dtok_database_url(&settings.dtok_database_url);
            reset_app_pool();
        }
    }
    cfg.webhook.enabled = settings.webhook_enabled;
    cfg.webhook.transport = sanitize_webhook_transport(&settings.webhook_transport);
    cfg.webhook.use_app_db = settings.webhook_use_app_db;
    cfg.webhook.endpoint_url = settings.webhook_endpoint_url.trim().to_string();
    if !settings.webhook_database_url.trim().is_empty() {
        update_webhook_database_url(&settings.webhook_database_url);
    }
    cfg.webhook.visibility = sanitize_webhook_visibility(&settings.webhook_visibility);
    cfg.webhook.tone_prompt = sanitize_webhook_tone_prompt(&settings.webhook_tone_prompt);
    cfg.temperature = sanitize_temperature(settings.temperature);
    cfg.top_p = sanitize_top_p(settings.top_p);
    cfg.min_p = sanitize_min_p(settings.min_p);
    cfg.cloud.api_url = settings.cloud_api_url;
    cfg.cloud.primary_model = settings.cloud_primary_model;
    cfg.cloud.fallback_model = settings.cloud_fallback_model;

    if !settings.openai_api_url.trim().is_empty() {
        cfg.openai.api_url = settings.openai_api_url;
    }
    if !settings.openai_model.trim().is_empty() {
        cfg.openai.model = settings.openai_model;
    }
    cfg.openai.api_key.clear();

    if !settings.claude_api_url.trim().is_empty() {
        cfg.claude.api_url = settings.claude_api_url;
    }
    if !settings.claude_model.trim().is_empty() {
        cfg.claude.model = settings.claude_model;
    }
    cfg.claude.api_key.clear();

    let prev_preset_ids: Vec<String> = cfg
        .local
        .custom_presets
        .iter()
        .map(|p| p.id.clone())
        .collect();
    let next_preset_ids: Vec<String> = settings
        .custom_presets
        .iter()
        .map(|p| p.id.clone())
        .collect();
    for old_id in prev_preset_ids {
        if !next_preset_ids.contains(&old_id) {
            remove_custom_preset_api_key(&old_id);
        }
    }

    let mut sanitized_presets = Vec::with_capacity(settings.custom_presets.len());
    for mut preset in settings.custom_presets {
        update_custom_preset_api_key(&preset.id, &preset.api_key);
        preset.api_key.clear();
        sanitized_presets.push(preset);
    }

    cfg.local.preset = settings.local_preset;
    cfg.local.api_url = settings.local_api_url;
    cfg.local.model = settings.local_model;
    cfg.local.api_key.clear();
    cfg.local.custom_presets = sanitized_presets;
    save_config(&cfg);

    if !settings.gemini_api_key.trim().is_empty() {
        update_gemini_api_key(&settings.gemini_api_key);
    }
    if !settings.openai_api_key.trim().is_empty() {
        update_openai_api_key(&settings.openai_api_key);
    }
    if !settings.claude_api_key.trim().is_empty() {
        update_anthropic_api_key(&settings.claude_api_key);
    }
    update_local_api_key(&settings.local_api_key);

    cfg
}

#[tauri::command]
fn get_music_library_status() -> MusicLibraryStatus {
    fetch_music_status()
}

#[tauri::command]
async fn sync_apple_music() -> Result<MusicLibraryStatus, String> {
    tokio::task::spawn_blocking(sync_apple_music_library)
        .await
        .map_err(|e| format!("동기화 작업 오류: {}", e))?
}

#[tauri::command]
fn clear_apple_music() -> Result<MusicLibraryStatus, String> {
    clear_apple_music_library()
}

#[tauri::command]
fn start_dragging(window: WebviewWindow) -> Result<(), String> {
    window.start_dragging().map_err(|e| e.to_string())
}

#[tauri::command]
fn minimize_window(window: WebviewWindow) -> Result<(), String> {
    window.minimize().map_err(|e| e.to_string())
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    save_shutdown_time();
    app.exit(0);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_start_time();

    let initial_window_state = Mutex::new(WindowState {
        saved_chat_width: 540.0,
        saved_chat_height: 600.0,
    });

    tauri::Builder::default()
        .manage(initial_window_state)
        .setup(|app| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_shadow(false);
            }
            start_background_timers(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_initial_data,
            send_user_message,
            trigger_greeting_turn,
            trigger_idle_turn,
            trigger_alarm_turn,
            cancel_active_chat_request,
            toggle_provider,
            create_backup,
            get_backup_info,
            set_backup_dir,
            pick_backup_dir,
            open_backup_dir,
            check_lora_starred,
            toggle_lora,
            update_message_emotion,
            get_emoji,
            resize_window_for_mode,
            get_settings,
            set_theme,
            save_custom_theme,
            export_theme_template,
            import_theme_file,
            delete_custom_theme,
            set_storage_config,
            test_app_db,
            migrate_json_to_db,
            test_webhook_db,
            set_webhook_config,
            send_webhook_inbox,
            set_temperature,
            set_sampling_params,
            save_settings,
            get_music_library_status,
            sync_apple_music,
            clear_apple_music,
            start_dragging,
            minimize_window,
            quit_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
