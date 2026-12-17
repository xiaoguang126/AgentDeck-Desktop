use crate::config::{self, AppConfig, Project};
use crate::dingtalk;
use crate::issues;
use crate::relay;
use crate::engine_api;
use crate::project_template::{self, NewProjectInput};
use crate::workflow_edit::WorkflowSettings;
use crate::state::AppState;
use crate::supervisor::{self, LogLine, ProjectStatus};
use crate::workflow_meta;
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
    pub bundled: bool,
    pub error: Option<String>,
}

#[derive(Serialize)]
pub struct ModelsInfo {
    pub models: Vec<String>,
    pub error: Option<String>,
}

#[derive(Serialize)]
pub struct RelayInfo {
    pub port: u16,
    pub running: bool,
}

#[derive(Serialize)]
pub struct CreateProjectResult {
    pub project: Project,
    pub warnings: Vec<String>,
    pub validation: String,
    pub valid: bool,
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
                bundled: supervisor::is_bundled(&path),
                path: path.to_string_lossy().to_string(),
                version,
                error: None,
            })
        }
        Err(e) => Ok(EngineInfo {
            found: false,
            bundled: false,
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
    if cfg
        .projects
        .iter()
        .any(|project| project.workflow_path == workflow_path)
    {
        return Err(format!("这个 WORKFLOW.md 已经添加过：{workflow_path}"));
    }

    let env_file = std::path::Path::new(&workflow_path)
        .parent()
        .map(|dir| dir.join(".env"))
        .filter(|env| env.is_file())
        .map(|env| env.to_string_lossy().to_string());

    let meta = workflow_meta::read(std::path::Path::new(&workflow_path));
    let project = Project {
        id: new_id(),
        name: if name.trim().is_empty() {
            std::path::Path::new(&workflow_path)
                .parent()
                .and_then(|dir| dir.file_name())
                .map(|dir| dir.to_string_lossy().to_string())
                .unwrap_or_else(|| "项目".to_string())
        } else {
            name.trim().to_string()
        },
        workflow_path,
        port,
        env_file,
        auto_start: false,
        repo: meta.repo.unwrap_or_default(),
        base_branch: meta.base_branch.unwrap_or_default(),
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

fn validate_repo(repo: &str) -> Result<(), String> {
    let (owner, name) = repo
        .split_once('/')
        .ok_or_else(|| "仓库要写成 owner/repo".to_string())?;
    let ok = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if !ok(owner) || !ok(name) {
        return Err("仓库要写成 owner/repo，只允许字母、数字、-、_、.".to_string());
    }
    Ok(())
}

fn validate_label(label: &str, field: &str) -> Result<(), String> {
    if label.trim().is_empty() || label.chars().any(|c| c.is_whitespace()) {
        return Err(format!("{field}不能为空，也不能包含空格"));
    }
    Ok(())
}

async fn validate_workflow(state: &AppState, path: &std::path::Path) -> (bool, String) {
    let configured = state.config.read().await.engine_path.clone();
    let binary = match supervisor::resolve_engine(&configured) {
        Ok(binary) => binary,
        Err(e) => return (false, e),
    };
    let dir = path.parent().unwrap_or_else(|| std::path::Path::new("."));
    let mut cmd = tokio::process::Command::new(binary);
    cmd.arg("validate").arg(path).current_dir(dir);
    // validate has no --env-file flag, so mirror the project .env into the
    // child environment; otherwise $AGENTDECK_GITHUB_TOKEN looks empty.
    for (key, value) in config::read_env_file(&dir.join(".env")) {
        cmd.env(key, value);
    }
    match cmd.output().await {
        Ok(output) => {
            let mut text = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            if !err.is_empty() {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&err);
            }
            (output.status.success(), text)
        }
        Err(e) => (false, format!("无法运行引擎校验：{e}")),
    }
}

#[tauri::command]
pub async fn list_models() -> Result<ModelsInfo, String> {
    let Some(binary) = supervisor::resolve_binary("opencode") else {
        return Ok(ModelsInfo {
            models: Vec::new(),
            error: Some("没有找到 opencode 命令，无法读取模型列表".to_string()),
        });
    };
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(8),
        tokio::process::Command::new(binary).arg("models").output(),
    )
    .await;

    match output {
        Ok(Ok(output)) if output.status.success() => {
            let mut models: Vec<String> = String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_string)
                .collect();
            models.sort();
            models.dedup();
            Ok(ModelsInfo { models, error: None })
        }
        Ok(Ok(output)) => Ok(ModelsInfo {
            models: Vec::new(),
            error: Some(format!(
                "opencode models 失败：{}",
                String::from_utf8_lossy(&output.stderr).trim()
            )),
        }),
        Ok(Err(e)) => Ok(ModelsInfo {
            models: Vec::new(),
            error: Some(format!("无法运行 opencode：{e}")),
        }),
        Err(_) => Ok(ModelsInfo {
            models: Vec::new(),
            error: Some("opencode models 超时".to_string()),
        }),
    }
}

