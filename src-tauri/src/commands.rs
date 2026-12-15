use crate::config::{self, AppConfig, Project};
use crate::dingtalk;
use crate::relay;
use crate::engine_api;
use crate::state::AppState;
use crate::supervisor::{self, LogLine, ProjectStatus};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_opener::OpenerExt;

#[derive(Serialize)]
pub struct EngineInfo {
    pub found: bool,
    pub path: String,
    pub version: String,
    pub error: Option<String>,
}

#[derive(Serialize)]
pub struct RelayInfo {
    pub port: u16,
    pub running: bool,
}

fn new_id() -> String {
    format!("p{}", chrono::Utc::now().timestamp_millis())
}

fn validate_port(port: u16) -> Result<(), String> {
    if port < 1024 {
        return Err("端口需要大于 1023".to_string());
    }
    Ok(())
}

fn ensure_unique_port(cfg: &AppConfig, port: u16, except_id: Option<&str>) -> Result<(), String> {
    if let Some(other) = cfg
        .projects
        .iter()
        .find(|p| p.port == port && Some(p.id.as_str()) != except_id)
    {
        return Err(format!("端口 {port} 已被项目「{}」占用", other.name));
    }
    if cfg.relay_port == port {
        return Err(format!("端口 {port} 被本地通知转发占用，请换一个"));
    }
    Ok(())
}

#[tauri::command]
pub async fn get_config(state: State<'_, AppState>) -> Result<AppConfig, String> {
    Ok(state.config.read().await.clone())
}

