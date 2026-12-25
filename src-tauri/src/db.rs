use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Row};
use std::future::Future;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use crate::config::{get_dtok_database_url, mask_database_url};
use crate::state_engine::InternalState;
use crate::storage::{
    AlarmItem, ChatMessage, ConversationContext, LoraContextMessage, LoraSample, MemoItem,
    MusicLibrarySnapshot, SessionInfo, UserProfile, append_app_log,
};

/// Dedicated lightweight Tokio runtime for PostgreSQL pools so both sync (`storage.rs`)
/// and async (`lib.rs`, `webhook.rs`) callers can safely interact without runtime conflicts.
static DB_RT: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .thread_name("dtok-pg")
        .build()
        .expect("failed to build dtok PostgreSQL runtime")
});

static APP_POOL_CACHE: LazyLock<Mutex<Option<(String, PgPool)>>> =
    LazyLock::new(|| Mutex::new(None));

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationSummary {
    pub chat_logs: usize,
    pub memos: usize,
    pub alarms: usize,
    pub lora_samples: usize,
    pub kv_entries: usize,
    pub message: String,
}

fn format_panic_payload(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "알 수 없는 패닉".to_string()
    }
}

fn format_join_error(err: tokio::task::JoinError) -> String {
    if err.is_panic() {
        format!(
            "PostgreSQL 작업 중 패닉 발생: {}",
            format_panic_payload(err.into_panic())
        )
    } else {
        format!("PostgreSQL 작업이 중단되었습니다: {}", err)
    }
}

pub fn run_db_sync<F, T>(fut: F) -> Result<T, String>
where
    F: Future<Output = Result<T, String>> + Send + 'static,
    T: Send + 'static,
{
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = DB_RT.spawn(fut);
    DB_RT.spawn(async move {
        let res = match handle.await {
            Ok(inner) => inner,
            Err(join_err) => {
                let msg = format_join_error(join_err);
                append_app_log("DB", &msg);
                Err(msg)
            }
        };
        let _ = tx.send(res);
    });
    rx.recv_timeout(Duration::from_secs(15)).map_err(|_| {
        let msg = "PostgreSQL 작업 응답 시간이 초과되었습니다.".to_string();
        append_app_log("DB", &msg);
        msg
    })?
}

pub async fn run_db_async<F, T>(fut: F) -> Result<T, String>
where
    F: Future<Output = Result<T, String>> + Send + 'static,
    T: Send + 'static,
{
    match DB_RT.spawn(fut).await {
        Ok(res) => res,
        Err(join_err) => {
            let msg = format_join_error(join_err);
            append_app_log("DB", &msg);
            Err(msg)
        }
    }
}

pub fn reset_app_pool() {
    if let Ok(mut guard) = APP_POOL_CACHE.lock() {
        *guard = None;
    }
}

fn validate_postgres_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("PostgreSQL Connection String이 비어 있습니다.".to_string());
    }
    if !(trimmed.starts_with("postgres://") || trimmed.starts_with("postgresql://")) {
        return Err(
            "Connection String은 postgres:// 또는 postgresql:// 로 시작해야 합니다.".to_string(),
        );
    }
    Ok(trimmed.to_string())
}

async fn connect_pool_raw(
    db_url: &str,
    max_conns: u32,
    timeout_secs: u64,
) -> Result<PgPool, String> {
    let clean = validate_postgres_url(db_url)?;
    let masked = mask_database_url(&clean);
    PgPoolOptions::new()
        .max_connections(max_conns)
        .acquire_timeout(Duration::from_secs(timeout_secs))
        .connect(&clean)
        .await
        .map_err(|e| {
            let msg = format!("PostgreSQL 연결 실패 ({}): {}", masked, e);
            append_app_log("DB", &msg);
            msg
        })
}

