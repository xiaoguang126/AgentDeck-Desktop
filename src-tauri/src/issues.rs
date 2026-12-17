use crate::config::{self, Project};
use crate::supervisor;
use crate::workflow_meta;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Branch that holds issue attachments. Kept off the base branch so a
/// screenshot never lands in the code history.
pub const ASSET_BRANCH: &str = "agentdeck-assets";
const API: &str = "https://api.github.com";
const DRAFT_TIMEOUT_SECS: u64 = 120;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct IssueDraft {
    /// `bug`, `requirement` or `idea`.
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
    /// Information the model could not infer and a person should add.
    #[serde(default)]
    pub questions: Vec<String>,
    /// `agent` when a CLI wrote it, `fallback` when it is the raw text.
    #[serde(default)]
    pub source: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct CreatedIssue {
    pub number: u64,
    pub url: String,
    /// Non-fatal problems, e.g. an image that could not be uploaded.
    pub warnings: Vec<String>,
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .expect("failed to build HTTP client")
}

fn request(
    client: &reqwest::Client,
    token: &str,
    method: reqwest::Method,
    url: &str,
) -> reqwest::RequestBuilder {
    client
        .request(method, url)
        .header("Accept", "application/vnd.github+json")
        .header("Authorization", format!("Bearer {token}"))
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", "AgentDeck")
}

/// GitHub token for a project: its `.env` first, then the last token entered
/// in the new-project dialog.
pub fn token_for(project: &Project, fallback: &str) -> Result<String, String> {
    let env_path = project
        .env_file
        .clone()
        .map(PathBuf::from)
        .unwrap_or_else(|| config::project_dir(project).join(".env"));
    for (key, value) in config::read_env_file(&env_path) {
        if matches!(key.as_str(), "AGENTDECK_GITHUB_TOKEN" | "GH_TOKEN") && !value.trim().is_empty()
        {
            return Ok(value.trim().to_string());
        }
    }
    let fallback = fallback.trim();
    if fallback.is_empty() {
        Err(
            "没有 GitHub Token：请在项目 .env 里设置 AGENTDECK_GITHUB_TOKEN，或在新建项目时填写"
                .to_string(),
        )
    } else {
        Ok(fallback.to_string())
    }
}

pub fn repo_for(project: &Project) -> Result<String, String> {
    let configured = project.repo.trim();
    if !configured.is_empty() {
        return Ok(configured.to_string());
    }
    workflow_meta::read(Path::new(&project.workflow_path))
        .repo
        .ok_or_else(|| "找不到仓库：请在项目设置里填写 owner/repo".to_string())
}

pub fn base_branch_for(project: &Project) -> String {
    let configured = project.base_branch.trim();
    if !configured.is_empty() {
        return configured.to_string();
    }
    workflow_meta::read(Path::new(&project.workflow_path))
        .base_branch
        .unwrap_or_else(|| "main".to_string())
}

pub fn todo_label_for(project: &Project) -> String {
    workflow_meta::read(Path::new(&project.workflow_path))
        .todo_label
        .unwrap_or_else(|| "status:todo".to_string())
}

/// Labels an issue gets from its kind. A bug and a requirement are ready to be
/// dispatched, so they carry the todo label; an idea waits for a person.
pub fn labels_for(kind: &str, todo: &str) -> Vec<String> {
    match kind {
        "bug" => vec!["bug".to_string(), todo.to_string()],
        "requirement" => vec![todo.to_string()],
        _ => vec!["idea".to_string()],
    }
}

/// Current workflow state label of each requested issue, read from GitHub.
/// Issues the read does not cover are simply absent from the result.
pub async fn issue_states(
    project: &Project,
    token: &str,
    repo: &str,
    identifiers: &[String],
) -> Result<std::collections::HashMap<String, String>, String> {
    let mut out = std::collections::HashMap::new();
    if identifiers.is_empty() {
        return Ok(out);
    }
    let known = workflow_meta::read(Path::new(&project.workflow_path)).state_labels();
    let client = client();
    // One request covers the recent issues; older ones outside this page keep
    // no state rather than costing a request each.
    let url = format!("{API}/repos/{repo}/issues?state=all&per_page=100&sort=updated&direction=desc");
    let resp = request(&client, token, reqwest::Method::GET, &url)
        .send()
        .await
        .map_err(|e| format!("读取 issue 状态失败：{e}"))?;
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!(
            "读取 issue 状态失败（HTTP {status}）：{}",
            text.chars().take(200).collect::<String>()
        ));
    }
    let rows: Value = resp.json().await.map_err(|e| e.to_string())?;
    let mut labels_by_number: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    if let Some(rows) = rows.as_array() {
        for row in rows {
            let Some(number) = row["number"].as_u64() else {
                continue;
            };
            let labels: Vec<String> = row["labels"]
                .as_array()
                .map(|labels| {
                    labels
                        .iter()
                        .filter_map(|label| label["name"].as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            labels_by_number.insert(number.to_string(), labels);
        }
    }
    for identifier in identifiers {
        let key = identifier.trim();
        let Some(labels) = labels_by_number.get(key) else {
            continue;
        };
        if let Some(label) = known.iter().find(|known| {
            labels
                .iter()
                .any(|label| label.eq_ignore_ascii_case(known))
        }) {
            out.insert(key.to_string(), label.clone());
        }
    }
    Ok(out)
}

fn label_style(label: &str) -> (&'static str, &'static str) {
    match label {
        "bug" => ("d73a4a", "现有功能出错或表现不符合预期"),
        "idea" => ("fbca04", "还没想清楚方案，等待讨论"),
        "agentdeck:fix" => ("1a7f37", "触发修复"),
        "agentdeck:review" => ("8250df", "触发评审"),
        _ => ("6e7781", "AgentDeck 状态"),
    }
}

async fn ensure_label(
    client: &reqwest::Client,
    token: &str,
    repo: &str,
    label: &str,
) -> Result<(), String> {
    let (color, description) = label_style(label);
    let url = format!("{API}/repos/{repo}/labels");
    let resp = request(client, token, reqwest::Method::POST, &url)
        .json(&json!({ "name": label, "color": color, "description": description }))
        .send()
        .await
        .map_err(|e| format!("创建标签 {label} 失败：{e}"))?;
    let status = resp.status().as_u16();
    // 422 means the label already exists, which is what we want.
    if status == 422 || resp.status().is_success() {
        return Ok(());
    }
    let text = resp.text().await.unwrap_or_default();
    // The token may be allowed to use a label without being allowed to create
    // it; a read tells us whether the issue call will accept the name.
    let check = format!("{API}/repos/{repo}/labels/{}", urlencoding::encode(label));
    if let Ok(resp) = request(client, token, reqwest::Method::GET, &check)
        .send()
        .await
    {
        if resp.status().is_success() {
            return Ok(());
        }
    }
    Err(format!(
        "创建标签 {label} 失败（HTTP {status}）：{}",
        text.chars().take(200).collect::<String>()
    ))
}

async fn branch_head(
    client: &reqwest::Client,
    token: &str,
    repo: &str,
    branch: &str,
) -> Option<String> {
    let url = format!("{API}/repos/{repo}/git/ref/heads/{branch}");
    let resp = request(client, token, reqwest::Method::GET, &url)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let value: Value = resp.json().await.ok()?;
    value["object"]["sha"].as_str().map(str::to_string)
}

async fn ensure_asset_branch(
    client: &reqwest::Client,
    token: &str,
    repo: &str,
    base: &str,
) -> Result<(), String> {
    if branch_head(client, token, repo, ASSET_BRANCH).await.is_some() {
        return Ok(());
    }
    let Some(sha) = branch_head(client, token, repo, base).await else {
        return Err(format!("找不到基础分支 {base}，无法创建 {ASSET_BRANCH} 分支"));
    };
    let url = format!("{API}/repos/{repo}/git/refs");
    let resp = request(client, token, reqwest::Method::POST, &url)
        .json(&json!({ "ref": format!("refs/heads/{ASSET_BRANCH}"), "sha": sha }))
        .send()
        .await
        .map_err(|e| format!("创建 {ASSET_BRANCH} 分支失败：{e}"))?;
    let status = resp.status().as_u16();
    // 422 means it appeared meanwhile, which is fine.
    if status == 422 || resp.status().is_success() {
        return Ok(());
    }
    let text = resp.text().await.unwrap_or_default();
    Err(format!(
        "创建 {ASSET_BRANCH} 分支失败（HTTP {status}）：{}",
        text.chars().take(200).collect::<String>()
    ))
}

/// Keep the readable part of a file name and its extension. Characters that
/// are not URL- or path-safe (CJK included) collapse into a single dash, and an
/// empty stem becomes `image`.
fn split_name(name: &str) -> (String, String) {
    let path = Path::new(name);
    let ext: String = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            ext.chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .take(8)
                .collect::<String>()
                .to_ascii_lowercase()
        })
        .filter(|ext| !ext.is_empty())
        .unwrap_or_else(|| "png".to_string());
    let raw_stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("image");
    let mut stem = String::new();
    for c in raw_stem.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
            stem.push(c);
        } else if !stem.ends_with('-') {
            stem.push('-');
        }
    }
    let stem: String = stem
        .trim_matches(|c| c == '-' || c == '_')
        .chars()
        .take(40)
        .collect();
    let stem = if stem.is_empty() {
        "image".to_string()
    } else {
        stem
    };
    (stem, ext)
}

