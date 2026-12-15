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

/// Engine binaries shipped inside the app bundle (`bundle.externalBin` in
/// tauri.conf.json). The bundler drops the sidecar next to the main executable,
/// so `AgentDeck.app/Contents/MacOS/agentdeck` sits beside `agentdeck-desktop`.
fn sidecar_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(exe) = std::env::current_exe() else {
        return out;
    };
    let Some(dir) = exe.parent() else {
        return out;
    };
    out.push(dir.join(ENGINE_BINARY));
    out.push(dir.join("..").join("Resources").join(ENGINE_BINARY));
    out.push(
        dir.join("..")
            .join("Resources")
            .join("binaries")
            .join(ENGINE_BINARY),
    );
    // `tauri dev` runs the app from src-tauri/target/debug without bundling, so
    // fall back to the staged sidecar in src-tauri/binaries.
    if cfg!(debug_assertions) {
        let staged = dir.join("..").join("..").join("binaries");
        let prefix = format!("{ENGINE_BINARY}-");
        let mut staged_bins: Vec<PathBuf> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&staged) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file()
                    && path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.starts_with(&prefix))
                {
                    staged_bins.push(path);
                }
            }
        }
        // Several architectures can be staged side by side; prefer this host's.
        let host_prefix = format!("{prefix}{}", std::env::consts::ARCH);
        staged_bins.sort_by_key(|path| {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if name.starts_with(&host_prefix) {
                0
            } else if name.contains("universal") {
                1
            } else {
                2
            }
        });
        out.extend(staged_bins);
    }
    out
}

/// Path of the engine shipped with the app, when one is present.
pub fn bundled_engine() -> Option<PathBuf> {
    sidecar_candidates().into_iter().find(|path| path.is_file())
}

/// Whether this engine binary came from the app bundle rather than a separate
/// install.
pub fn is_bundled(path: &std::path::Path) -> bool {
    bundled_engine().is_some_and(|bundled| bundled == path)
}

/// Resolve the engine binary. A path configured in settings wins so users can
/// point the app at a newer engine; otherwise the bundled sidecar is used, and
/// only then do we look at well-known install locations.
pub fn resolve_engine(configured: &str) -> Result<PathBuf, String> {
    let configured = configured.trim();
    if !configured.is_empty() {
        if let Some(path) = binary_candidates(configured)
            .into_iter()
            .find(|path| path.is_file())
        {
            return Ok(path);
        }
        return Err(format!(
            "设置里指定的引擎不存在：{configured}。请修正路径，或留空使用内置引擎。"
        ));
    }
    if let Some(path) = bundled_engine() {
        return Ok(path);
    }
    if let Some(path) = binary_candidates(ENGINE_BINARY)
        .into_iter()
        .find(|path| path.is_file())
    {
        return Ok(path);
    }
    Err(format!(
        "找不到引擎可执行文件（内置引擎缺失，也没有在 {ENGINE_BINARY} 的常见安装路径里找到）。请在设置里填写完整路径。"
    ))
}

/// GUI-launched apps get a minimal PATH; make sure agent CLIs are reachable.
pub(crate) fn child_path() -> String {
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