async fn ensure_dtok_schema(pool: &PgPool) -> Result<(), String> {
    let ddl_statements = [
        r#"
        CREATE TABLE IF NOT EXISTS dtok_chat_logs (
            id BIGSERIAL PRIMARY KEY,
            role VARCHAR(20) NOT NULL,
            content TEXT NOT NULL,
            timestamp VARCHAR(32) NOT NULL,
            emotion VARCHAR(64),
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#,
        r#"
        CREATE INDEX IF NOT EXISTS idx_dtok_chat_logs_id
            ON dtok_chat_logs (id ASC)
        "#,
        r#"
        CREATE TABLE IF NOT EXISTS dtok_memos (
            id BIGSERIAL PRIMARY KEY,
            fact TEXT NOT NULL UNIQUE,
            score DOUBLE PRECISION NOT NULL DEFAULT 3.0,
            confirmed BOOLEAN NOT NULL DEFAULT FALSE,
            last_seen VARCHAR(32) NOT NULL DEFAULT '',
            last_decayed VARCHAR(32) NOT NULL DEFAULT '',
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#,
        r#"
        CREATE TABLE IF NOT EXISTS dtok_alarms (
            id BIGSERIAL PRIMARY KEY,
            time VARCHAR(32) NOT NULL,
            task TEXT NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#,
        r#"
        CREATE TABLE IF NOT EXISTS dtok_lora_samples (
            id BIGSERIAL PRIMARY KEY,
            messages JSONB NOT NULL DEFAULT '[]'::jsonb,
            target_reply TEXT NOT NULL,
            emotion VARCHAR(64),
            timestamp VARCHAR(32) NOT NULL,
            saved_at VARCHAR(32) NOT NULL DEFAULT ''
        )
        "#,
        r#"
        CREATE TABLE IF NOT EXISTS dtok_kv_store (
            key VARCHAR(64) PRIMARY KEY,
            value JSONB NOT NULL,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#,
    ];

    for sql in ddl_statements {
        sqlx::query(sql)
            .execute(pool)
            .await
            .map_err(|e| format!("dtok 테이블 스키마 초기화 실패: {}", e))?;
    }
    Ok(())
}

async fn get_or_init_app_pool() -> Result<PgPool, String> {
    let url = validate_postgres_url(&get_dtok_database_url())?;
    if let Ok(guard) = APP_POOL_CACHE.lock() {
        if let Some((cached_url, pool)) = guard.as_ref() {
            if cached_url == &url && !pool.is_closed() {
                return Ok(pool.clone());
            }
        }
    }

    let pool = connect_pool_raw(&url, 5, 6).await?;
    ensure_dtok_schema(&pool).await?;

    if let Ok(mut guard) = APP_POOL_CACHE.lock() {
        *guard = Some((url, pool.clone()));
    }
    Ok(pool)
}

pub async fn test_app_db_connection(db_url: String) -> Result<String, String> {
    run_db_async(async move {
        let pool = connect_pool_raw(&db_url, 2, 8).await?;
        let _: (i32,) = sqlx::query_as("SELECT 1")
            .fetch_one(&pool)
            .await
            .map_err(|e| format!("PostgreSQL 응답 확인 실패: {}", e))?;
        ensure_dtok_schema(&pool).await?;
        pool.close().await;
        Ok("PostgreSQL 연결 및 dtok_* 테이블 준비 완료".to_string())
    })
    .await
}

pub async fn test_webhook_db_connection(db_url: String) -> Result<String, String> {
    run_db_async(async move {
        let pool = connect_pool_raw(&db_url, 2, 8).await?;
        let _: (i32,) = sqlx::query_as("SELECT 1")
            .fetch_one(&pool)
            .await
            .map_err(|e| format!("PostgreSQL 응답 확인 실패: {}", e))?;

        let exists: (bool,) =
            sqlx::query_as("SELECT to_regclass('public.threads_inbox') IS NOT NULL")
                .fetch_one(&pool)
                .await
                .map_err(|e| format!("threads_inbox 테이블 확인 실패: {}", e))?;
        pool.close().await;

        if exists.0 {
            Ok("PostgreSQL 연결 성공 (threads_inbox 테이블 확인됨)".to_string())
        } else {
            Err(
                "DB 연결은 성공했지만 `threads_inbox` 테이블이 존재하지 않습니다. 외부 서버 마이그레이션을 먼저 실행해 주세요."
                    .to_string(),
            )
        }
    })
    .await
}

/// Direct INSERT into external `threads_inbox` table (never alters/drops schema).
/// Returns `Ok(Some(id))` on new insert, `Ok(None)` if duplicate `source_ref`.
pub async fn insert_threads_inbox(
    db_url: String,
    project: Option<String>,
    visibility: String,
    category: String,
    abstract_summary: String,
    source_ref: String,
    metadata: serde_json::Value,
) -> Result<Option<String>, String> {
    run_db_async(async move {
        let pool = connect_pool_raw(&db_url, 2, 10).await?;
        let meta_obj = if metadata.is_object() {
            metadata
        } else {
            serde_json::json!({})
        };

        let row = sqlx::query(
            r#"
            INSERT INTO threads_inbox (
                source,
                project,
                visibility,
                category,
                abstract_summary,
                source_ref,
                metadata,
                status
            )
            VALUES (
                'd-tok',
                $1,
                $2,
                $3,
                $4,
                $5,
                COALESCE($6::jsonb, '{}'::jsonb),
                'pending'
            )
            ON CONFLICT (source_ref) DO NOTHING
            RETURNING id::text
            "#,
        )
        .bind(project)
        .bind(visibility)
        .bind(category)
        .bind(abstract_summary)
        .bind(source_ref)
        .bind(sqlx::types::Json(meta_obj))
        .fetch_optional(&pool)
        .await
        .map_err(|e| {
            let msg = format!("threads_inbox DB 저장 실패: {}", e);
            append_app_log("DB", &msg);
            msg
        })?;

        pool.close().await;
        match row {
            Some(r) => {
                let id_text = r.try_get::<String, _>(0).map_err(|e| {
                    let msg = format!("threads_inbox 반환 id 읽기 실패: {}", e);
                    append_app_log("DB", &msg);
                    msg
                })?;
                Ok(Some(id_text))
            }
            None => Ok(None),
        }
    })
    .await
}

// ================= d-tok App Storage CRUD (Sync wrappers over DB_RT) =================

pub fn pg_kv_get<T: DeserializeOwned + Send + 'static>(key: &str) -> Result<Option<T>, String> {
    let k = key.to_string();
    run_db_sync(async move {
        let pool = get_or_init_app_pool().await?;
        let row = sqlx::query("SELECT value FROM dtok_kv_store WHERE key = $1")
            .bind(&k)
            .fetch_optional(&pool)
            .await
            .map_err(|e| format!("dtok_kv_store 조회 실패({}): {}", k, e))?;

        match row {
            Some(r) => {
                let val: sqlx::types::Json<serde_json::Value> = r
                    .try_get("value")
                    .map_err(|e| format!("JSONB 디코딩 실패({}): {}", k, e))?;
                let parsed: T = serde_json::from_value(val.0)
                    .map_err(|e| format!("KV 역직렬화 실패({}): {}", k, e))?;
                Ok(Some(parsed))
            }
            None => Ok(None),
        }
    })
}

pub fn pg_kv_set<T: Serialize>(key: &str, value: &T) -> Result<(), String> {
    let k = key.to_string();
    let json_val =
        serde_json::to_value(value).map_err(|e| format!("KV 직렬화 실패({}): {}", k, e))?;
    run_db_sync(async move {
        let pool = get_or_init_app_pool().await?;
        sqlx::query(
            r#"
            INSERT INTO dtok_kv_store (key, value, updated_at)
            VALUES ($1, $2::jsonb, NOW())
            ON CONFLICT (key) DO UPDATE
            SET value = EXCLUDED.value, updated_at = NOW()
            "#,
        )
        .bind(&k)
        .bind(sqlx::types::Json(json_val))
        .execute(&pool)
        .await
        .map_err(|e| format!("dtok_kv_store 저장 실패({}): {}", k, e))?;
        Ok(())
    })
}

pub fn pg_kv_delete(key: &str) -> Result<(), String> {
    let k = key.to_string();
    run_db_sync(async move {
        let pool = get_or_init_app_pool().await?;
        sqlx::query("DELETE FROM dtok_kv_store WHERE key = $1")
            .bind(&k)
            .execute(&pool)
            .await
            .map_err(|e| format!("dtok_kv_store 삭제 실패({}): {}", k, e))?;
        Ok(())
    })
}

pub fn pg_load_chat_logs() -> Result<Vec<ChatMessage>, String> {
    run_db_sync(async move {
        let pool = get_or_init_app_pool().await?;
        let rows = sqlx::query(
            "SELECT role, content, timestamp, emotion FROM dtok_chat_logs ORDER BY id ASC",
        )
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("dtok_chat_logs 조회 실패: {}", e))?;

        let mut logs = Vec::with_capacity(rows.len());
        for r in rows {
            logs.push(ChatMessage {
                role: r.try_get("role").unwrap_or_default(),
                content: r.try_get("content").unwrap_or_default(),
                timestamp: r.try_get("timestamp").unwrap_or_default(),
                emotion: r.try_get("emotion").ok().flatten(),
            });
        }
        Ok(logs)
    })
}

pub fn pg_append_chat_log(
    role: &str,
    content: &str,
    timestamp: &str,
    emotion: Option<&str>,
) -> Result<(), String> {
    let r = role.to_string();
    let c = content.to_string();
    let ts = timestamp.to_string();
    let emo = emotion.map(|s| s.to_string());
    run_db_sync(async move {
        let pool = get_or_init_app_pool().await?;
        sqlx::query(
            "INSERT INTO dtok_chat_logs (role, content, timestamp, emotion) VALUES ($1, $2, $3, $4)",
        )
        .bind(r)
        .bind(c)
        .bind(ts)
        .bind(emo)
        .execute(&pool)
        .await
        .map_err(|e| format!("dtok_chat_logs 저장 실패: {}", e))?;
        Ok(())
    })
}

pub fn pg_replace_chat_logs(logs: Vec<ChatMessage>) -> Result<(), String> {
    run_db_sync(async move {
        let pool = get_or_init_app_pool().await?;
        let mut tx = pool
            .begin()
            .await
            .map_err(|e| format!("트랜잭션 시작 실패: {}", e))?;
        sqlx::query("DELETE FROM dtok_chat_logs")
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("dtok_chat_logs 초기화 실패: {}", e))?;
        for m in logs {
            sqlx::query(
                "INSERT INTO dtok_chat_logs (role, content, timestamp, emotion) VALUES ($1, $2, $3, $4)",
            )
            .bind(m.role)
            .bind(m.content)
            .bind(m.timestamp)
            .bind(m.emotion)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("dtok_chat_logs 일괄 저장 실패: {}", e))?;
        }
        tx.commit()
            .await
            .map_err(|e| format!("트랜잭션 커밋 실패: {}", e))?;
        Ok(())
    })
}

