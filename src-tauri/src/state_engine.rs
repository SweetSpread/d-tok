use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::config::get_data_dir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InternalState {
    #[serde(default = "default_boredom")]
    pub boredom: i64, // 0~100
    #[serde(default = "default_curiosity")]
    pub curiosity: i64, // 0~100
    #[serde(default = "default_question_cooldown")]
    pub question_cooldown: i64, // 0~5
    #[serde(default = "default_active_quest")]
    pub active_quest: String,
    #[serde(default)]
    pub last_updated: String,
}

fn default_boredom() -> i64 {
    25
}
fn default_curiosity() -> i64 {
    40
}
fn default_question_cooldown() -> i64 {
    0
}
fn default_active_quest() -> String {
    "사용자가 요즘 가장 몰입하고 있는 작업이나 소소한 취향 한 가지 알아내기".to_string()
}

impl Default for InternalState {
    fn default() -> Self {
        Self {
            boredom: default_boredom(),
            curiosity: default_curiosity(),
            question_cooldown: default_question_cooldown(),
            active_quest: default_active_quest(),
            last_updated: String::new(),
        }
    }
}

pub fn get_state_path() -> PathBuf {
    get_data_dir().join("dtok_state.json")
}

pub fn load_internal_state_json() -> InternalState {
    let path = get_state_path();
    if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(state) = serde_json::from_str::<InternalState>(&content) {
                return state;
            }
        }
    }
    InternalState::default()
}

pub fn load_internal_state() -> InternalState {
    if crate::config::is_postgres_storage_active() {
        if let Ok(Some(state)) = crate::db::pg_kv_get::<InternalState>("state") {
            return state;
        }
    }
    let path = get_state_path();
    if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(state) = serde_json::from_str::<InternalState>(&content) {
                return state;
            }
        }
    }
    let default_state = InternalState::default();
    save_internal_state(&default_state);
    default_state
}

pub fn save_internal_state(state: &InternalState) {
    let mut st = state.clone();
    st.boredom = st.boredom.clamp(0, 100);
    st.curiosity = st.curiosity.clamp(0, 100);
    st.question_cooldown = st.question_cooldown.clamp(0, 5);
    st.last_updated = Local::now().format("%Y-%m-%d %H:%M").to_string();

    if crate::config::is_postgres_storage_active() && crate::db::pg_kv_set("state", &st).is_ok() {
        return;
    }

    let path = get_state_path();
    if let Ok(content) = serde_json::to_string_pretty(&st) {
        let _ = fs::write(path, content);
    }
}

pub fn update_state_before_turn(user_text: Option<&str>, is_idle: bool) -> InternalState {
    let mut state = load_internal_state();

    if state.question_cooldown > 0 {
        state.question_cooldown -= 1;
    }

    if is_idle {
        state.boredom = (state.boredom + 20).min(100);
        state.curiosity = (state.curiosity + 10).min(100);
    } else if let Some(txt) = user_text {
        let clean = txt.trim();
        if clean.chars().count() <= 8 {
            // 짧은 단답이면 지루함 소폭 상승
            state.boredom = (state.boredom + 12).min(100);
        } else {
            // 구체적인 이야기가 나오면 지루함 감소, 호기심 상승
            state.boredom = (state.boredom - 15).max(0);
            state.curiosity = (state.curiosity + 18).min(100);
        }
    }

    save_internal_state(&state);
    state
}

pub fn apply_state_after_reply(reply_text: &str, next_quest: Option<&str>) {
    let mut state = load_internal_state();

    if reply_text.contains('?') {
        state.curiosity = (state.curiosity - 35).max(20);
        state.question_cooldown = 2; // 다음 2턴 동안 질문 자제
        state.boredom = (state.boredom - 20).max(0);
    }

    if let Some(nq) = next_quest {
        let trimmed = nq.trim();
        if !trimmed.is_empty() {
            state.active_quest = trimmed.to_string();
        }
    }

    save_internal_state(&state);
}

pub fn build_motivation_prompt(state: &InternalState) -> String {
    if state.question_cooldown > 0 {
        return "대화 팁: 지금은 질문('?') 없이 담백하게 공감·감상만.".to_string();
    }
    if state.curiosity >= 65 {
        return format!(
            "대화 팁: 방금 언급한 대상·작업 디테일에 가벼운 질문 1개. (관찰목표: {}, 갱신 시 next_quest)",
            state.active_quest
        );
    }
    if state.boredom >= 70 {
        return format!(
            "대화 팁: 가벼운 취향·환기 질문 1개. (관찰목표: {}, 갱신 시 next_quest)",
            state.active_quest
        );
    }
    String::new()
}
