use crate::config::{self, Project};
use crate::state::AppState;
use serde::Serialize;
use std::path::PathBuf;
use std::process::Stdio;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Child;

#[derive(Serialize, Clone, Debug)]
pub struct LogLine {
    pub at: String,
    pub stream: String,
    pub line: String,
}

/// Name of the orchestrator binary the app drives.
const ENGINE_BINARY: &str = "agentdeck";

pub struct ProcEntry {
    pub child: Child,
    pub pid: u32,
    pub started_at: i64,
}

#[derive(Serialize, Clone, Debug)]
pub struct ProjectStatus {
    pub running: bool,
    pub attached: bool,
    pub pid: Option<u32>,
    pub port: u16,
    pub started_at: Option<i64>,
    pub workflow_path: String,
    pub workflow_dir: String,
    pub workflow_exists: bool,
}

fn binary_candidates(configured: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let p = PathBuf::from(configured);
    if p.is_absolute() || configured.contains('/') {
        out.push(p);
        return out;
    }
    let name = configured.to_string();
    if let Some(home) = dirs::home_dir() {
        out.push(home.join(".local/bin").join(&name));
        out.push(home.join("bin").join(&name));
        out.push(home.join(".cargo/bin").join(&name));
        out.push(home.join(".opencode/bin").join(&name));
        out.push(home.join(".bun/bin").join(&name));
    }
    out.push(PathBuf::from("/opt/homebrew/bin").join(&name));
    out.push(PathBuf::from("/usr/local/bin").join(&name));
    out.push(PathBuf::from("/usr/bin").join(&name));
    out
}

/// Resolve the engine binary. GUI apps do not inherit the login shell PATH, so
/// well-known install locations are checked explicitly.
pub fn resolve_binary(name: &str) -> Option<PathBuf> {
    binary_candidates(name).into_iter().find(|path| path.is_file())
}

pub fn resolve_engine(configured: &str) -> Result<PathBuf, String> {
    let name = if configured.trim().is_empty() {
        ENGINE_BINARY
    } else {
        configured.trim()
    };
    for candidate in binary_candidates(name) {
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(format!(
        "找不到引擎可执行文件（尝试过 {name} 及常见安装路径）。请先安装引擎，或在设置里填写完整路径。"
    ))
}

/// GUI-launched apps get a minimal PATH; make sure agent CLIs are reachable.
fn child_path() -> String {
    let mut parts: Vec<String> = Vec::new();
    for extra in [
        "/opt/homebrew/bin",
        "/opt/homebrew/sbin",
        "/usr/local/bin",
        "/usr/bin",
        "/bin",
        "/usr/sbin",
        "/sbin",
    ] {
        parts.push(extra.to_string());
    }
    if let Some(home) = dirs::home_dir() {
        for extra in [".local/bin", ".cargo/bin", ".opencode/bin", ".bun/bin", "bin"] {
            parts.push(home.join(extra).to_string_lossy().to_string());
        }
    }
    if let Ok(current) = std::env::var("PATH") {
        for part in current.split(':') {
            if !part.is_empty() && !parts.iter().any(|p| p == part) {
                parts.push(part.to_string());
            }
        }
    }
    parts.join(":")
}

pub async fn start(
    app: AppHandle,
    state: &AppState,
    project: &Project,
) -> Result<u32, String> {
    if state.is_running(&project.id) {
        return Err(format!("{} 已在运行", project.name));
    }
    if !std::path::Path::new(&project.workflow_path).is_file() {
        return Err(format!("找不到 workflow 文件：{}", project.workflow_path));
    }
    // A stale engine on the same port would make this one start without its
    // HTTP server, so refuse early with a clear message.
    if std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], project.port)),
        std::time::Duration::from_millis(300),
    )
    .is_ok()
    {
        return Err(format!(
            "端口 {} 已被占用，可能已经有一个引擎实例在运行。请先停掉它，或在设置里换一个端口。",
            project.port
        ));
    }
    let cfg = state.config.read().await.clone();
    let binary = resolve_engine(&cfg.engine_path)?;

    let mut cmd = tokio::process::Command::new(&binary);
    cmd.arg("--port").arg(project.port.to_string());
    let env_file = project
        .env_file
        .as_ref()
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_file())
        .or_else(|| {
            let sibling = config::project_dir(project).join(".env");
            sibling.is_file().then_some(sibling)
        });
    if let Some(path) = env_file.as_ref() {
        // --env-file only feeds the config-override table; $VAR expansion in
        // WORKFLOW.md and the agent/hook processes read the real environment.
        cmd.arg("--env-file").arg(path);
        for (key, value) in config::read_env_file(path) {
            cmd.env(key, value);
        }
    }
    cmd.arg(&project.workflow_path)
        .current_dir(config::project_dir(project))
        .env("PATH", child_path())
        .env("AGENTDECK_DESKTOP", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(false);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动引擎失败（{}）：{e}", binary.display()))?;
    let pid = child.id().unwrap_or(0);

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    state.push_log(
        &project.id,
        "system",
        format!(
            "$ {} --port {} {}",
            binary.display(),
            project.port,
            project.workflow_path
        ),
    );

    {
        let mut procs = state.procs.lock().map_err(|_| "进程表被占用".to_string())?;
        procs.insert(
            project.id.clone(),
            ProcEntry {
                child,
                pid,
                started_at: chrono::Utc::now().timestamp(),
            },
        );
    }

    if let Some(out) = stdout {
        spawn_reader(app.clone(), state.clone(), project.id.clone(), "stdout", out);
    }
    if let Some(err) = stderr {
        spawn_reader(app.clone(), state.clone(), project.id.clone(), "stderr", err);
    }
    spawn_monitor(app, state.clone(), project.id.clone());

    Ok(pid)
}

