use crate::dingtalk;
use crate::state::AppState;
use axum::{
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use tokio::net::TcpListener;

pub fn stop(app: &AppHandle) {
    let state = app.state::<AppState>();
    let sender = state.relay_stop.lock().ok().and_then(|mut slot| slot.take());
    if let Some(tx) = sender {
        let _ = tx.send(());
    }
}

/// Start the local webhook relay. Returns the bound port.
pub async fn start(app: AppHandle) -> Result<u16, String> {
    stop(&app);
    let port = {
        let state = app.state::<AppState>();
        let cfg = state.config.read().await;
        cfg.relay_port
    };

    let listener = TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| format!("无法监听 127.0.0.1:{port}：{e}"))?;

    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let stop = app.state::<AppState>().relay_stop.clone();
    if let Ok(mut slot) = stop.lock() {
        *slot = Some(tx);
    }

    let router = Router::new()
        .route("/health", get(health))
        .route("/notify", post(notify))
        .route("/notify/:project_id", post(notify_project))
        .with_state(app.clone());

    tauri::async_runtime::spawn(async move {
        let server = axum::serve(listener, router).with_graceful_shutdown(async move {
            let _ = rx.await;
        });
        if let Err(e) = server.await {
            eprintln!("sortie-desktop: relay stopped: {e}");
        }
    });

    Ok(port)
}

async fn health() -> Json<Value> {
    Json(json!({ "ok": true, "service": "sortie-desktop-relay" }))
}

async fn notify(State(app): State<AppHandle>, body: Bytes) -> StatusCode {
    match serde_json::from_slice::<Value>(&body) {
        Ok(payload) => handle_payload(&app, None, payload),
        Err(_) => StatusCode::BAD_REQUEST,
    }
}

async fn notify_project(
    State(app): State<AppHandle>,
    Path(project_id): Path<String>,
    body: Bytes,
) -> StatusCode {
    match serde_json::from_slice::<Value>(&body) {
        Ok(payload) => handle_payload(&app, Some(project_id), payload),
        Err(_) => StatusCode::BAD_REQUEST,
    }
}

fn handle_payload(app: &AppHandle, project_id: Option<String>, payload: Value) -> StatusCode {
    let state = app.state::<AppState>();
    let event = payload
        .get("event_type")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let (project_name, project_id) = {
        // Look up the project for a nicer message; fall back to the id in the URL.
        let projects = state
            .config
            .try_read()
            .map(|cfg| cfg.projects.clone())
            .unwrap_or_default();
        let found = project_id
            .as_ref()
            .and_then(|id| projects.iter().find(|p| &p.id == id))
            .or_else(|| projects.first());
        match found {
            Some(p) => (Some(p.name.clone()), Some(p.id.clone())),
            None => (None, project_id.clone()),
        }
    };

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let cfg = state.config.read().await.clone();

        let (title, text) = dingtalk::build_message(&payload, project_name.as_deref());

        // agent.message payloads carry no event_type; treat them as that event.
        let allowed = if event.is_empty() {
            cfg.dingtalk.events.iter().any(|e| e == "agent.message")
        } else {
            cfg.dingtalk.events.iter().any(|e| e == &event)
        };
        if !allowed {
            return;
        }

        if cfg.notify_os {
            let body = payload
                .get("body")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let _ = app
                .notification()
                .builder()
                .title(&title)
                .body(&body)
                .show();
        }

        if !cfg.dingtalk.enabled {
            return;
        }
        if cfg.dingtalk.webhook_url.trim().is_empty() {
            return;
        }

        let result = dingtalk::send(&state.client, &cfg.dingtalk, &payload, project_name.as_deref()).await;
        if let Some(id) = project_id.as_deref() {
            match &result {
                Ok(()) => state.push_log(
                    id,
                    "system",
                    format!("已推送钉钉通知：{}", title),
                ),
                Err(e) => state.push_log(
                    id,
                    "system",
                    format!("钉钉通知发送失败：{e}"),
                ),
            }
        }
        let _ = app.emit(
            "dingtalk-result",
            json!({
                "ok": result.is_ok(),
                "message": match &result { Ok(()) => "已发送".to_string(), Err(e) => e.clone() },
                "title": title,
                "text": text,
            }),
        );
    });

    StatusCode::ACCEPTED
}