pub fn pg_update_chat_log_emotion(
    target_reply: &str,
    timestamp: &str,
    new_emotion: &str,
) -> Result<(), String> {
    let reply = target_reply.to_string();
    let ts = timestamp.to_string();
    let emo = new_emotion.to_string();
    run_db_sync(async move {
        let pool = get_or_init_app_pool().await?;
        sqlx::query(
            r#"
            UPDATE dtok_chat_logs
            SET emotion = $1
            WHERE id = (
                SELECT id FROM dtok_chat_logs
                WHERE role = 'assistant' AND content = $2 AND timestamp = $3
                ORDER BY id DESC
                LIMIT 1
            )
            "#,
        )
        .bind(emo)
        .bind(reply)
        .bind(ts)
        .execute(&pool)
        .await
        .map_err(|e| format!("dtok_chat_logs 이모지 수정 실패: {}", e))?;
        Ok(())
    })
}

pub fn pg_load_memos() -> Result<Vec<MemoItem>, String> {
    run_db_sync(async move {
        let pool = get_or_init_app_pool().await?;
        let rows = sqlx::query(
            "SELECT fact, score, confirmed, last_seen, last_decayed FROM dtok_memos ORDER BY confirmed DESC, score DESC",
        )
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("dtok_memos 조회 실패: {}", e))?;

        let mut items = Vec::with_capacity(rows.len());
        for r in rows {
            items.push(MemoItem {
                fact: r.try_get("fact").unwrap_or_default(),
                score: r.try_get("score").unwrap_or(3.0),
                confirmed: r.try_get("confirmed").unwrap_or(false),
                last_seen: r.try_get("last_seen").unwrap_or_default(),
                last_decayed: r.try_get("last_decayed").unwrap_or_default(),
            });
        }
        Ok(items)
    })
}

