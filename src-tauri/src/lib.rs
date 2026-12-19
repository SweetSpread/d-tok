pub mod config;
pub mod llm;
pub mod music;
pub mod state_engine;
pub mod storage;
pub mod timers;

use chrono::Local;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::config::{
    AppConfig, CustomTheme, EmojiItem, MAX_RENDER_BUBBLES, build_theme_template_json,
    get_all_emojis, get_anthropic_api_key, get_emoji_data_url, get_gemini_api_key,
    get_openai_api_key, load_config, parse_theme_pack_json, sanitize_custom_theme, sanitize_min_p,
    sanitize_temperature, sanitize_theme_with_custom, sanitize_top_p, save_config,
    update_anthropic_api_key, update_gemini_api_key, update_openai_api_key,
};
use crate::llm::{LlmResult, execute_chat_turn};
use crate::music::{
    MusicLibraryStatus, clear_apple_music_library, get_music_library_status as fetch_music_status,
    sync_apple_music_library,
};
use crate::storage::{
    ChatMessage, UserProfile, append_chat_log, create_chat_backup, has_chat_backup,
    init_start_time, is_lora_starred, load_chat_log, load_profile, save_shutdown_time,
    toggle_lora_sample, update_chat_log_emotion, update_lora_sample_emotion,
};
use crate::timers::{start_background_timers, touch_activity};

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
    pub had_forgotten: bool,
    pub all_emojis: Vec<EmojiItem>,
    pub default_emotion: String,
}

#[tauri::command]
fn get_initial_data() -> InitialData {
    let profile = load_profile();
    let config = load_config();
    let (logs, had_forgotten) = load_chat_log();
    let has_backup = has_chat_backup();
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
        has_backup,
        had_forgotten,
        all_emojis,
        default_emotion: "grinning_face".to_string(),
    }
}

#[tauri::command]
async fn send_user_message(text: String, history: Vec<ChatMessage>) -> Result<LlmResult, String> {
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

    let result = execute_chat_turn(&current_history, false, false, None).await;

    // Append assistant reply to log only on non-error turns so transient errors don't pollute context
    if !result.is_error {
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
    let result = execute_chat_turn(&history, false, true, None).await;
    if !result.is_error {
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
    let result = execute_chat_turn(&history, true, false, None).await;
    if !result.is_error {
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
    let result = execute_chat_turn(&history, false, false, Some(&alarm_task)).await;
    if !result.is_error {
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
fn toggle_provider() -> AppConfig {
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

#[tauri::command]
fn create_backup() -> Result<String, String> {
    create_chat_backup()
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
    let resolved_theme = sanitize_theme_with_custom(&cfg.theme, &cfg.custom_themes);
    SettingsPayload {
        active_provider: cfg.active_provider,
        theme: resolved_theme,
        custom_themes: cfg.custom_themes,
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
        local_api_key: cfg.local.api_key,
        custom_presets: cfg.local.custom_presets,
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

    let home = std::env::var("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| crate::storage::get_data_dir());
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
    cfg.active_provider = settings.active_provider;
    let cleaned_custom_themes: Vec<CustomTheme> = settings
        .custom_themes
        .iter()
        .map(sanitize_custom_theme)
        .filter(|t| !t.id.is_empty())
        .take(20)
        .collect();
    cfg.custom_themes = cleaned_custom_themes;
    cfg.theme = sanitize_theme_with_custom(&settings.theme, &cfg.custom_themes);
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
    cfg.openai.api_key = settings.openai_api_key.clone();

    if !settings.claude_api_url.trim().is_empty() {
        cfg.claude.api_url = settings.claude_api_url;
    }
    if !settings.claude_model.trim().is_empty() {
        cfg.claude.model = settings.claude_model;
    }
    cfg.claude.api_key = settings.claude_api_key.clone();

    cfg.local.preset = settings.local_preset;
    cfg.local.api_url = settings.local_api_url;
    cfg.local.model = settings.local_model;
    cfg.local.api_key = settings.local_api_key;
    cfg.local.custom_presets = settings.custom_presets;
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
            toggle_provider,
            create_backup,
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