#[tauri::command]
pub async fn save_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: AppConfig,
) -> Result<(), String> {
    validate_port(config.relay_port)?;
    if config.projects.iter().any(|p| p.port == config.relay_port) {
        return Err(format!(
            "通知转发端口 {} 与某个项目的引擎端口冲突，请换一个",
            config.relay_port
        ));
    }

    let old = state.config.read().await.clone();
    config::save(&config)?;
    {
        let mut guard = state.config.write().await;
        *guard = config.clone();
    }

    if old.relay_port != config.relay_port {
        if let Err(e) = relay::start(app.clone()).await {
            eprintln!("agentdeck: relay restart failed: {e}");
            return Err(format!("通知转发服务启动失败：{e}"));
        }
    }

    if old.autostart != config.autostart {
        let manager = app.autolaunch();
        let result = if config.autostart {
            manager.enable()
        } else {
            manager.disable()
        };
        if let Err(e) = result {
            eprintln!("agentdeck: autostart toggle failed: {e}");
        }
    }

    let _ = app.emit("config-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn detect_engine(state: State<'_, AppState>) -> Result<EngineInfo, String> {
    let configured = state.config.read().await.engine_path.clone();
    match supervisor::resolve_engine(&configured) {
        Ok(path) => {
            let version = tokio::process::Command::new(&path)
                .arg("--version")
                .output()
                .await
                .ok()
                .map(|out| {
                    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if text.is_empty() {
                        String::from_utf8_lossy(&out.stderr).trim().to_string()
                    } else {
                        text
                    }
                })
                .unwrap_or_default();
            Ok(EngineInfo {
                found: true,
                path: path.to_string_lossy().to_string(),
                version,
                error: None,
            })
        }
        Err(e) => Ok(EngineInfo {
            found: false,
            path: String::new(),
            version: String::new(),
            error: Some(e),
        }),
    }
}

#[tauri::command]
pub async fn add_project(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    workflow_path: String,
    port: u16,
) -> Result<Project, String> {
    if !std::path::Path::new(&workflow_path).is_file() {
        return Err(format!("找不到文件：{workflow_path}"));
    }
    validate_port(port)?;
    let mut cfg = state.config.read().await.clone();
    ensure_unique_port(&cfg, port, None)?;

    let project = Project {
        id: new_id(),
        name: if name.trim().is_empty() {
            workflow_path
                .split('/')
                .next_back()
                .unwrap_or("项目")
                .to_string()
        } else {
            name.trim().to_string()
        },
        workflow_path,
        port,
        env_file: None,
        auto_start: false,
    };
    cfg.projects.push(project.clone());
    config::save(&cfg)?;
    {
        let mut guard = state.config.write().await;
        *guard = cfg;
    }
    let _ = app.emit("config-changed", ());
    Ok(project)
}

#[tauri::command]
pub async fn update_project(
    app: AppHandle,
    state: State<'_, AppState>,
    project: Project,
) -> Result<(), String> {
    if !std::path::Path::new(&project.workflow_path).is_file() {
        return Err(format!("找不到文件：{}", project.workflow_path));
    }
    validate_port(project.port)?;

    let mut cfg = state.config.read().await.clone();
    ensure_unique_port(&cfg, project.port, Some(&project.id))?;
    let index = cfg
        .projects
        .iter()
        .position(|p| p.id == project.id)
        .ok_or_else(|| "项目不存在".to_string())?;

    let port_changed = cfg.projects[index].port != project.port;
    let was_running = state.is_running(&project.id);
    cfg.projects[index] = project.clone();
    config::save(&cfg)?;
    {
        let mut guard = state.config.write().await;
        *guard = cfg;
    }

    if was_running && port_changed {
        supervisor::stop(&state, &project.id)?;
        wait_for_exit(&state, &project.id, 6).await;
        supervisor::start(app.clone(), &state, &project).await?;
    }

    let _ = app.emit("config-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn remove_project(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
) -> Result<(), String> {
    supervisor::stop(&state, &project_id)?;
    wait_for_exit(&state, &project_id, 4).await;

    let mut cfg = state.config.read().await.clone();
    cfg.projects.retain(|p| p.id != project_id);
    config::save(&cfg)?;
    {
        let mut guard = state.config.write().await;
        *guard = cfg;
    }
    if let Ok(mut logs) = state.logs.lock() {
        logs.remove(&project_id);
    }
    let _ = app.emit("config-changed", ());
    Ok(())
}

async fn wait_for_exit(state: &AppState, project_id: &str, seconds: u64) {
    for _ in 0..(seconds * 10) {
        if !state.is_running(project_id) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

async fn project_by_id(state: &AppState, project_id: &str) -> Result<Project, String> {
    let cfg = state.config.read().await;
    cfg.projects
        .iter()
        .find(|p| p.id == project_id)
        .cloned()
        .ok_or_else(|| "项目不存在".to_string())
}

#[tauri::command]
pub async fn start_project(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
) -> Result<u32, String> {
    let project = project_by_id(&state, &project_id).await?;
    supervisor::start(app, &state, &project).await
}

#[tauri::command]
pub async fn stop_project(state: State<'_, AppState>, project_id: String) -> Result<(), String> {
    supervisor::stop(&state, &project_id)
}

#[tauri::command]
pub async fn restart_project(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
) -> Result<u32, String> {
    let project = project_by_id(&state, &project_id).await?;
    supervisor::stop(&state, &project_id)?;
    wait_for_exit(&state, &project_id, 8).await;
    supervisor::start(app, &state, &project).await
}

#[tauri::command]
pub async fn get_status(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<ProjectStatus, String> {
    let project = project_by_id(&state, &project_id).await?;
    let mut status = supervisor::status(&state, &project);
    // An engine started outside the app (a terminal, launchd, a server) still
    // serves its API; surface it so the dashboard can follow along.
    if !status.running {
        status.attached = engine_api::health(&state.client, project.port).await;
    }
    Ok(status)
}

#[tauri::command]
pub async fn get_state(state: State<'_, AppState>, project_id: String) -> Result<Value, String> {
    let project = project_by_id(&state, &project_id).await?;
    engine_api::state(&state.client, project.port).await
}

#[tauri::command]
pub async fn get_runs(
    state: State<'_, AppState>,
    project_id: String,
    limit: Option<u32>,
) -> Result<Value, String> {
    let project = project_by_id(&state, &project_id).await?;
    engine_api::runs(&state.client, project.port, limit.unwrap_or(30)).await
}

#[tauri::command]
pub async fn get_logs(
    state: State<'_, AppState>,
    project_id: String,
    limit: Option<usize>,
) -> Result<Vec<LogLine>, String> {
    let limit = limit.unwrap_or(800);
    let logs = state.logs.lock().map_err(|_| "日志被占用".to_string())?;
    Ok(logs
        .get(&project_id)
        .map(|buf| {
            buf.iter()
                .rev()
                .take(limit)
                .rev()
                .cloned()
                .collect::<Vec<_>>()
        })
        .unwrap_or_default())
}

#[tauri::command]
pub async fn open_dashboard(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
) -> Result<(), String> {
    let project = project_by_id(&state, &project_id).await?;
    open_dashboard_for(&app, &project)
}

pub fn open_dashboard_for(app: &AppHandle, project: &Project) -> Result<(), String> {
    let label = format!("dashboard-{}", project.id);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    let url = format!("http://127.0.0.1:{}/ui/", project.port);
    let parsed = url
        .parse()
        .map_err(|e| format!("看板地址无效（{url}）：{e}"))?;
    WebviewWindowBuilder::new(app, &label, WebviewUrl::External(parsed))
        .title(format!("完整看板 · {}", project.name))
        .inner_size(1320.0, 880.0)
        .min_inner_size(960.0, 600.0)
        .build()
        .map_err(|e| format!("打开看板窗口失败：{e}"))?;
    Ok(())
}

#[tauri::command]
pub async fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| format!("打开链接失败：{e}"))
}

#[tauri::command]
pub async fn test_dingtalk(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let cfg = state.config.read().await.dingtalk.clone();
    if cfg.webhook_url.trim().is_empty() {
        return Err("请先填写钉钉机器人 Webhook 地址".to_string());
    }
    let payload = dingtalk::test_payload(&app.package_info().name);
    dingtalk::send(&state.client, &cfg, &payload, None).await?;
    Ok("测试消息已发送，请查看钉钉群".to_string())
}

#[tauri::command]
pub async fn relay_info(state: State<'_, AppState>) -> Result<RelayInfo, String> {
    let port = state.config.read().await.relay_port;
    let running = state
        .relay_stop
        .lock()
        .map(|slot| slot.is_some())
        .unwrap_or(false);
    Ok(RelayInfo { port, running })
}

#[tauri::command]
pub async fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();
    if enabled {
        manager.enable().map_err(|e| e.to_string())
    } else {
        manager.disable().map_err(|e| e.to_string())
    }
}