pub fn pg_save_memos(items: Vec<MemoItem>) -> Result<(), String> {
    run_db_sync(async move {
        let pool = get_or_init_app_pool().await?;
        let mut tx = pool
            .begin()
            .await
            .map_err(|e| format!("메모 트랜잭션 시작 실패: {}", e))?;
        sqlx::query("DELETE FROM dtok_memos")
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("dtok_memos 정리 실패: {}", e))?;
        for it in items {
            sqlx::query(
                r#"
                INSERT INTO dtok_memos (fact, score, confirmed, last_seen, last_decayed, updated_at)
                VALUES ($1, $2, $3, $4, $5, NOW())
                ON CONFLICT (fact) DO UPDATE
                SET score = EXCLUDED.score,
                    confirmed = EXCLUDED.confirmed,
                    last_seen = EXCLUDED.last_seen,
                    last_decayed = EXCLUDED.last_decayed,
                    updated_at = NOW()
                "#,
            )
            .bind(it.fact)
            .bind(it.score)
            .bind(it.confirmed)
            .bind(it.last_seen)
            .bind(it.last_decayed)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("dtok_memos 저장 실패: {}", e))?;
        }
        tx.commit()
            .await
            .map_err(|e| format!("메모 트랜잭션 커밋 실패: {}", e))?;
        Ok(())
    })
}

