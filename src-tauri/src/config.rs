use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const RETENTION_DAYS: i64 = 20;
pub const MAX_RENDER_BUBBLES: usize = 150;
pub const IDLE_MINUTES: u64 = 30;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudConfig {
    pub api_url: String,
    pub primary_model: String,
    pub fallback_model: String,
}

impl Default for CloudConfig {
    fn default() -> Self {
        Self {
            api_url: "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"
                .to_string(),
            primary_model: "gemini-3.5-flash-lite".to_string(),
            fallback_model: "gemini-3.5-flash".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAiConfig {
    #[serde(default = "default_openai_url")]
    pub api_url: String,
    #[serde(default = "default_openai_model")]
    pub model: String,
    #[serde(default)]
    pub api_key: String,
}

fn default_openai_url() -> String {
    "https://api.openai.com/v1/chat/completions".to_string()
}

fn default_openai_model() -> String {
    "gpt-4o-mini".to_string()
}

impl Default for OpenAiConfig {
    fn default() -> Self {
        Self {
            api_url: default_openai_url(),
            model: default_openai_model(),
            api_key: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaudeConfig {
    #[serde(default = "default_claude_url")]
    pub api_url: String,
    #[serde(default = "default_claude_model")]
    pub model: String,
    #[serde(default)]
    pub api_key: String,
}

fn default_claude_url() -> String {
    "https://api.anthropic.com/v1/messages".to_string()
}

fn default_claude_model() -> String {
    "claude-3-5-haiku-20241022".to_string()
}

impl Default for ClaudeConfig {
    fn default() -> Self {
        Self {
            api_url: default_claude_url(),
            model: default_claude_model(),
            api_key: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomPreset {
    pub id: String,
    pub name: String,
    pub api_url: String,
    pub model: String,
    pub api_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalConfig {
    pub api_url: String,
    pub model: String,
    pub api_key: String,
    #[serde(default = "default_local_preset")]
    pub preset: String,
    #[serde(default)]
    pub custom_presets: Vec<CustomPreset>,
}

fn default_local_preset() -> String {
    "mlx".to_string()
}

impl Default for LocalConfig {
    fn default() -> Self {
        Self {
            api_url: "http://localhost:8080/v1/chat/completions".to_string(),
            model: "mlx-community/gemma-4-31b-6bit".to_string(),
            api_key: "not-needed".to_string(),
            preset: "mlx".to_string(),
            custom_presets: Vec::new(),
        }
    }
}

pub fn default_temperature() -> f64 {
    0.7
}

pub fn sanitize_temperature(val: f64) -> f64 {
    if !val.is_finite() {
        return default_temperature();
    }
    (val.clamp(0.0, 2.0) * 100.0).round() / 100.0
}

pub fn default_top_p() -> f64 {
    0.9
}

pub fn sanitize_top_p(val: f64) -> f64 {
    if !val.is_finite() {
        return default_top_p();
    }
    (val.clamp(0.05, 1.0) * 100.0).round() / 100.0
}

pub fn default_min_p() -> f64 {
    0.05
}

pub fn sanitize_min_p(val: f64) -> f64 {
    if !val.is_finite() {
        return default_min_p();
    }
    (val.clamp(0.0, 0.5) * 100.0).round() / 100.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub active_provider: String, // "gemini" / "cloud", "openai", "claude", "local"
    #[serde(default = "default_temperature")]
    pub temperature: f64,
    #[serde(default = "default_top_p")]
    pub top_p: f64,
    #[serde(default = "default_min_p")]
    pub min_p: f64,
    #[serde(default)]
    pub cloud: CloudConfig,
    #[serde(default)]
    pub openai: OpenAiConfig,
    #[serde(default)]
    pub claude: ClaudeConfig,
    #[serde(default)]
    pub local: LocalConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            active_provider: "cloud".to_string(),
            temperature: default_temperature(),
            top_p: default_top_p(),
            min_p: default_min_p(),
            cloud: CloudConfig::default(),
            openai: OpenAiConfig::default(),
            claude: ClaudeConfig::default(),
            local: LocalConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmojiItem {
    pub name: String,
    pub data_url: String,
}

pub use crate::storage::get_data_dir;

pub fn get_emoji_dir() -> PathBuf {
    // 1. 개발 환경 (cargo run 실행 시 상대 경로)
    for rel in ["./emojis", "../emojis"] {
        let p = PathBuf::from(rel);
        if p.exists() {
            return p;
        }
    }

    // 2. 배포 번들 (.app 실행 시: d-tok.app/Contents/MacOS/d-tok -> ../Resources/emojis)
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(macos_dir) = exe_path.parent() {
            for rel in ["../Resources/_up_/emojis", "../Resources/emojis"] {
                let res_emojis = macos_dir.join(rel);
                if res_emojis.exists() {
                    return res_emojis;
                }
            }
        }
    }

    PathBuf::from("./emojis")
}

pub fn get_config_path() -> PathBuf {
    get_data_dir().join("dtok_config.json")
}

pub fn get_env_path() -> PathBuf {
    for rel in [".env", "../.env"] {
        let p = Path::new(rel);
        if p.exists() {
            return p.to_path_buf();
        }
    }
    crate::storage::get_app_root_dir().join(".env")
}

fn load_env_candidates() {
    let _ = dotenvy::from_path(Path::new(".env"));
    let _ = dotenvy::from_path(Path::new("../.env"));
    let _ = dotenvy::from_path(get_env_path());
}

pub fn get_gemini_api_key() -> String {
    if let Ok(key) = std::env::var("GEMINI_API_KEY") {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    load_env_candidates();
    std::env::var("GEMINI_API_KEY")
        .unwrap_or_default()
        .trim()
        .to_string()
}

pub fn get_api_key() -> String {
    get_gemini_api_key()
}

pub fn get_openai_api_key(cfg: Option<&OpenAiConfig>) -> String {
    if let Ok(key) = std::env::var("OPENAI_API_KEY") {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    load_env_candidates();
    if let Ok(key) = std::env::var("OPENAI_API_KEY") {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Some(c) = cfg {
        let trimmed = c.api_key.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    String::new()
}

pub fn get_anthropic_api_key(cfg: Option<&ClaudeConfig>) -> String {
    if let Ok(key) = std::env::var("ANTHROPIC_API_KEY") {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    load_env_candidates();
    if let Ok(key) = std::env::var("ANTHROPIC_API_KEY") {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Some(c) = cfg {
        let trimmed = c.api_key.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    String::new()
}

fn update_env_file_key(var_name: &str, clean_key: &str) {
    let env_path = get_env_path();
    if let Some(parent) = env_path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let prefix = format!("{}=", var_name);
    let existing = fs::read_to_string(&env_path).unwrap_or_default();
    let mut found = false;
    let mut lines = Vec::new();

    for line in existing.lines() {
        if line.starts_with(&prefix) {
            lines.push(format!("{}{}", prefix, clean_key));
            found = true;
        } else {
            lines.push(line.to_string());
        }
    }
    if !found {
        lines.push(format!("{}{}", prefix, clean_key));
    }

    let mut output = lines.join("\n");
    output.push('\n');
    let _ = fs::write(&env_path, output);
}

pub fn update_gemini_api_key(new_key: &str) {
    let clean = new_key.trim();
    if clean.is_empty() {
        return;
    }
    unsafe {
        std::env::set_var("GEMINI_API_KEY", clean);
    }
    update_env_file_key("GEMINI_API_KEY", clean);
}

pub fn update_api_key(new_key: &str) {
    update_gemini_api_key(new_key);
}

pub fn update_openai_api_key(new_key: &str) {
    let clean = new_key.trim();
    if clean.is_empty() {
        return;
    }
    unsafe {
        std::env::set_var("OPENAI_API_KEY", clean);
    }
    update_env_file_key("OPENAI_API_KEY", clean);
}

pub fn update_anthropic_api_key(new_key: &str) {
    let clean = new_key.trim();
    if clean.is_empty() {
        return;
    }
    unsafe {
        std::env::set_var("ANTHROPIC_API_KEY", clean);
    }
    update_env_file_key("ANTHROPIC_API_KEY", clean);
}

pub fn load_config() -> AppConfig {
    let path = get_config_path();
    if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<AppConfig>(&content) {
                return cfg;
            }
        }
    }
    let default_cfg = AppConfig::default();
    save_config(&default_cfg);
    default_cfg
}

pub fn save_config(cfg: &AppConfig) {
    let path = get_config_path();
    if let Ok(content) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(path, content);
    }
}

pub fn get_available_emotions() -> Vec<String> {
    let emoji_dir = get_emoji_dir();
    let mut emotions = Vec::new();
    if let Ok(entries) = fs::read_dir(&emoji_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("png") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    if !stem.contains("zipper") {
                        emotions.push(stem.to_string());
                    }
                }
            }
        }
    }
    emotions.sort();
    if emotions.is_empty() {
        emotions.push("grinning_face".to_string());
    }
    emotions
}

pub fn resolve_emoji_file(emotion_name: &str) -> Option<PathBuf> {
    let emoji_dir = get_emoji_dir();
    let direct_path = emoji_dir.join(format!("{}.png", emotion_name));
    if direct_path.exists() {
        return Some(direct_path);
    }

    // Keyword matching fallback (matches Python logic)
    let keywords: Vec<&str> = emotion_name
        .split('_')
        .filter(|&w| w != "face" && w != "with" && w != "and" && w != "of")
        .collect();

    if let Ok(entries) = fs::read_dir(&emoji_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("png") {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    if keywords.iter().any(|k| stem.contains(k)) {
                        return Some(p);
                    }
                }
            }
        }
    }

    let default_path = emoji_dir.join("grinning_face.png");
    if default_path.exists() {
        return Some(default_path);
    }

    // Any available PNG
    if let Ok(entries) = fs::read_dir(&emoji_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("png") {
                return Some(p);
            }
        }
    }

    None
}

pub fn get_emoji_data_url(emotion_name: &str) -> Option<String> {
    if let Some(path) = resolve_emoji_file(emotion_name) {
        if let Ok(bytes) = fs::read(path) {
            let b64 = BASE64.encode(bytes);
            return Some(format!("data:image/png;base64,{}", b64));
        }
    }
    None
}

pub fn get_all_emojis() -> Vec<EmojiItem> {
    let emoji_dir = get_emoji_dir();
    let mut list = Vec::new();
    if let Ok(entries) = fs::read_dir(&emoji_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("png") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    if let Ok(bytes) = fs::read(&path) {
                        let b64 = BASE64.encode(bytes);
                        list.push(EmojiItem {
                            name: stem.to_string(),
                            data_url: format!("data:image/png;base64,{}", b64),
                        });
                    }
                }
            }
        }
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_temperature() {
        assert_eq!(sanitize_temperature(0.75), 0.75);
        assert_eq!(sanitize_temperature(-0.5), 0.0);
        assert_eq!(sanitize_temperature(3.5), 2.0);
        assert_eq!(sanitize_temperature(f64::NAN), default_temperature());
        assert_eq!(sanitize_temperature(0.756), 0.76);
    }

    #[test]
    fn test_sanitize_sampling_params() {
        assert_eq!(sanitize_top_p(0.9), 0.9);
        assert_eq!(sanitize_top_p(0.0), 0.05);
        assert_eq!(sanitize_top_p(1.5), 1.0);
        assert_eq!(sanitize_top_p(f64::NAN), default_top_p());

        assert_eq!(sanitize_min_p(0.05), 0.05);
        assert_eq!(sanitize_min_p(-0.1), 0.0);
        assert_eq!(sanitize_min_p(0.9), 0.5);
        assert_eq!(sanitize_min_p(f64::INFINITY), default_min_p());
    }

    #[test]
    fn test_app_config_deserializes_without_temperature() {
        let legacy_json = r#"{"active_provider":"cloud"}"#;
        let cfg: AppConfig = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(cfg.temperature, default_temperature());
        assert_eq!(cfg.top_p, default_top_p());
        assert_eq!(cfg.min_p, default_min_p());
    }
}
