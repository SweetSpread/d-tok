use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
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
    #[serde(default, skip_serializing)]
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
    #[serde(default, skip_serializing)]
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
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub api_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalConfig {
    pub api_url: String,
    pub model: String,
    #[serde(default, skip_serializing)]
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

pub const VALID_THEMES: &[&str] = &[
    "warm-paper",
    "sage-mist",
    "lavender-paper",
    "soft-slate",
    "obsidian-black",
];

pub fn default_panel_opacity() -> f64 {
    0.96
}

pub fn default_bubble_radius() -> f64 {
    13.0
}

pub fn default_font_size() -> f64 {
    12.5
}

fn default_theme_pack_format() -> String {
    "d-tok-theme-v1".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CustomTheme {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    pub bg_color: String,
    pub text_color: String,
    pub accent_color: String,
    pub assistant_bubble_color: String,
    #[serde(default)]
    pub user_bubble_color: Option<String>,
    #[serde(default)]
    pub user_bubble_text_color: Option<String>,
    #[serde(default)]
    pub assistant_bubble_text_color: Option<String>,
    #[serde(default)]
    pub input_bg_color: Option<String>,
    #[serde(default)]
    pub border_color: Option<String>,
    #[serde(default)]
    pub muted_text_color: Option<String>,
    #[serde(default = "default_panel_opacity")]
    pub panel_opacity: f64,
    #[serde(default = "default_bubble_radius")]
    pub bubble_radius: f64,
    #[serde(default = "default_font_size")]
    pub font_size: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemePackColors {
    pub background: String,
    pub text: String,
    pub accent: String,
    pub assistant_bubble: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_bubble: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_bubble_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assistant_bubble_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muted_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemePackStyle {
    #[serde(default = "default_panel_opacity")]
    pub panel_opacity: f64,
    #[serde(default = "default_bubble_radius")]
    pub bubble_radius: f64,
    #[serde(default = "default_font_size")]
    pub font_size: f64,
}

impl Default for ThemePackStyle {
    fn default() -> Self {
        Self {
            panel_opacity: default_panel_opacity(),
            bubble_radius: default_bubble_radius(),
            font_size: default_font_size(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemePackFile {
    #[serde(default = "default_theme_pack_format")]
    pub format: String,
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    pub colors: ThemePackColors,
    #[serde(default)]
    pub style: ThemePackStyle,
}

pub fn default_theme() -> String {
    "warm-paper".to_string()
}

pub fn is_valid_hex_color(val: &str) -> bool {
    let trimmed = val.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn sanitize_hex_color(val: &str, fallback: &str) -> String {
    let trimmed = val.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("#{}", hex.to_uppercase())
    } else {
        fallback.to_string()
    }
}

fn sanitize_optional_hex(val: Option<&str>) -> Option<String> {
    let raw = val?.trim();
    if raw.is_empty() {
        return None;
    }
    if is_valid_hex_color(raw) {
        Some(sanitize_hex_color(raw, "#000000"))
    } else {
        None
    }
}

fn sanitize_theme_id(raw: &str) -> String {
    let filtered: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(40)
        .collect();
    filtered
}

pub fn sanitize_custom_theme(theme: &CustomTheme) -> CustomTheme {
    let id = sanitize_theme_id(&theme.id);
    let name = {
        let n = theme.name.trim();
        if n.is_empty() {
            "내 테마".to_string()
        } else {
            n.chars().take(28).collect()
        }
    };
    let panel_opacity = if theme.panel_opacity.is_finite() {
        (theme.panel_opacity.clamp(0.75, 1.0) * 100.0).round() / 100.0
    } else {
        default_panel_opacity()
    };
    let bubble_radius = if theme.bubble_radius.is_finite() {
        (theme.bubble_radius.clamp(4.0, 22.0) * 10.0).round() / 10.0
    } else {
        default_bubble_radius()
    };
    let font_size = if theme.font_size.is_finite() {
        (theme.font_size.clamp(11.0, 16.0) * 10.0).round() / 10.0
    } else {
        default_font_size()
    };

    CustomTheme {
        id,
        name,
        author: theme.author.trim().chars().take(28).collect(),
        description: theme.description.trim().chars().take(48).collect(),
        bg_color: sanitize_hex_color(&theme.bg_color, "#F6F3EC"),
        text_color: sanitize_hex_color(&theme.text_color, "#2B2825"),
        accent_color: sanitize_hex_color(&theme.accent_color, "#446A9E"),
        assistant_bubble_color: sanitize_hex_color(&theme.assistant_bubble_color, "#EAE4D9"),
        user_bubble_color: sanitize_optional_hex(theme.user_bubble_color.as_deref()),
        user_bubble_text_color: sanitize_optional_hex(theme.user_bubble_text_color.as_deref()),
        assistant_bubble_text_color: sanitize_optional_hex(
            theme.assistant_bubble_text_color.as_deref(),
        ),
        input_bg_color: sanitize_optional_hex(theme.input_bg_color.as_deref()),
        border_color: sanitize_optional_hex(theme.border_color.as_deref()),
        muted_text_color: sanitize_optional_hex(theme.muted_text_color.as_deref()),
        panel_opacity,
        bubble_radius,
        font_size,
    }
}

pub fn parse_theme_pack_json(raw_json: &str) -> Result<CustomTheme, String> {
    let pack: ThemePackFile = serde_json::from_str(raw_json)
        .map_err(|e| format!("테마 JSON 형식이 올바르지 않습니다: {}", e))?;

    let name = pack.name.trim();
    if name.is_empty() {
        return Err("테마 파일에 `name` 항목이 비어 있습니다.".to_string());
    }

    for (field, val) in [
        ("colors.background", &pack.colors.background),
        ("colors.text", &pack.colors.text),
        ("colors.accent", &pack.colors.accent),
        ("colors.assistant_bubble", &pack.colors.assistant_bubble),
    ] {
        if !is_valid_hex_color(val) {
            return Err(format!(
                "`{}` 색상 값('{}')은 #RRGGBB 형식이어야 합니다. (예: #F6F3EC)",
                field, val
            ));
        }
    }

    for (field, opt) in [
        ("colors.user_bubble", pack.colors.user_bubble.as_deref()),
        (
            "colors.user_bubble_text",
            pack.colors.user_bubble_text.as_deref(),
        ),
        (
            "colors.assistant_bubble_text",
            pack.colors.assistant_bubble_text.as_deref(),
        ),
        (
            "colors.input_background",
            pack.colors.input_background.as_deref(),
        ),
        ("colors.border", pack.colors.border.as_deref()),
        ("colors.muted_text", pack.colors.muted_text.as_deref()),
    ] {
        if let Some(v) = opt {
            if !v.trim().is_empty() && !is_valid_hex_color(v) {
                return Err(format!(
                    "`{}` 색상 값('{}')은 #RRGGBB 형식이어야 합니다.",
                    field, v
                ));
            }
        }
    }

    let candidate = CustomTheme {
        id: pack.id,
        name: pack.name,
        author: pack.author,
        description: pack.description,
        bg_color: pack.colors.background,
        text_color: pack.colors.text,
        accent_color: pack.colors.accent,
        assistant_bubble_color: pack.colors.assistant_bubble,
        user_bubble_color: pack.colors.user_bubble,
        user_bubble_text_color: pack.colors.user_bubble_text,
        assistant_bubble_text_color: pack.colors.assistant_bubble_text,
        input_bg_color: pack.colors.input_background,
        border_color: pack.colors.border,
        muted_text_color: pack.colors.muted_text,
        panel_opacity: pack.style.panel_opacity,
        bubble_radius: pack.style.bubble_radius,
        font_size: pack.style.font_size,
    };

    Ok(sanitize_custom_theme(&candidate))
}

pub fn build_theme_template_json(base_theme: &str, custom_themes: &[CustomTheme]) -> String {
    let pack = if let Some(cid) = base_theme.strip_prefix("custom:") {
        if let Some(ct) = custom_themes.iter().find(|t| t.id == cid) {
            ThemePackFile {
                format: default_theme_pack_format(),
                id: format!("{}-copy", ct.id),
                name: format!("{} (커스텀)", ct.name),
                author: ct.author.clone(),
                description: if ct.description.is_empty() {
                    "내가 만든 d-tok 테마".to_string()
                } else {
                    ct.description.clone()
                },
                colors: ThemePackColors {
                    background: ct.bg_color.clone(),
                    text: ct.text_color.clone(),
                    accent: ct.accent_color.clone(),
                    assistant_bubble: ct.assistant_bubble_color.clone(),
                    user_bubble: Some(
                        ct.user_bubble_color
                            .clone()
                            .unwrap_or_else(|| ct.accent_color.clone()),
                    ),
                    user_bubble_text: ct.user_bubble_text_color.clone(),
                    assistant_bubble_text: ct.assistant_bubble_text_color.clone(),
                    input_background: ct.input_bg_color.clone(),
                    border: ct.border_color.clone(),
                    muted_text: ct.muted_text_color.clone(),
                },
                style: ThemePackStyle {
                    panel_opacity: ct.panel_opacity,
                    bubble_radius: ct.bubble_radius,
                    font_size: ct.font_size,
                },
            }
        } else {
            default_theme_pack_template("warm-paper")
        }
    } else {
        default_theme_pack_template(base_theme)
    };

    serde_json::to_string_pretty(&pack).unwrap_or_else(|_| "{}".to_string())
}

fn default_theme_pack_template(base_theme: &str) -> ThemePackFile {
    let (bg, text, accent, asst, user_text, input_bg, border, muted) = match base_theme {
        "sage-mist" => (
            "#ECF2EC", "#202D24", "#3B745D", "#DDE8DE", "#F4FAF6", "#F9FCF9", "#C5D5C7", "#697D6F",
        ),
        "lavender-paper" => (
            "#F1F0F7", "#272536", "#5B65B0", "#E4E2F0", "#F8F7FC", "#FBFAFE", "#CFCDE0", "#74708C",
        ),
        "soft-slate" => (
            "#2B2F3A", "#DDD9D0", "#6689CC", "#3A3F4D", "#F2EFE9", "#363B48", "#4A5163", "#A4A19B",
        ),
        "obsidian-black" => (
            "#16171C", "#F5F5F7", "#5E84E2", "#2C2D35", "#FFFFFF", "#25262E", "#343742", "#9A9AA6",
        ),
        _ => (
            "#F6F3EC", "#2B2825", "#446A9E", "#EAE4D9", "#FAF8F4", "#FFFDF8", "#D6CEBF", "#7C7469",
        ),
    };

    ThemePackFile {
        format: default_theme_pack_format(),
        id: "my-custom-theme".to_string(),
        name: "나만의 d-tok 테마".to_string(),
        author: "MyName".to_string(),
        description: "직접 색상을 수정해서 적용하는 커스텀 테마".to_string(),
        colors: ThemePackColors {
            background: bg.to_string(),
            text: text.to_string(),
            accent: accent.to_string(),
            assistant_bubble: asst.to_string(),
            user_bubble: Some(accent.to_string()),
            user_bubble_text: Some(user_text.to_string()),
            assistant_bubble_text: Some(text.to_string()),
            input_background: Some(input_bg.to_string()),
            border: Some(border.to_string()),
            muted_text: Some(muted.to_string()),
        },
        style: ThemePackStyle::default(),
    }
}

pub fn sanitize_theme(val: &str) -> String {
    let clean = val.trim();
    if VALID_THEMES.contains(&clean) {
        clean.to_string()
    } else {
        default_theme()
    }
}

pub fn sanitize_theme_with_custom(val: &str, custom_themes: &[CustomTheme]) -> String {
    let clean = val.trim();
    if VALID_THEMES.contains(&clean) {
        return clean.to_string();
    }
    if let Some(cid) = clean.strip_prefix("custom:") {
        if custom_themes.iter().any(|t| t.id == cid) {
            return clean.to_string();
        }
    }
    default_theme()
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
pub struct StorageConfig {
    #[serde(default = "default_storage_mode")]
    pub mode: String, // "json" | "postgres"
}

fn default_storage_mode() -> String {
    "json".to_string()
}

pub fn sanitize_storage_mode(val: &str) -> String {
    if val.trim().eq_ignore_ascii_case("postgres") {
        "postgres".to_string()
    } else {
        "json".to_string()
    }
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            mode: default_storage_mode(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_webhook_transport")]
    pub transport: String, // "http" | "postgres"
    #[serde(default)]
    pub use_app_db: bool,
    #[serde(default)]
    pub endpoint_url: String,
    #[serde(default = "default_webhook_visibility")]
    pub visibility: String,
    #[serde(default)]
    pub tone_prompt: String,
}

fn default_webhook_transport() -> String {
    "http".to_string()
}

pub fn sanitize_webhook_transport(val: &str) -> String {
    if val.trim().eq_ignore_ascii_case("postgres") {
        "postgres".to_string()
    } else {
        "http".to_string()
    }
}

fn default_webhook_visibility() -> String {
    "private".to_string()
}

pub fn sanitize_webhook_visibility(val: &str) -> String {
    if val.trim().eq_ignore_ascii_case("public") {
        "public".to_string()
    } else {
        "private".to_string()
    }
}

pub fn sanitize_webhook_tone_prompt(val: &str) -> String {
    val.trim().chars().take(600).collect()
}

impl Default for WebhookConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            transport: default_webhook_transport(),
            use_app_db: false,
            endpoint_url: String::new(),
            visibility: default_webhook_visibility(),
            tone_prompt: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub active_provider: String, // "gemini" / "cloud", "openai", "claude", "local"
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default)]
    pub custom_themes: Vec<CustomTheme>,
    #[serde(default)]
    pub backup_dir: String,
    #[serde(default)]
    pub storage: StorageConfig,
    #[serde(default)]
    pub webhook: WebhookConfig,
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
            theme: default_theme(),
            custom_themes: Vec::new(),
            backup_dir: String::new(),
            storage: StorageConfig::default(),
            webhook: WebhookConfig::default(),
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

    // 2. 배포 번들 (macOS .app, Windows 설치 폴더, Linux 번들 등)
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            for rel in [
                "../Resources/_up_/emojis",
                "../Resources/emojis",
                "_up_/emojis",
                "emojis",
                "resources/_up_/emojis",
                "resources/emojis",
            ] {
                let res_emojis = exe_dir.join(rel);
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

fn write_env_file_secure(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        if let Ok(mut file) = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
        {
            let _ = file.write_all(content.as_bytes());
        }
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }

    #[cfg(not(unix))]
    {
        let _ = fs::write(path, content);
    }
}

fn is_meaningful_local_key(key: &str) -> bool {
    let trimmed = key.trim();
    !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("not-needed")
}

fn custom_preset_env_key(preset_id: &str) -> Option<String> {
    let clean: String = preset_id
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(40)
        .collect();
    if clean.is_empty() {
        None
    } else {
        Some(format!("LOCAL_PRESET_KEY_{}", clean))
    }
}

pub fn get_local_api_key(cfg: Option<&LocalConfig>) -> String {
    let from_env = read_env_var_with_fallback("LOCAL_API_KEY");
    if !from_env.is_empty() {
        return from_env;
    }
    if let Some(c) = cfg {
        let trimmed = c.api_key.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    "not-needed".to_string()
}

pub fn update_local_api_key(new_key: &str) {
    let clean = new_key.trim();
    if !is_meaningful_local_key(clean) {
        unsafe {
            std::env::remove_var("LOCAL_API_KEY");
        }
        remove_env_file_key("LOCAL_API_KEY");
    } else {
        unsafe {
            std::env::set_var("LOCAL_API_KEY", clean);
        }
        update_env_file_key("LOCAL_API_KEY", clean);
    }
}

pub fn get_custom_preset_api_key(preset_id: &str, legacy_key: &str) -> String {
    if let Some(env_key) = custom_preset_env_key(preset_id) {
        let from_env = read_env_var_with_fallback(&env_key);
        if !from_env.is_empty() {
            return from_env;
        }
    }
    let trimmed = legacy_key.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    "not-needed".to_string()
}

pub fn update_custom_preset_api_key(preset_id: &str, new_key: &str) {
    let Some(env_key) = custom_preset_env_key(preset_id) else {
        return;
    };
    let clean = new_key.trim();
    if !is_meaningful_local_key(clean) {
        unsafe {
            std::env::remove_var(&env_key);
        }
        remove_env_file_key(&env_key);
    } else {
        unsafe {
            std::env::set_var(&env_key, clean);
        }
        update_env_file_key(&env_key, clean);
    }
}

pub fn remove_custom_preset_api_key(preset_id: &str) {
    if let Some(env_key) = custom_preset_env_key(preset_id) {
        unsafe {
            std::env::remove_var(&env_key);
        }
        remove_env_file_key(&env_key);
    }
}

fn update_env_file_key(var_name: &str, clean_key: &str) {
    let env_path = get_env_path();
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
    write_env_file_secure(&env_path, &output);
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

fn read_env_var_with_fallback(var_name: &str) -> String {
    if let Ok(val) = std::env::var(var_name) {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    load_env_candidates();
    std::env::var(var_name)
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn remove_env_file_key(var_name: &str) {
    let env_path = get_env_path();
    if !env_path.exists() {
        return;
    }
    let prefix = format!("{}=", var_name);
    let existing = fs::read_to_string(&env_path).unwrap_or_default();
    let lines: Vec<String> = existing
        .lines()
        .filter(|line| !line.starts_with(&prefix))
        .map(|line| line.to_string())
        .collect();
    let mut output = lines.join("\n");
    if !output.is_empty() {
        output.push('\n');
    }
    write_env_file_secure(&env_path, &output);
}

pub fn get_dtok_database_url() -> String {
    read_env_var_with_fallback("DTOK_DATABASE_URL")
}

pub fn update_dtok_database_url(new_url: &str) {
    let clean = new_url.trim();
    if clean.is_empty() {
        unsafe {
            std::env::remove_var("DTOK_DATABASE_URL");
        }
        remove_env_file_key("DTOK_DATABASE_URL");
    } else {
        unsafe {
            std::env::set_var("DTOK_DATABASE_URL", clean);
        }
        update_env_file_key("DTOK_DATABASE_URL", clean);
    }
}

pub fn get_webhook_database_url() -> String {
    read_env_var_with_fallback("WEBHOOK_DATABASE_URL")
}

pub fn update_webhook_database_url(new_url: &str) {
    let clean = new_url.trim();
    if clean.is_empty() {
        unsafe {
            std::env::remove_var("WEBHOOK_DATABASE_URL");
        }
        remove_env_file_key("WEBHOOK_DATABASE_URL");
    } else {
        unsafe {
            std::env::set_var("WEBHOOK_DATABASE_URL", clean);
        }
        update_env_file_key("WEBHOOK_DATABASE_URL", clean);
    }
}

pub fn resolve_effective_webhook_db_url(cfg: &AppConfig) -> String {
    if cfg.webhook.use_app_db {
        get_dtok_database_url()
    } else {
        get_webhook_database_url()
    }
}

pub fn is_postgres_storage_active() -> bool {
    let cfg = load_config();
    cfg.storage.mode == "postgres" && !get_dtok_database_url().is_empty()
}

/// Mask password in `postgresql://user:pass@host/db` before returning errors or logs.
pub fn mask_database_url(url: &str) -> String {
    let trimmed = url.trim();
    if let Some(scheme_end) = trimmed.find("://") {
        let rest = &trimmed[scheme_end + 3..];
        if let Some(at_idx) = rest.find('@') {
            let userinfo = &rest[..at_idx];
            if let Some(colon_idx) = userinfo.find(':') {
                return format!(
                    "{}://{}:***@{}",
                    &trimmed[..scheme_end],
                    &userinfo[..colon_idx],
                    &rest[at_idx + 1..]
                );
            }
        }
    }
    trimmed.to_string()
}

fn sanitize_config_for_disk(cfg: &AppConfig) -> AppConfig {
    let mut clean = cfg.clone();
    clean.openai.api_key.clear();
    clean.claude.api_key.clear();
    clean.local.api_key.clear();
    for preset in &mut clean.local.custom_presets {
        preset.api_key.clear();
    }
    clean
}

pub fn load_config() -> AppConfig {
    let path = get_config_path();
    if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&content) {
                // 구버전 dtok_config.json에 남아 있던 평문 API 키를 .env로 자동 이관하고 JSON에서 제거
                let mut migrated_plaintext_key = false;

                if !cfg.openai.api_key.trim().is_empty() {
                    if read_env_var_with_fallback("OPENAI_API_KEY").is_empty() {
                        update_openai_api_key(&cfg.openai.api_key);
                    }
                    cfg.openai.api_key.clear();
                    migrated_plaintext_key = true;
                }
                if !cfg.claude.api_key.trim().is_empty() {
                    if read_env_var_with_fallback("ANTHROPIC_API_KEY").is_empty() {
                        update_anthropic_api_key(&cfg.claude.api_key);
                    }
                    cfg.claude.api_key.clear();
                    migrated_plaintext_key = true;
                }
                if is_meaningful_local_key(&cfg.local.api_key) {
                    if read_env_var_with_fallback("LOCAL_API_KEY").is_empty() {
                        update_local_api_key(&cfg.local.api_key);
                    }
                    cfg.local.api_key.clear();
                    migrated_plaintext_key = true;
                } else if !cfg.local.api_key.is_empty() {
                    cfg.local.api_key.clear();
                    migrated_plaintext_key = true;
                }
                for preset in &mut cfg.local.custom_presets {
                    if is_meaningful_local_key(&preset.api_key) {
                        if let Some(env_key) = custom_preset_env_key(&preset.id) {
                            if read_env_var_with_fallback(&env_key).is_empty() {
                                update_custom_preset_api_key(&preset.id, &preset.api_key);
                            }
                        }
                        preset.api_key.clear();
                        migrated_plaintext_key = true;
                    } else if !preset.api_key.is_empty() {
                        preset.api_key.clear();
                        migrated_plaintext_key = true;
                    }
                }

                if migrated_plaintext_key {
                    save_config(&cfg);
                }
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
    let sanitized = sanitize_config_for_disk(cfg);
    if let Ok(content) = serde_json::to_string_pretty(&sanitized) {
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
    fn test_sanitize_theme() {
        assert_eq!(sanitize_theme("warm-paper"), "warm-paper");
        assert_eq!(sanitize_theme("obsidian-black"), "obsidian-black");
        assert_eq!(sanitize_theme("sage-mist"), "sage-mist");
        assert_eq!(sanitize_theme("unknown-theme"), "warm-paper");
        assert_eq!(sanitize_theme(""), "warm-paper");

        let custom = vec![CustomTheme {
            id: "123".to_string(),
            name: "모카".to_string(),
            author: String::new(),
            description: String::new(),
            bg_color: "#f4efe6".to_string(),
            text_color: "#2b2825".to_string(),
            accent_color: "#446a9e".to_string(),
            assistant_bubble_color: "invalid".to_string(),
            user_bubble_color: None,
            user_bubble_text_color: None,
            assistant_bubble_text_color: None,
            input_bg_color: None,
            border_color: None,
            muted_text_color: None,
            panel_opacity: 0.96,
            bubble_radius: 13.0,
            font_size: 12.5,
        }];
        assert_eq!(
            sanitize_theme_with_custom("custom:123", &custom),
            "custom:123"
        );
        assert_eq!(
            sanitize_theme_with_custom("custom:999", &custom),
            "warm-paper"
        );
        let clean_ct = sanitize_custom_theme(&custom[0]);
        assert_eq!(clean_ct.bg_color, "#F4EFE6");
        assert_eq!(clean_ct.assistant_bubble_color, "#EAE4D9");

        let tpl = build_theme_template_json("warm-paper", &[]);
        let parsed = parse_theme_pack_json(&tpl).expect("template json should parse cleanly");
        assert_eq!(parsed.bg_color, "#F6F3EC");
        assert_eq!(parsed.panel_opacity, 0.96);

        let bad_json = r##"{"name":"x","colors":{"background":"not-a-hex","text":"#111111","accent":"#222222","assistant_bubble":"#333333"}}"##;
        assert!(parse_theme_pack_json(bad_json).is_err());
    }

    #[test]
    fn test_app_config_deserializes_without_temperature() {
        let legacy_json = r#"{"active_provider":"cloud"}"#;
        let cfg: AppConfig = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(cfg.theme, "warm-paper");
        assert_eq!(cfg.storage.mode, "json");
        assert!(!cfg.webhook.enabled);
        assert_eq!(cfg.webhook.transport, "http");
        assert_eq!(cfg.webhook.visibility, "private");
        assert_eq!(cfg.temperature, default_temperature());
        assert_eq!(cfg.top_p, default_top_p());
        assert_eq!(cfg.min_p, default_min_p());
    }

    #[test]
    fn test_mask_database_url() {
        assert_eq!(
            mask_database_url("postgresql://admin:s3cr3t@127.0.0.1:5432/dtok"),
            "postgresql://admin:***@127.0.0.1:5432/dtok"
        );
        assert_eq!(
            mask_database_url("postgres://127.0.0.1:5432/dtok"),
            "postgres://127.0.0.1:5432/dtok"
        );
    }

    #[test]
    fn test_config_disk_serialization_excludes_all_api_keys() {
        let mut cfg = AppConfig::default();
        cfg.openai.api_key = "sk-openai-secret".to_string();
        cfg.claude.api_key = "sk-ant-secret".to_string();
        cfg.local.api_key = "local-secret-token".to_string();
        cfg.local.custom_presets.push(CustomPreset {
            id: "12345".to_string(),
            name: "Custom".to_string(),
            api_url: "http://localhost:8000/v1/chat/completions".to_string(),
            model: "test-model".to_string(),
            api_key: "preset-secret-token".to_string(),
        });

        let sanitized = sanitize_config_for_disk(&cfg);
        let serialized = serde_json::to_string_pretty(&sanitized).unwrap();
        assert!(!serialized.contains("sk-openai-secret"));
        assert!(!serialized.contains("sk-ant-secret"));
        assert!(!serialized.contains("local-secret-token"));
        assert!(!serialized.contains("preset-secret-token"));
        assert!(!serialized.contains("api_key"));
    }

    #[cfg(unix)]
    #[test]
    fn test_write_env_file_secure_sets_0600() {
        use std::os::unix::fs::PermissionsExt;
        let unique = format!("dtok_env_perm_test_{}.env", std::process::id());
        let path = std::env::temp_dir().join(unique);
        let _ = fs::remove_file(&path);

        write_env_file_secure(&path, "TEST_KEY=secret\n");
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        let _ = fs::remove_file(&path);

        assert_eq!(mode, 0o600);
    }
}