pub fn pg_load_alarms() -> Result<Vec<AlarmItem>, String> {
    run_db_sync(async move {
        let pool = get_or_init_app_pool().await?;
        let rows = sqlx::query("SELECT time, task FROM dtok_alarms ORDER BY id ASC")
            .fetch_all(&pool)
            .await
            .map_err(|e| format!("dtok_alarms 조회 실패: {}", e))?;

        let mut alarms = Vec::with_capacity(rows.len());
        for r in rows {
            alarms.push(AlarmItem {
                time: r.try_get("time").unwrap_or_default(),
                task: r.try_get("task").unwrap_or_default(),
            });
        }
        Ok(alarms)
    })
}

pub fn pg_save_alarms(alarms: Vec<AlarmItem>) -> Result<(), String> {
    run_db_sync(async move {
        let pool = get_or_init_app_pool().await?;
        let mut tx = pool
            .begin()
            .await
            .map_err(|e| format!("알람 트랜잭션 시작 실패: {}", e))?;
        sqlx::query("DELETE FROM dtok_alarms")
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("dtok_alarms 정리 실패: {}", e))?;
        for alm in alarms {
            sqlx::query("INSERT INTO dtok_alarms (time, task) VALUES ($1, $2)")
                .bind(alm.time)
                .bind(alm.task)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("dtok_alarms 저장 실패: {}", e))?;
        }
        tx.commit()
            .await
            .map_err(|e| format!("알람 트랜잭션 커밋 실패: {}", e))?;
        Ok(())
    })
}