/// Short suffix that keeps two files with the same name apart, both within one
/// batch and across batches.
fn unique_suffix() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{:x}{:x}", nanos % 0x1_0000_0000, seq)
}

fn asset_path(name: &str) -> String {
    let (stem, ext) = split_name(name);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!(".agentdeck/inbox/{stamp}/{stem}-{}.{ext}", unique_suffix())
}

/// Blob URLs render for anyone who can read the repository, public or private,
/// so the issue never needs a raw link that a token would have to protect.
fn asset_url(repo: &str, path: &str) -> String {
    format!("https://github.com/{repo}/blob/{ASSET_BRANCH}/{path}?raw=true")
}

async fn put_file(
    client: &reqwest::Client,
    token: &str,
    repo: &str,
    path: &str,
    bytes: &[u8],
    message: &str,
) -> Result<(), String> {
    let encoded_path = path
        .split('/')
        .map(urlencoding::encode)
        .collect::<Vec<_>>()
        .join("/");
    let url = format!("{API}/repos/{repo}/contents/{encoded_path}");
    let content = base64::engine::general_purpose::STANDARD.encode(bytes);
    let resp = request(client, token, reqwest::Method::PUT, &url)
        .json(&json!({ "message": message, "content": content, "branch": ASSET_BRANCH }))
        .send()
        .await
        .map_err(|e| format!("上传图片失败：{e}"))?;
    if resp.status().is_success() {
        return Ok(());
    }
    let status = resp.status().as_u16();
    let text = resp.text().await.unwrap_or_default();
    Err(format!(
        "上传图片失败（HTTP {status}）：{}",
        text.chars().take(200).collect::<String>()
    ))
}