#[tauri::command]
pub async fn preview_project(
    state: State<'_, AppState>,
    input: NewProjectInput,
) -> Result<String, String> {
    let relay_port = state.config.read().await.relay_port;
    Ok(project_template::render(
        &input,
        "preview",
        "~/AgentDeck/workspaces/preview",
        relay_port,
    ))
}

#[tauri::command]
pub async fn create_project(
    app: AppHandle,
    state: State<'_, AppState>,
    input: NewProjectInput,
) -> Result<CreateProjectResult, String> {
    validate_repo(&input.repo)?;
    validate_label(&input.status_todo, "待办状态")?;
    validate_label(&input.status_doing, "进行中状态")?;
    validate_label(&input.status_review, "评审状态")?;
    validate_label(&input.status_done, "完成状态")?;
    validate_port(input.port)?;

    let dir = std::path::PathBuf::from(input.directory.trim());
    if !dir.is_absolute() {
        return Err("项目目录需要是绝对路径".to_string());
    }
    let workflow_path = dir.join("WORKFLOW.md");
    if workflow_path.exists() {
        return Err(format!(
            "{} 已存在，请换一个目录，或用「导入已有 WORKFLOW.md」",
            workflow_path.display()
        ));
    }

    let mut cfg = state.config.read().await.clone();
    ensure_unique_port(&cfg, input.port, None)?;
    if cfg
        .projects
        .iter()
        .any(|project| project.workflow_path == workflow_path.to_string_lossy())
    {
        return Err(format!("这个 WORKFLOW.md 已经添加过：{}", workflow_path.display()));
    }
    if cfg
        .projects
        .iter()
        .any(|project| !project.repo.is_empty() && project.repo.eq_ignore_ascii_case(&input.repo))
    {
        return Err(format!("仓库 {} 已经有对应的项目了", input.repo));
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建目录 {}: {e}", dir.display()))?;

    let project_id = new_id();
    let home = dirs::home_dir().ok_or_else(|| "找不到用户目录".to_string())?;
    let workspace_root = readable_workspace_root(&home, &input.repo)
        .to_string_lossy()
        .to_string();

    let rendered = project_template::render(&input, &project_id, &workspace_root, cfg.relay_port);
    std::fs::write(&workflow_path, rendered).map_err(|e| format!("写入 WORKFLOW.md 失败：{e}"))?;

    let token = input
        .token
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string);
    let mut warnings = Vec::new();

    if let Some(token) = token.as_deref() {
        let env_path = dir.join(".env");
        let mut content = std::fs::read_to_string(&env_path).unwrap_or_default();
        for key in ["AGENTDECK_GITHUB_TOKEN", "GH_TOKEN"] {
            let has = content.lines().any(|line| line.starts_with(&format!("{key}=")));
            if !has {
                if !content.is_empty() && !content.ends_with('\n') {
                    content.push('\n');
                }
                content.push_str(&format!("{key}={token}\n"));
            }
        }
        std::fs::write(&env_path, content).map_err(|e| format!("写入 .env 失败：{e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&env_path, std::fs::Permissions::from_mode(0o600));
        }

        if input.create_labels {
            warnings.extend(
                project_template::ensure_labels(&state.client, token, &input.repo, &input).await,
            );
        }
    } else {
        warnings.push(
            "没有填写 GitHub Token：引擎和 gh 需要 AGENTDECK_GITHUB_TOKEN / GH_TOKEN 才能拉取私有仓库、推送和创建 PR。"
                .to_string(),
        );
    }

    let env_path = dir.join(".env");
    if let Some(token) = token.as_deref() {
        cfg.github_token = token.to_string();
    }

    let project = Project {
        id: project_id,
        name: if input.name.trim().is_empty() {
            input.repo.clone()
        } else {
            input.name.trim().to_string()
        },
        workflow_path: workflow_path.to_string_lossy().to_string(),
        port: input.port,
        env_file: env_path
            .is_file()
            .then(|| env_path.to_string_lossy().to_string()),
        auto_start: false,
        repo: input.repo.trim().to_string(),
        base_branch: input.base_branch.trim().to_string(),
    };

    cfg.projects.push(project.clone());
    config::save(&cfg)?;
    {
        let mut guard = state.config.write().await;
        *guard = cfg;
    }

    let (valid, validation) = validate_workflow(&state, &workflow_path).await;
    let _ = app.emit("config-changed", ());

    Ok(CreateProjectResult {
        project,
        warnings,
        validation,
        valid,
    })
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

fn last_log_lines(state: &AppState, project_id: &str, count: usize) -> String {
    state
        .logs
        .lock()
        .ok()
        .and_then(|logs| logs.get(project_id).cloned())
        .map(|buffer| {
            buffer
                .iter()
                .rev()
                .take(count)
                .rev()
                .map(|line| line.line.clone())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

/// Poll /livez after a spawn so the caller only reports success once the API
/// answers. A process that exits early returns its last log lines instead.
async fn wait_until_ready(state: &AppState, project_id: &str, port: u16) {
    for _ in 0..34 {
        if engine_api::health(&state.client, port).await {
            return;
        }
        if !state.is_running(project_id) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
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
    let pid = supervisor::start(app, &state, &project).await?;
    wait_until_ready(&state, &project_id, project.port).await;
    if !state.is_running(&project_id) {
        let tail = last_log_lines(&state, &project_id, 8);
        return Err(format!("引擎启动后立即退出了：\n{tail}"));
    }
    Ok(pid)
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
    let pid = supervisor::start(app, &state, &project).await?;
    wait_until_ready(&state, &project_id, project.port).await;
    if !state.is_running(&project_id) {
        let tail = last_log_lines(&state, &project_id, 8);
        return Err(format!("引擎重启后立即退出了：\n{tail}"));
    }
    Ok(pid)
}

#[tauri::command]
pub async fn read_workspace_root(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<String, String> {
    let project = project_by_id(&state, &project_id).await?;
    let workflow = std::path::Path::new(&project.workflow_path);
    let root = crate::workflow_edit::workspace_root(workflow).unwrap_or_else(|| {
        dirs::home_dir()
            .unwrap_or_default()
            .join("AgentDeck")
            .join("workspaces")
            .join(&project.id)
            .to_string_lossy()
            .to_string()
    });
    Ok(root)
}

#[tauri::command]
pub async fn read_project_model(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<String, String> {
    let project = project_by_id(&state, &project_id).await?;
    Ok(crate::workflow_edit::read_model(std::path::Path::new(&project.workflow_path))
        .unwrap_or_default())
}

#[tauri::command]
pub async fn write_project_model(
    state: State<'_, AppState>,
    project_id: String,
    model: String,
) -> Result<(), String> {
    let project = project_by_id(&state, &project_id).await?;
    if !std::path::Path::new(&project.workflow_path).is_file() {
        return Err(format!("找不到文件：{}", project.workflow_path));
    }
    crate::workflow_edit::write_model(
        std::path::Path::new(&project.workflow_path),
        model.trim(),
    )
}

#[tauri::command]
pub async fn read_workflow_settings(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<WorkflowSettings, String> {
    let project = project_by_id(&state, &project_id).await?;
    Ok(crate::workflow_edit::read_settings(std::path::Path::new(
        &project.workflow_path,
    )))
}

#[tauri::command]
pub async fn write_workflow_settings(
    state: State<'_, AppState>,
    project_id: String,
    settings: WorkflowSettings,
) -> Result<String, String> {
    let project = project_by_id(&state, &project_id).await?;
    let path = std::path::PathBuf::from(&project.workflow_path);
    if !path.is_file() {
        return Err(format!("找不到文件：{}", project.workflow_path));
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("读取 WORKFLOW.md 失败：{e}"))?;
    let updated = crate::workflow_edit::apply_settings(&text, &settings);

    // Validate a sibling temp file first so an invalid edit never replaces the
    // workflow the engine is using.
    let temp = path.with_file_name("WORKFLOW.md.agentdeck.tmp");
    std::fs::write(&temp, updated).map_err(|e| format!("写入临时文件失败：{e}"))?;
    let (valid, validation) = validate_workflow(&state, &temp).await;
    if !valid {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("校验没通过，未保存：\n{validation}"));
    }
    std::fs::rename(&temp, &path).map_err(|e| format!("替换 WORKFLOW.md 失败：{e}"))?;
    Ok(validation)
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

fn expand_home(value: &str) -> std::path::PathBuf {
    if let Some(rest) = value.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    std::path::PathBuf::from(value)
}

/// The per-issue workspace directory, from `workspace.root` in WORKFLOW.md.
fn sanitize_segment(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

/// `owner_repo`, with -2/-3 appended when the directory is taken.
fn readable_workspace_root(home: &std::path::Path, repo: &str) -> std::path::PathBuf {
    let (owner, name) = repo.split_once('/').unwrap_or((repo, ""));
    let base = sanitize_segment(&format!("{owner}_{name}"));
    let base = if base.is_empty() { "project".to_string() } else { base };
    let workspaces = home.join("AgentDeck").join("workspaces");
    let mut candidate = workspaces.join(&base);
    let mut suffix = 2;
    while candidate.exists() {
        candidate = workspaces.join(format!("{base}-{suffix}"));
        suffix += 1;
    }
    candidate
}

pub(crate) fn workspace_dir(project: &Project, identifier: &str) -> std::path::PathBuf {
    let workflow = std::path::Path::new(&project.workflow_path);
    let root = crate::workflow_edit::workspace_root(workflow)
        .map(|root| {
            let expanded = expand_home(root.trim());
            if expanded.is_absolute() {
                expanded
            } else {
                workflow
                    .parent()
                    .unwrap_or_else(|| std::path::Path::new("."))
                    .join(expanded)
            }
        })
        .unwrap_or_else(|| {
            dirs::home_dir()
                .unwrap_or_default()
                .join("AgentDeck")
                .join("workspaces")
                .join(&project.id)
        });
    root.join(identifier)
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn apple_script_quote(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn opencode_desktop_installed() -> bool {
    let mut candidates = vec![std::path::PathBuf::from("/Applications/OpenCode.app")];
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join("Applications").join("OpenCode.app"));
    }
    candidates.iter().any(|path| path.is_dir())
}

#[derive(Serialize)]
pub struct OpenInOpenCodeResult {
    pub target: String,
    pub session_id: Option<String>,
    pub workspace: String,
}

#[tauri::command]
pub async fn open_in_opencode(
    state: State<'_, AppState>,
    project_id: String,
    issue_identifier: String,
    session_id: Option<String>,
    exact: bool,
) -> Result<OpenInOpenCodeResult, String> {
    let project = project_by_id(&state, &project_id).await?;
    let dir = workspace_dir(&project, &issue_identifier);
    if !dir.is_dir() {
        return Err(format!("找不到该 issue 的工作区：{}", dir.display()));
    }
    let workspace = dir.to_string_lossy().to_string();
    let provided = session_id
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty());
    let session = match provided {
        Some(id) => Some(id),
        // `exact` means the caller knows which run it wants: no session for
        // that run opens the workspace, never another attempt's session.
        None if exact => None,
        None => {
            engine_api::latest_session(&state.client, project.port, &issue_identifier).await
        }
    };

    if opencode_desktop_installed() {
        let url = match session.as_deref() {
            Some(id) => format!("opencode://session/{id}"),
            None => format!(
                "opencode://open-project?directory={}",
                urlencoding::encode(&workspace)
            ),
        };
        std::process::Command::new("open")
            .arg(&url)
            .status()
            .map_err(|e| format!("打开 OpenCode 桌面版失败：{e}"))?;
        return Ok(OpenInOpenCodeResult {
            target: "desktop".to_string(),
            session_id: session,
            workspace,
        });
    }

    let binary = supervisor::resolve_binary("opencode").ok_or_else(|| {
        "没有找到 OpenCode：请安装桌面版，或把 opencode 加入 PATH".to_string()
    })?;
    let mut command = format!(
        "cd {} && {}",
        shell_quote(&workspace),
        shell_quote(&binary.to_string_lossy())
    );
    if let Some(id) = session.as_deref() {
        command.push_str(&format!(" --session {id}"));
    }
    let script = format!(
        "tell application \"Terminal\" to do script \"{}\"",
        apple_script_quote(&command)
    );
    std::process::Command::new("osascript")
        .arg("-e")
        .arg(script)
        .status()
        .map_err(|e| format!("打开终端失败：{e}"))?;

    Ok(OpenInOpenCodeResult {
        target: "tui".to_string(),
        session_id: session,
        workspace,
    })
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

#[tauri::command]
pub async fn draft_issue(
    state: State<'_, AppState>,
    project_id: String,
    text: String,
    kind: String,
) -> Result<issues::IssueDraft, String> {
    if text.trim().is_empty() {
        return Err("先写点内容".to_string());
    }
    let project = project_by_id(&state, &project_id).await?;
    Ok(issues::draft(&project, &text, &kind).await)
}

#[tauri::command]
pub async fn create_issue(
    state: State<'_, AppState>,
    project_id: String,
    title: String,
    body: String,
    kind: String,
    image_paths: Vec<String>,
) -> Result<issues::CreatedIssue, String> {
    let project = project_by_id(&state, &project_id).await?;
    let cfg = state.config.read().await.clone();
    let token = issues::token_for(&project, &cfg.github_token)?;
    let repo = issues::repo_for(&project)?;
    let base = issues::base_branch_for(&project);
    let todo = issues::todo_label_for(&project);
    let extra_labels =
        workflow_meta::read(std::path::Path::new(&project.workflow_path)).extra_issue_labels();
    issues::create(
        &token,
        &repo,
        &base,
        &todo,
        &extra_labels,
        issues::NewIssue {
            title: &title,
            body: &body,
            kind: &kind,
            images: &image_paths,
        },
    )
    .await
}

#[derive(Serialize)]
pub struct ProjectStates {
    pub todo: String,
    pub doing: String,
    pub review: String,
    pub done: String,
    pub blocked: String,
}

#[tauri::command]
pub async fn project_states(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<ProjectStates, String> {
    let project = project_by_id(&state, &project_id).await?;
    let meta = workflow_meta::read(std::path::Path::new(&project.workflow_path));
    let todo = meta
        .active_states
        .first()
        .cloned()
        .unwrap_or_else(|| "status:todo".to_string());
    let doing = meta
        .active_states
        .get(1)
        .cloned()
        .unwrap_or_else(|| "status:doing".to_string());
    let review = meta
        .handoff_state
        .clone()
        .unwrap_or_else(|| "status:review".to_string());
    let done = meta
        .terminal_states
        .first()
        .cloned()
        .unwrap_or_else(|| "status:done".to_string());
    Ok(ProjectStates {
        todo,
        doing,
        review,
        done,
        blocked: "status:blocked".to_string(),
    })
}

#[tauri::command]
pub async fn set_issue_state(
    state: State<'_, AppState>,
    project_id: String,
    issue_identifier: String,
    target: String,
) -> Result<(), String> {
    let project = project_by_id(&state, &project_id).await?;
    let cfg = state.config.read().await.clone();
    let token = issues::token_for(&project, &cfg.github_token)?;
    let repo = issues::repo_for(&project)?;
    issues::set_state(&project, &token, &repo, &issue_identifier, &target).await
}

#[tauri::command]
pub async fn issue_states(
    state: State<'_, AppState>,
    project_id: String,
    identifiers: Vec<String>,
) -> Result<std::collections::HashMap<String, String>, String> {
    let project = project_by_id(&state, &project_id).await?;
    let cfg = state.config.read().await.clone();
    let token = issues::token_for(&project, &cfg.github_token)?;
    let repo = issues::repo_for(&project)?;
    issues::issue_states(&project, &token, &repo, &identifiers).await
}

#[tauri::command]
pub async fn workspace_changes(
    state: State<'_, AppState>,
    project_id: String,
    issue_identifier: String,
) -> Result<issues::WorkspaceChanges, String> {
    let project = project_by_id(&state, &project_id).await?;
    issues::workspace_changes(&project, &issue_identifier).await
}

/// Whether the engine currently runs a session for this issue. Editing the
/// workspace under a running session would race the engine's own git work.
async fn issue_is_running(state: &AppState, project: &Project, identifier: &str) -> bool {
    let Ok(value) = engine_api::state(&state.client, project.port).await else {
        return false;
    };
    value
        .get("running")
        .and_then(|rows| rows.as_array())
        .map(|rows| {
            rows.iter().any(|row| {
                row.get("issue_identifier")
                    .and_then(|value| value.as_str())
                    == Some(identifier)
            })
        })
        .unwrap_or(false)
}

#[tauri::command]
pub async fn commit_and_push(
    state: State<'_, AppState>,
    project_id: String,
    issue_identifier: String,
    message: String,
) -> Result<issues::CommitResult, String> {
    let project = project_by_id(&state, &project_id).await?;
    if issue_is_running(&state, &project, &issue_identifier).await {
        return Err("这个 issue 正在运行，先停止项目或等这一轮结束再提交".to_string());
    }
    let cfg = state.config.read().await.clone();
    let token = issues::token_for(&project, &cfg.github_token).ok();
    issues::commit_and_push(&project, &issue_identifier, &message, token.as_deref()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project_with(workflow_path: std::path::PathBuf) -> Project {
        Project {
            id: "p1".to_string(),
            name: "test".to_string(),
            workflow_path: workflow_path.to_string_lossy().to_string(),
            port: 7678,
            env_file: None,
            auto_start: false,
            repo: String::new(),
            base_branch: String::new(),
        }
    }

    #[test]
    fn quotes_shell_values() {
        assert_eq!(shell_quote("plain"), "'plain'");
        assert_eq!(shell_quote("a'b"), "'a'\\''b'");
    }

    #[test]
    fn resolves_the_issue_workspace_from_workspace_root() {
        let dir = std::env::temp_dir().join(format!("agentdeck-ws-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let workflow = dir.join("WORKFLOW.md");
        std::fs::write(
            &workflow,
            format!("---\nworkspace:\n  root: {}\n---\nprompt\n", dir.display()),
        )
        .unwrap();
        let project = project_with(workflow);
        assert_eq!(workspace_dir(&project, "21"), dir.join("21"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