pub fn pg_load_lora_samples() -> Result<Vec<LoraSample>, String> {
    run_db_sync(async move {
        let pool = get_or_init_app_pool().await?;
        let rows = sqlx::query(
            "SELECT messages, target_reply, emotion, timestamp, saved_at FROM dtok_lora_samples ORDER BY id ASC",
        )
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("dtok_lora_samples 조회 실패: {}", e))?;

        let mut samples = Vec::with_capacity(rows.len());
        for r in rows {
            let msgs_json: sqlx::types::Json<Vec<LoraContextMessage>> = r
                .try_get("messages")
                .unwrap_or_else(|_| sqlx::types::Json(Vec::new()));
            samples.push(LoraSample {
                messages: msgs_json.0,
                target_reply: r.try_get("target_reply").unwrap_or_default(),
                emotion: r.try_get("emotion").unwrap_or_default(),
                timestamp: r.try_get("timestamp").unwrap_or_default(),
                saved_at: r.try_get("saved_at").unwrap_or_default(),
            });
        }
        Ok(samples)
    })
}

pub fn pg_write_lora_samples(samples: Vec<LoraSample>) -> Result<(), String> {
    run_db_sync(async move {
        let pool = get_or_init_app_pool().await?;
        let mut tx = pool
            .begin()
            .await
            .map_err(|e| format!("LoRA 트랜잭션 시작 실패: {}", e))?;
        sqlx::query("DELETE FROM dtok_lora_samples")
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("dtok_lora_samples 정리 실패: {}", e))?;
        for s in samples {
            sqlx::query(
                r#"
                INSERT INTO dtok_lora_samples (messages, target_reply, emotion, timestamp, saved_at)
                VALUES ($1::jsonb, $2, $3, $4, $5)
                "#,
            )
            .bind(sqlx::types::Json(s.messages))
            .bind(s.target_reply)
            .bind(s.emotion)
            .bind(s.timestamp)
            .bind(s.saved_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("dtok_lora_samples 저장 실패: {}", e))?;
        }
        tx.commit()
            .await
            .map_err(|e| format!("LoRA 트랜잭션 커밋 실패: {}", e))?;
        Ok(())
    })
}

