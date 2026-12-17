use chrono::Local;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

use crate::config::IDLE_MINUTES;
use crate::storage::{
    load_alarms, reset_start_time, save_alarms, save_shutdown_time, AlarmItem,
};

static LAST_ACTIVITY_TS: AtomicI64 = AtomicI64::new(0);
static IDLE_TRIGGERED: AtomicBool = AtomicBool::new(false);

pub fn touch_activity() {
    LAST_ACTIVITY_TS.store(Local::now().timestamp(), Ordering::SeqCst);
    IDLE_TRIGGERED.store(false, Ordering::SeqCst);
}

pub fn start_background_timers(app: AppHandle) {
    touch_activity();

    let app_alarm = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(2));
        loop {
            interval.tick().await;
            check_alarms(&app_alarm);
        }
    });

    let app_sleep = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        let mut last_tick = Local::now().timestamp();
        loop {
            interval.tick().await;
            let now = Local::now().timestamp();
            if now - last_tick > 600 {
                // System was asleep for > 10 minutes
                save_shutdown_time();
                reset_start_time(Local::now());
                let _ = app_sleep.emit("dtok://wake", ());
            }
            last_tick = now;
        }
    });

    let app_idle = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(30));
        loop {
            interval.tick().await;
            let last = LAST_ACTIVITY_TS.load(Ordering::SeqCst);
            if last > 0 {
                let now = Local::now().timestamp();
                let idle_seconds = (IDLE_MINUTES as i64) * 60;
                if now - last >= idle_seconds {
                    let already_triggered = IDLE_TRIGGERED.swap(true, Ordering::SeqCst);
                    if !already_triggered {
                        let _ = app_idle.emit("dtok://idle", ());
                    }
                }
            }
        }
    });
}

fn check_alarms(app: &AppHandle) {
    let alarms = load_alarms();
    if alarms.is_empty() {
        return;
    }

    let now_str = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let mut due: Vec<AlarmItem> = Vec::new();
    let mut remaining: Vec<AlarmItem> = Vec::new();

    for alm in alarms {
        if alm.time <= now_str {
            due.push(alm);
        } else {
            remaining.push(alm);
        }
    }

    if !due.is_empty() {
        save_alarms(&remaining);
        let tasks_str = due
            .iter()
            .map(|a| a.task.clone())
            .collect::<Vec<_>>()
            .join(", ");
        let _ = app.emit("dtok://alarm", tasks_str);
    }
}