/// GitHub reports a GitHub issue's identifier as its number.
fn issue_number(identifier: &str) -> Result<u64, String> {
    identifier
        .trim()
        .trim_start_matches('#')
        .parse::<u64>()
        .map_err(|_| format!("issue 编号无效：{identifier}"))
}

/// Move an issue between the workflow's state labels: remove every known state
/// label and add the target one.
pub async fn set_state(
    project: &Project,
    token: &str,
    repo: &str,
    identifier: &str,
    target: &str,
) -> Result<(), String> {
    let target = target.trim();
    if target.is_empty() {
        return Err("状态标签不能为空".to_string());
    }
    let number = issue_number(identifier)?;
    let known = workflow_meta::read(Path::new(&project.workflow_path)).state_labels();
    let client = client();
    ensure_label(&client, token, repo, target).await?;

    let url = format!("{API}/repos/{repo}/issues/{number}/labels");
    let resp = request(&client, token, reqwest::Method::GET, &url)
        .send()
        .await
        .map_err(|e| format!("读取 issue 标签失败：{e}"))?;
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!(
            "读取 issue 标签失败（HTTP {status}）：{}",
            text.chars().take(200).collect::<String>()
        ));
    }
    let current: Value = resp.json().await.map_err(|e| e.to_string())?;
    let mut labels: Vec<String> = current
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| row["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    labels.retain(|label| !known.iter().any(|known| known == label));
    if !labels.iter().any(|label| label == target) {
        labels.push(target.to_string());
    }

    let resp = request(&client, token, reqwest::Method::PUT, &url)
        .json(&json!({ "labels": labels }))
        .send()
        .await
        .map_err(|e| format!("更新 issue 标签失败：{e}"))?;
    if resp.status().is_success() {
        return Ok(());
    }
    let status = resp.status().as_u16();
    let text = resp.text().await.unwrap_or_default();
    Err(format!(
        "更新 issue 标签失败（HTTP {status}）：{}",
        text.chars().take(200).collect::<String>()
    ))
}