/// One-time helper to copy existing local JSON files into PostgreSQL `dtok_*` tables.
pub async fn migrate_json_to_postgres(
    db_url: String,
    chat_logs: Vec<ChatMessage>,
    memos: Vec<MemoItem>,
    alarms: Vec<AlarmItem>,
    lora_samples: Vec<LoraSample>,
    profile: UserProfile,
    state: InternalState,
    context: ConversationContext,
    session: SessionInfo,
    music_library: Option<MusicLibrarySnapshot>,
) -> Result<MigrationSummary, String> {
    run_db_async(async move {
        let pool = connect_pool_raw(&db_url, 2, 10).await?;
        ensure_dtok_schema(&pool).await?;

        let mut tx = pool
            .begin()
            .await
            .map_err(|e| format!("마이그레이션 트랜잭션 시작 실패: {}", e))?;

        let chat_count = chat_logs.len();
        if !chat_logs.is_empty() {
            sqlx::query("DELETE FROM dtok_chat_logs")
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("chat_logs 초기화 실패: {}", e))?;
            for m in chat_logs {
                sqlx::query(
                    "INSERT INTO dtok_chat_logs (role, content, timestamp, emotion) VALUES ($1, $2, $3, $4)",
                )
                .bind(m.role)
                .bind(m.content)
                .bind(m.timestamp)
                .bind(m.emotion)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("chat_logs 마이그레이션 실패: {}", e))?;
            }
        }

        let memo_count = memos.len();
        for it in memos {
            sqlx::query(
                r#"
                INSERT INTO dtok_memos (fact, score, confirmed, last_seen, last_decayed, updated_at)
                VALUES ($1, $2, $3, $4, $5, NOW())
                ON CONFLICT (fact) DO UPDATE
                SET score = EXCLUDED.score,
                    confirmed = EXCLUDED.confirmed,
                    last_seen = EXCLUDED.last_seen,
                    last_decayed = EXCLUDED.last_decayed,
                    updated_at = NOW()
                "#,
            )
            .bind(it.fact)
            .bind(it.score)
            .bind(it.confirmed)
            .bind(it.last_seen)
            .bind(it.last_decayed)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("memos 마이그레이션 실패: {}", e))?;
        }

        let alarm_count = alarms.len();
        if !alarms.is_empty() {
            sqlx::query("DELETE FROM dtok_alarms")
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("alarms 초기화 실패: {}", e))?;
            for alm in alarms {
                sqlx::query("INSERT INTO dtok_alarms (time, task) VALUES ($1, $2)")
                    .bind(alm.time)
                    .bind(alm.task)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| format!("alarms 마이그레이션 실패: {}", e))?;
            }
        }

        let lora_count = lora_samples.len();
        if !lora_samples.is_empty() {
            sqlx::query("DELETE FROM dtok_lora_samples")
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("lora_samples 초기화 실패: {}", e))?;
            for s in lora_samples {
                sqlx::query(
                    "INSERT INTO dtok_lora_samples (messages, target_reply, emotion, timestamp, saved_at) VALUES ($1::jsonb, $2, $3, $4, $5)",
                )
                .bind(sqlx::types::Json(s.messages))
                .bind(s.target_reply)
                .bind(s.emotion)
                .bind(s.timestamp)
                .bind(s.saved_at)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("lora_samples 마이그레이션 실패: {}", e))?;
            }
        }

        let mut kv_entries = 0usize;
        let kv_pairs: Vec<(&str, serde_json::Value)> = vec![
            (
                "profile",
                serde_json::to_value(&profile).unwrap_or_else(|_| serde_json::json!({})),
            ),
            (
                "state",
                serde_json::to_value(&state).unwrap_or_else(|_| serde_json::json!({})),
            ),
            (
                "context",
                serde_json::to_value(&context).unwrap_or_else(|_| serde_json::json!({})),
            ),
            (
                "session",
                serde_json::to_value(&session).unwrap_or_else(|_| serde_json::json!({})),
            ),
        ];

        for (k, v) in kv_pairs {
            sqlx::query(
                r#"
                INSERT INTO dtok_kv_store (key, value, updated_at)
                VALUES ($1, $2::jsonb, NOW())
                ON CONFLICT (key) DO UPDATE
                SET value = EXCLUDED.value, updated_at = NOW()
                "#,
            )
            .bind(k)
            .bind(sqlx::types::Json(v))
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("kv_store({}) 마이그레이션 실패: {}", k, e))?;
            kv_entries += 1;
        }

        if let Some(music) = music_library {
            let v = serde_json::to_value(&music).unwrap_or_else(|_| serde_json::json!({}));
            sqlx::query(
                r#"
                INSERT INTO dtok_kv_store (key, value, updated_at)
                VALUES ('music_library', $1::jsonb, NOW())
                ON CONFLICT (key) DO UPDATE
                SET value = EXCLUDED.value, updated_at = NOW()
                "#,
            )
            .bind(sqlx::types::Json(v))
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("kv_store(music_library) 마이그레이션 실패: {}", e))?;
            kv_entries += 1;
        }

        tx.commit()
            .await
            .map_err(|e| format!("마이그레이션 커밋 실패: {}", e))?;
        pool.close().await;

        let message = format!(
            "가져오기 완료: 대화 {}건, 메모 {}건, 알람 {}건, LoRA {}건, 상태 {}건",
            chat_count, memo_count, alarm_count, lora_count, kv_entries
        );
        Ok(MigrationSummary {
            chat_logs: chat_count,
            memos: memo_count,
            alarms: alarm_count,
            lora_samples: lora_count,
            kv_entries,
            message,
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_run_db_sync_reports_panic_payload() {
        let res: Result<(), String> = run_db_sync(async {
            panic!("boom: simulated db panic");
        });
        let err = res.unwrap_err();
        assert!(err.contains("패닉"), "unexpected err: {}", err);
        assert!(
            err.contains("boom: simulated db panic"),
            "unexpected err: {}",
            err
        );
    }

    #[tokio::test]
    async fn test_run_db_async_reports_panic_payload() {
        let res: Result<(), String> = run_db_async(async {
            panic!("boom: simulated async db panic");
        })
        .await;
        let err = res.unwrap_err();
        assert!(err.contains("패닉"), "unexpected err: {}", err);
        assert!(
            err.contains("boom: simulated async db panic"),
            "unexpected err: {}",
            err
        );
    }
}
