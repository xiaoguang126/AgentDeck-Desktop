use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

fn default_true() -> bool {
    true
}

fn default_port() -> u16 {
    7678
}

fn default_relay_port() -> u16 {
    7679
}

fn default_events() -> Vec<String> {
    vec![
        "session.completed".to_string(),
        "session.stopped".to_string(),
        "session.failed".to_string(),
    ]
}

fn default_engine_path() -> String {
    String::new()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Project {
    pub id: String,
    pub name: String,
    /// Absolute path to the project's WORKFLOW.md.
    pub workflow_path: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub env_file: Option<String>,
    #[serde(default = "default_true")]
    pub auto_start: bool,
    /// `owner/repo` the workflow polls; filled from WORKFLOW.md on load when
    /// a project predates this field.
    #[serde(default)]
    pub repo: String,
    /// Branch the agent works from and the assets branch is cut from.
    #[serde(default)]
    pub base_branch: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DingTalkConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub webhook_url: String,
    #[serde(default)]
    pub secret: String,
    #[serde(default)]
    pub at_mobiles: Vec<String>,
    #[serde(default = "default_events")]
    pub events: Vec<String>,
}

impl Default for DingTalkConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            webhook_url: String::new(),
            secret: String::new(),
            at_mobiles: Vec::new(),
            events: default_events(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AppConfig {
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub dingtalk: DingTalkConfig,
    #[serde(default = "default_relay_port")]
    pub relay_port: u16,
    #[serde(default = "default_true")]
    pub notify_os: bool,
    #[serde(default = "default_engine_path", alias = "sortie_path")]
    pub engine_path: String,
    #[serde(default)]
    pub autostart: bool,
    /// Last GitHub token entered in the new-project dialog; pre-filled there.
    #[serde(default)]
    pub github_token: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            projects: Vec::new(),
            dingtalk: DingTalkConfig::default(),
            relay_port: default_relay_port(),
            notify_os: true,
            engine_path: default_engine_path(),
            autostart: false,
            github_token: String::new(),
        }
    }
}

const APP_DIR: &str = "agentdeck";
const LEGACY_APP_DIRS: &[&str] = &["agent-console", "sortie-desktop"];

pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(APP_DIR)
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

/// Fill in a sibling .env and the repository coordinates for projects that
/// predate those fields.
fn normalize(cfg: &mut AppConfig) -> bool {
    let mut changed = false;
    for project in &mut cfg.projects {
        if project.repo.trim().is_empty() || project.base_branch.trim().is_empty() {
            let meta = crate::workflow_meta::read(std::path::Path::new(&project.workflow_path));
            if project.repo.trim().is_empty() {
                if let Some(repo) = meta.repo {
                    project.repo = repo;
                    changed = true;
                }
            }
            if project.base_branch.trim().is_empty() {
                if let Some(branch) = meta.base_branch {
                    project.base_branch = branch;
                    changed = true;
                }
            }
        }
        if project.env_file.is_some() {
            continue;
        }
        if let Some(dir) = std::path::Path::new(&project.workflow_path).parent() {
            let env = dir.join(".env");
            if env.is_file() {
                project.env_file = Some(env.to_string_lossy().to_string());
                changed = true;
            }
        }
    }
    changed
}

pub fn load() -> AppConfig {
    let path = config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        let mut cfg = serde_json::from_str(&raw).unwrap_or_else(|e| {
            eprintln!("agentdeck: invalid config at {}: {e}", path.display());
            AppConfig::default()
        });
        if normalize(&mut cfg) {
            let _ = save(&cfg);
        }
        return cfg;
    }

    // First launch after a rename: adopt the previous config if it exists.
    if let Some(dir) = dirs::config_dir() {
        for legacy_dir in LEGACY_APP_DIRS {
            let legacy = dir.join(legacy_dir).join("config.json");
            if let Ok(raw) = fs::read_to_string(&legacy) {
                if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
                    let _ = save(&cfg);
                    return cfg;
                }
            }
        }
    }
    AppConfig::default()
}

pub fn save(cfg: &AppConfig) -> Result<(), String> {
    let dir = config_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建配置目录 {}: {e}", dir.display()))?;
    let raw = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    let path = config_path();
    fs::write(&path, raw).map_err(|e| format!("无法写入配置: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// Directory that holds the workflow file; the engine runs with this as its cwd.
pub fn project_dir(project: &Project) -> PathBuf {
    PathBuf::from(&project.workflow_path)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Read a simple KEY=VALUE .env file. Values may be quoted.
pub fn read_env_file(path: &std::path::Path) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    let Ok(raw) = fs::read_to_string(path) else {
        return entries;
    };
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim();
            if key.is_empty() {
                continue;
            }
            let value = value.trim().trim_matches('"').trim_matches('\'');
            entries.push((key.to_string(), value.to_string()));
        }
    }
    entries
}