#[derive(Serialize, Clone, Debug)]
pub struct WorkspaceChanges {
    pub branch: String,
    pub files: Vec<String>,
    pub has_pr: bool,
}

async fn git(dir: &Path, args: &[&str], token: Option<&str>) -> Result<String, String> {
    let mut cmd = tokio::process::Command::new("git");
    cmd.args(args)
        .current_dir(dir)
        .env("PATH", supervisor::child_path());
    if let Some(token) = token {
        cmd.env("AGENTDECK_GITHUB_TOKEN", token);
    }
    let output = cmd
        .output()
        .await
        .map_err(|e| format!("无法运行 git：{e}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {} 失败：{}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

pub async fn workspace_changes(
    project: &Project,
    identifier: &str,
) -> Result<WorkspaceChanges, String> {
    let dir = crate::commands::workspace_dir(project, identifier);
    if !dir.is_dir() {
        return Err(format!("找不到该 issue 的工作区：{}", dir.display()));
    }
    let branch = git(&dir, &["rev-parse", "--abbrev-ref", "HEAD"], None)
        .await?
        .trim()
        .to_string();
    let status = git(&dir, &["status", "--porcelain"], None).await?;
    let files: Vec<String> = status
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();
    Ok(WorkspaceChanges {
        branch,
        files,
        has_pr: dir.join(".agentdeck").join("scm.json").is_file(),
    })
}

#[derive(Serialize, Clone, Debug)]
pub struct CommitResult {
    pub branch: String,
    pub commit: String,
    pub pr: Option<String>,
    pub warnings: Vec<String>,
}

/// Commit every change in the issue's workspace, push the branch, and open a
/// pull request when the workspace has none yet.
pub async fn commit_and_push(
    project: &Project,
    identifier: &str,
    message: &str,
    token: Option<&str>,
) -> Result<CommitResult, String> {
    let dir = crate::commands::workspace_dir(project, identifier);
    if !dir.is_dir() {
        return Err(format!("找不到该 issue 的工作区：{}", dir.display()));
    }
    let status = git(&dir, &["status", "--porcelain"], token).await?;
    if status.trim().is_empty() {
        return Err("工作区没有改动，不需要提交".to_string());
    }
    let branch = git(&dir, &["rev-parse", "--abbrev-ref", "HEAD"], token)
        .await?
        .trim()
        .to_string();
    if branch.is_empty() || branch == "HEAD" {
        return Err("工作区不在任何分支上，无法推送".to_string());
    }

    git(&dir, &["add", "-A"], token).await?;
    let message = message.trim();
    let message = if message.is_empty() {
        format!("agentdeck(#{identifier}): 手动修改")
    } else {
        message.to_string()
    };
    git(&dir, &["commit", "-m", &message], token).await?;
    git(&dir, &["push", "-u", "origin", "HEAD"], token).await?;
    let commit = git(&dir, &["rev-parse", "--short", "HEAD"], token)
        .await?
        .trim()
        .to_string();

    let mut warnings = Vec::new();
    let mut pr = None;
    let script = dir.join(".agentdeck").join("create-pr.sh");
    let has_pr = dir.join(".agentdeck").join("scm.json").is_file();
    if !has_pr && script.is_file() {
        let mut cmd = tokio::process::Command::new("sh");
        cmd.arg(&script)
            .current_dir(&dir)
            .env("PATH", supervisor::child_path())
            .env("AGENTDECK_ISSUE_IDENTIFIER", identifier);
        if let Some(token) = token {
            // The generated create-pr.sh calls the GitHub API with this token.
            cmd.env("AGENTDECK_GITHUB_TOKEN", token);
        }
        let output = cmd.output().await;
        match output {
            Ok(out) if out.status.success() => {
                let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !text.is_empty() {
                    pr = Some(text);
                }
            }
            Ok(out) => warnings.push(format!(
                "推送成功，但创建 PR 失败：{}",
                String::from_utf8_lossy(&out.stderr).trim()
            )),
            Err(e) => warnings.push(format!("推送成功，但无法运行创建 PR 脚本：{e}")),
        }
    }

    Ok(CommitResult {
        branch,
        commit,
        pr,
        warnings,
    })
}

/// Upload screenshots to the assets branch and return Markdown image lines.
/// A file that fails is reported as a warning instead of failing the issue.
async fn upload_images(
    token: &str,
    repo: &str,
    base: &str,
    paths: &[String],
) -> (Vec<String>, Vec<String>) {
    let mut markdown = Vec::new();
    let mut warnings = Vec::new();
    if paths.is_empty() {
        return (markdown, warnings);
    }
    let client = client();
    if let Err(e) = ensure_asset_branch(&client, token, repo, base).await {
        warnings.push(e);
        return (markdown, warnings);
    }
    for raw in paths {
        let path = PathBuf::from(raw);
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("image.png");
        let Ok(bytes) = std::fs::read(&path) else {
            warnings.push(format!("读不到图片 {raw}"));
            continue;
        };
        let target = asset_path(name);
        let message = format!("chore(agentdeck): attach {name}");
        match put_file(&client, token, repo, &target, &bytes, &message).await {
            Ok(()) => {
                let url = asset_url(repo, &target);
                markdown.push(format!("![{name}]({url})"));
            }
            Err(e) => warnings.push(format!("{name}：{e}")),
        }
    }
    (markdown, warnings)
}

pub struct NewIssue<'a> {
    pub title: &'a str,
    pub body: &'a str,
    pub kind: &'a str,
    pub images: &'a [String],
}

pub async fn create(
    token: &str,
    repo: &str,
    base: &str,
    todo: &str,
    extra_labels: &[String],
    issue: NewIssue<'_>,
) -> Result<CreatedIssue, String> {
    if issue.title.trim().is_empty() {
        return Err("标题不能为空".to_string());
    }
    let mut labels = labels_for(issue.kind, todo);
    for extra in extra_labels {
        let extra = extra.trim();
        if !extra.is_empty() && !labels.iter().any(|label| label == extra) {
            labels.push(extra.to_string());
        }
    }
    let client = client();
    for label in &labels {
        ensure_label(&client, token, repo, label).await?;
    }

    let (images, warnings) = upload_images(token, repo, base, issue.images).await;
    let mut body = issue.body.trim_end().to_string();
    if !images.is_empty() {
        body.push_str("\n\n## 附件\n\n");
        for line in &images {
            body.push_str(line);
            body.push('\n');
        }
    }

    let url = format!("{API}/repos/{repo}/issues");
    let resp = request(&client, token, reqwest::Method::POST, &url)
        .json(&json!({ "title": issue.title.trim(), "body": body, "labels": labels }))
        .send()
        .await
        .map_err(|e| format!("创建 issue 失败：{e}"))?;
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!(
            "创建 issue 失败（HTTP {status}）：{}",
            text.chars().take(300).collect::<String>()
        ));
    }
    let value: Value = resp.json().await.map_err(|e| format!("解析响应失败：{e}"))?;
    Ok(CreatedIssue {
        number: value["number"].as_u64().unwrap_or(0),
        url: value["html_url"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        warnings,
    })
}

fn normalize_kind(kind: &str) -> String {
    match kind.trim().to_lowercase().as_str() {
        "bug" => "bug".to_string(),
        "requirement" | "feature" | "task" | "需求" => "requirement".to_string(),
        _ => "idea".to_string(),
    }
}

fn draft_prompt(text: &str, kind: &str) -> String {
    let (label, rules) = match kind {
        "bug" => (
            "Bug",
            "- 现象：看到的具体问题\n- 复现步骤：编号列表\n- 期望结果\n- 如果用户提到设计稿或截图，写进正文并说明和设计稿哪里不一致",
        ),
        "requirement" => (
            "需求",
            "- 背景：为什么要做\n- 要做的事：分条列出\n- 验收标准：用 checklist；用户提到设计稿或 Figma 链接时，把链接写进正文，并写一条“按设计稿实现，关键状态附截图”",
        ),
        _ => (
            "想法",
            "- 想解决什么问题\n- 初步想法\n- 待确认的点：写进正文和 questions",
        ),
    };
    format!(
        r#"你在帮人把一个粗略的想法整理成 GitHub issue。只输出 JSON，不要解释，不要代码块。

issue 类型已经由人指定为「{label}」，不要改变类型，也不要判断类型。

JSON 结构：
{{"title":"不超过 60 字","body":"Markdown 正文","questions":["需要补充的信息"]}}

body 要求（{label}）：
{rules}

通用要求：
- 用中文；保留用户提到的链接和数字；不要编造没提到的信息
- 信息不足时写进 questions，不要瞎补
- 不要输出类型字段

用户输入：
{}"#,
        text.trim()
    )
}

fn parse_draft(raw: &str) -> Option<IssueDraft> {
    let start = raw.find('{')?;
    let end = raw.rfind('}')?;
    let mut draft: IssueDraft = serde_json::from_str(&raw[start..=end]).ok()?;
    if draft.title.trim().is_empty() || draft.body.trim().is_empty() {
        return None;
    }
    draft.title = draft.title.trim().to_string();
    draft.body = draft.body.trim().to_string();
    Some(draft)
}

fn fallback_draft(text: &str, kind: &str) -> IssueDraft {
    let text = text.trim();
    let first = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("新的 issue");
    let title: String = first.chars().take(60).collect();
    IssueDraft {
        kind: kind.to_string(),
        title,
        body: text.to_string(),
        questions: Vec::new(),
        source: "fallback".to_string(),
    }
}

fn agent_command(kind: &str) -> (&'static str, Vec<&'static str>) {
    match kind {
        "claude-code" => ("claude", vec!["-p"]),
        "codex" => ("codex", vec!["exec"]),
        _ => ("opencode", vec!["run"]),
    }
}

async fn run_agent(kind: &str, prompt: &str) -> Option<String> {
    let (binary_name, args) = agent_command(kind);
    let binary = supervisor::resolve_binary(binary_name)?;
    let mut cmd = tokio::process::Command::new(binary);
    cmd.args(args)
        .arg(prompt)
        // A scratch directory keeps the CLI from exploring the project.
        .current_dir(std::env::temp_dir())
        .env("PATH", supervisor::child_path())
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(DRAFT_TIMEOUT_SECS),
        cmd.output(),
    )
    .await
    .ok()?
    .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    if stdout.trim().is_empty() {
        None
    } else {
        Some(stdout)
    }
}

