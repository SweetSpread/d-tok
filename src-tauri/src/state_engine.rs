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
    let action_directive = if state.question_cooldown > 0 {
        format!(
            "- 현재 질문 쿨타임 중(남은 턴: {})이다. 지금은 꼬리질문('?')을 던지지 말고, \
             사용자의 말에 공감하거나 위트 있는 짧은 감상만 담백하게 건네라.",
            state.question_cooldown
        )
    } else if state.curiosity >= 65 {
        "- 현재 호기심이 높다! 단순 맞장구로 끝내지 말고, 방금 사용자가 언급한 **구체적인 작업물·대상·상황 디테일**에 대해 \
         가볍고 흥미로운 꼬리질문 1개를 자연스럽게 던져라.".to_string()
    } else if state.boredom >= 70 {
        "- 현재 지루함이 높다! 뻔한 리액션 대신 '잠깐 딴소리 좀 할게요' 느낌으로 가벼운 취향 질문(음식, 휴식, 소소한 선택 등)이나 \
         현재 [관찰 목표]와 연결된 화제를 슬쩍 꺼내 분위기를 환기해라.".to_string()
    } else {
        "- 현재 상태는 평온하다. 억지로 질문하지 말고 대화 흐름에 맞춰 자연스럽게 티키타카를 이어가라.".to_string()
    };

    format!(
        "[네 현재 내적 상태 & 동기부여 엔진]\n\
         - 지루함 지수: {}/100 | 호기심 지수: {}/100 | 질문 쿨타임: {}턴\n\
         - 현재 너의 소소한 관찰 목표(Quest): {}\n\
         {}\n\n\
         [호기심·지루함 표현 절대 금지선 (위반 금지)]\n\
         - 사용자의 성격, 습관, 선택을 평가하거나 추궁하는 질문(\"왜 맨날 ~하세요?\", \"원래 ~한 편이세요?\")은 절대 금지한다. 시비조나 취조처럼 들리게 하지 마라.\n\
         - 궁금증을 드러낼 때는 반드시 **사물·작업 내용·메뉴·취향**을 향해 가볍고 존중하는 톤으로 묻는다.\n\
         - 현재 관찰 목표가 대화로 어느 정도 풀렸거나 새 흥미거리가 생기면 JSON의 `next_quest`에 다음 소소한 관찰 목표 1줄을 갱신하고, 유지할 거면 `null`로 둬라.",
        state.boredom,
        state.curiosity,
        state.question_cooldown,
        state.active_quest,
        action_directive
    )
}
