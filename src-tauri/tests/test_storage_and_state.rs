use d_tok_lib::config::*;
use d_tok_lib::state_engine::*;
use d_tok_lib::storage::*;

#[test]
fn test_emoji_discovery() {
    let emotions = get_available_emotions();
    assert!(!emotions.is_empty(), "Emotions list should not be empty");
    for emo in &emotions {
        assert!(
            !emo.contains("zipper"),
            "Zipper emotions should be excluded: {}",
            emo
        );
    }
    assert!(emotions.contains(&"grinning_face".to_string()));
    assert!(emotions.contains(&"thinking_face".to_string()));

    let grinning = resolve_emoji_file("grinning_face");
    assert!(grinning.is_some());
}

#[test]
fn test_state_engine_transitions() {
    let state = InternalState {
        boredom: 50,
        curiosity: 50,
        question_cooldown: 2,
        active_quest: "테스트 퀘스트".to_string(),
        last_updated: "".to_string(),
    };
    save_internal_state(&state);

    // Short text should decrease question cooldown and slightly increase boredom
    let updated = update_state_before_turn(Some("응"), false);
    assert_eq!(updated.question_cooldown, 1);
    assert!(updated.boredom > 50);

    // Question in reply should reduce curiosity and set cooldown
    apply_state_after_reply("오늘 무슨 작업 하셨어요?", Some("새로운 퀘스트"));
    let final_state = load_internal_state();
    assert_eq!(final_state.question_cooldown, 2);
    assert_eq!(final_state.active_quest, "새로운 퀘스트");
}

#[test]
fn test_memo_formatting() {
    let memo_text = format_memo_for_prompt();
    assert!(!memo_text.is_empty());
}

#[test]
fn test_data_dir_resolution() {
    let data_dir = get_data_dir();
    assert!(data_dir.exists(), "Data dir should exist at {:?}", data_dir);
}

#[test]
fn test_fallback_paths_exist() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir.parent().expect("repo root should exist");
    let repo_emojis = repo_root.join("emojis");
    assert!(
        repo_emojis.exists(),
        "Repo emoji dir should exist: {:?}",
        repo_emojis
    );
    assert!(d_tok_lib::storage::get_emoji_dir().exists());
}

#[test]
fn test_multi_provider_config() {
    let cfg = AppConfig::default();
    assert_eq!(cfg.openai.model, "gpt-4o-mini");
    assert_eq!(cfg.claude.model, "claude-3-5-haiku-20241022");
    assert_eq!(cfg.cloud.primary_model, "gemini-3.5-flash-lite");

    // Test JSON roundtrip
    let json_str = serde_json::to_string(&cfg).expect("serialize config");
    let deserialized: AppConfig = serde_json::from_str(&json_str).expect("deserialize config");
    assert_eq!(deserialized.openai.model, "gpt-4o-mini");
    assert_eq!(deserialized.claude.model, "claude-3-5-haiku-20241022");

    // Test backwards compatibility with legacy config missing openai / claude keys
    let legacy_json = r#"{"active_provider":"cloud","cloud":{"api_url":"test","primary_model":"gemini-3.5-flash-lite","fallback_model":"gemini-3.5-flash"},"local":{"api_url":"local","model":"m","api_key":"k","preset":"mlx","custom_presets":[]}}"#;
    let from_legacy: AppConfig =
        serde_json::from_str(legacy_json).expect("deserialize legacy config");
    assert_eq!(from_legacy.openai.model, "gpt-4o-mini");
    assert_eq!(from_legacy.claude.model, "claude-3-5-haiku-20241022");
}