/// Turn plain language into a structured issue of the kind the person picked.
/// Falls back to the raw text when no agent CLI is available or it does not
/// return usable JSON.
pub async fn draft(project: &Project, text: &str, kind: &str) -> IssueDraft {
    let kind = normalize_kind(kind);
    let agent_kind = workflow_meta::read(Path::new(&project.workflow_path))
        .agent_kind
        .unwrap_or_else(|| "agent-client-protocol".to_string());
    let prompt = draft_prompt(text, &kind);
    if let Some(raw) = run_agent(&agent_kind, &prompt).await {
        if let Some(mut draft) = parse_draft(&raw) {
            // The person chose the kind; the model only writes the body.
            draft.kind = kind.clone();
            draft.source = "agent".to_string();
            return draft;
        }
    }
    fallback_draft(text, &kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_json_even_with_prose_around_it() {
        let raw = "好的，整理如下：\n{\"title\":\"登录按钮没反应\",\"body\":\"## 现象\\n点不动\",\"questions\":[\"哪个浏览器\"]}\n希望有帮助";
        let draft = parse_draft(raw).expect("draft");
        assert_eq!(draft.title, "登录按钮没反应");
        assert_eq!(draft.questions.len(), 1);
    }

    #[test]
    fn unknown_kind_falls_back_to_idea() {
        assert_eq!(normalize_kind("discussion"), "idea");
        assert_eq!(normalize_kind("需求"), "requirement");
        assert_eq!(normalize_kind("feature"), "requirement");
    }

    #[test]
    fn labels_follow_the_kind() {
        assert_eq!(labels_for("bug", "status:todo"), vec!["bug", "status:todo"]);
        assert_eq!(labels_for("requirement", "status:todo"), vec!["status:todo"]);
        assert_eq!(labels_for("idea", "status:todo"), vec!["idea"]);
    }

    #[test]
    fn fallback_uses_the_chosen_kind() {
        let draft = fallback_draft("登录页点提交报错，控制台 500", "requirement");
        assert_eq!(draft.kind, "requirement");
        assert_eq!(draft.source, "fallback");
        let idea = fallback_draft("随便聊聊", "idea");
        assert_eq!(idea.kind, "idea");
    }

    #[test]
    fn prompt_locks_the_kind_and_its_sections() {
        let prompt = draft_prompt("按 Figma 实现登录页", "requirement");
        assert!(prompt.contains("「需求」"));
        assert!(prompt.contains("不要改变类型"));
        assert!(prompt.contains("验收标准"));
        assert!(!prompt.contains("判断 kind"));
        let bug = draft_prompt("点不动", "bug");
        assert!(bug.contains("复现步骤"));
    }

    #[test]
    fn file_names_keep_their_extension_and_stay_readable() {
        assert_eq!(split_name("截图 1.png"), ("1".to_string(), "png".to_string()));
        assert_eq!(split_name("截图.png"), ("image".to_string(), "png".to_string()));
        assert_eq!(
            split_name("Shot Final.JPG"),
            ("Shot-Final".to_string(), "jpg".to_string())
        );
        assert_eq!(split_name("noext"), ("noext".to_string(), "png".to_string()));
    }

    #[test]
    fn same_named_files_get_distinct_paths() {
        let first = asset_path("shot.png");
        let second = asset_path("shot.png");
        assert_ne!(first, second);
        assert!(first.starts_with(".agentdeck/inbox/"));
        assert!(first.ends_with(".png"));
    }
}