fn spawn_reader<R>(
    app: AppHandle,
    state: AppState,
    project_id: String,
    stream: &'static str,
    reader: R,
) where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    tauri::async_runtime::spawn(async move {
        let mut lines = BufReader::new(reader).lines();
        loop {
            match lines.next_line().await {
                Ok(Some(line)) => {
                    state.push_log(&project_id, stream, line.clone());
                    let _ = app.emit(
                        "engine-log",
                        serde_json::json!({
                            "project_id": project_id,
                            "stream": stream,
                            "line": line,
                        }),
                    );
                }
                Ok(None) => break,
                Err(_) => break,
            }
        }
    });
}

fn spawn_monitor(app: AppHandle, state: AppState, project_id: String) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            let mut exited: Option<Option<i32>> = None;
            {
                let Ok(mut procs) = state.procs.lock() else {
                    break;
                };
                match procs.get_mut(&project_id) {
                    None => break,
                    Some(entry) => match entry.child.try_wait() {
                        Ok(Some(status)) => {
                            exited = Some(status.code());
                        }
                        Ok(None) => {}
                        Err(_) => {
                            exited = Some(None);
                        }
                    },
                }
                if exited.is_some() {
                    procs.remove(&project_id);
                }
            }
            if let Some(code) = exited {
                state.push_log(
                    &project_id,
                    "system",
                    match code {
                        Some(c) => format!("引擎已退出（退出码 {c}）"),
                        None => "引擎已退出".to_string(),
                    },
                );
                let _ = app.emit(
                    "engine-exit",
                    serde_json::json!({ "project_id": project_id, "code": code }),
                );
                break;
            }
        }
    });
}

pub fn stop(state: &AppState, project_id: &str) -> Result<(), String> {
    let pid = {
        let procs = state.procs.lock().map_err(|_| "进程表被占用".to_string())?;
        match procs.get(project_id) {
            Some(entry) => entry.pid,
            None => return Ok(()),
        }
    };
    // SIGTERM lets the engine finish in-flight bookkeeping and close SQLite cleanly.
    let status = std::process::Command::new("kill")
        .arg("-TERM")
        .arg(pid.to_string())
        .status()
        .map_err(|e| format!("发送停止信号失败：{e}"))?;
    if !status.success() {
        return Err(format!("停止进程 {pid} 失败"));
    }
    state.push_log(project_id, "system", "已发送停止信号（SIGTERM）".to_string());
    Ok(())
}

pub fn status(state: &AppState, project: &Project) -> ProjectStatus {
    let (running, pid, started_at) = match state.procs.lock() {
        Ok(procs) => match procs.get(&project.id) {
            Some(entry) => (true, Some(entry.pid), Some(entry.started_at)),
            None => (false, None, None),
        },
        Err(_) => (false, None, None),
    };
    ProjectStatus {
        running,
        attached: false,
        pid,
        port: project.port,
        started_at,
        workflow_path: project.workflow_path.clone(),
        workflow_dir: config::project_dir(project).to_string_lossy().to_string(),
        workflow_exists: std::path::Path::new(&project.workflow_path).is_file(),
    }
}
