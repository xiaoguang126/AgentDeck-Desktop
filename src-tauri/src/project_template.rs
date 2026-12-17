use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize, Clone)]
pub struct NewProjectInput {
    pub name: String,
    pub repo: String,
    pub directory: String,
    pub base_branch: String,
    pub agent_kind: String,
    #[serde(default)]
    pub model: String,
    pub max_concurrent: u32,
    pub port: u16,
    pub status_todo: String,
    pub status_doing: String,
    pub status_review: String,
    pub status_done: String,
    pub token: Option<String>,
    pub create_labels: bool,
}

#[allow(dead_code)]
pub const DEFAULT_TODO: &str = "status:todo";
#[allow(dead_code)]
pub const DEFAULT_DOING: &str = "status:doing";
#[allow(dead_code)]
pub const DEFAULT_REVIEW: &str = "status:review";
#[allow(dead_code)]
pub const DEFAULT_DONE: &str = "status:done";

const TEMPLATE: &str = r#"---
tracker:
  kind: github
  api_key: $AGENTDECK_GITHUB_TOKEN
  project: __REPO__
  query_filter: 'is:open label:"__TODO__"'
  active_states:
    - "__TODO__"
    - "__DOING__"
  in_progress_state: "__DOING__"
  handoff_state: "__REVIEW__"
  terminal_states:
    - "__DONE__"

polling:
  interval_ms: 30000

# 引擎内置价格表没有收录 OpenRouter 的这两个模型，手动定价（USD / 百万 token）。
# 换用其他模型时，按同样格式补一条，否则花费会显示为「未定价」。
token_rates:
  "openrouter/deepseek/deepseek-v4.1-flash-1214":
    input_per_mtok: 0.018
    output_per_mtok: 0.20
    cache_read_per_mtok: 0.003
    cache_write_per_mtok: 0.018
  "openrouter/deepseek/deepseek-v4.1-flash-1017":
    input_per_mtok: 0.036
    output_per_mtok: 0.50
    cache_read_per_mtok: 0.010
    cache_write_per_mtok: 0.036

workspace:
  root: __WORKSPACE_ROOT__

hooks:
  after_create: |
    set -e
    token_file="$HOME/.config/github-apps/installation-token"
    cred="$(mktemp)"
    cat > "$cred" <<'CREDSCRIPT'
    #!/bin/sh
    token_file="$HOME/.config/github-apps/installation-token"
    if [ -s "$token_file" ]; then
      token="$(cat "$token_file")"
    else
      token="${AGENTDECK_GITHUB_TOKEN}"
    fi
    echo username=x-access-token
    echo "password=${token}"
    CREDSCRIPT
    chmod +x "$cred"
    git -c credential.helper="$cred" clone --depth 1 "https://github.com/__REPO__.git" .
    cp "$cred" .git/agentdeck-credential
    chmod +x .git/agentdeck-credential
    git config --local credential.helper "$PWD/.git/agentdeck-credential"
    rm -f "$cred"
    mkdir -p .agentdeck
    cat > .agentdeck/create-pr.sh <<'PRSCRIPT'
    #!/bin/sh
    set -e
    token_file="$HOME/.config/github-apps/installation-token"
    if [ -s "$token_file" ]; then
      AGENTDECK_GITHUB_TOKEN="$(cat "$token_file")"
    fi
    : "${AGENTDECK_GITHUB_TOKEN:?AGENTDECK_GITHUB_TOKEN is not set}"
    owner="__OWNER__"
    repo="__REPO_NAME__"
    base="__BASE__"
    branch="agentdeck/${AGENTDECK_ISSUE_IDENTIFIER}"
    api="https://api.github.com/repos/$owner/$repo"
    auth="Authorization: Bearer $AGENTDECK_GITHUB_TOKEN"
    accept="Accept: application/vnd.github+json"

    resp=$(curl -sS -H "$auth" -H "$accept" "$api/pulls?head=$owner:$branch&state=open")
    num=$(printf '%s' "$resp" | grep -o '"number":[[:space:]]*[0-9][0-9]*' | head -1 | grep -o '[0-9][0-9]*' || true)

    if [ -z "$num" ]; then
      title=$(printf '%s' "${AGENTDECK_ISSUE_IDENTIFIER}: ${AGENTDECK_ISSUE_TITLE}" | tr '\n' ' ' | sed 's/\\/\\\\/g; s/"/\\"/g')
      resp=$(curl -sS -X POST -H "$auth" -H "$accept" -H "X-GitHub-Api-Version: 2022-11-28" "$api/pulls" \
        -d "{\"title\":\"$title\",\"head\":\"$branch\",\"base\":\"$base\",\"body\":\"Closes ${AGENTDECK_ISSUE_IDENTIFIER}\"}")
      num=$(printf '%s' "$resp" | grep -o '"number":[[:space:]]*[0-9][0-9]*' | head -1 | grep -o '[0-9][0-9]*' || true)
    fi

    if [ -z "$num" ]; then
      echo "创建 PR 失败：$resp" >&2
      exit 1
    fi

    mkdir -p .agentdeck
    printf '{"pr_number":%s,"owner":"%s","repo":"%s","branch":"%s","pushed_at":"%s"}\n' \
      "$num" "$owner" "$repo" "$branch" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > .agentdeck/scm.json
    echo "PR #$num 已创建或复用：$branch"
    PRSCRIPT
    chmod +x .agentdeck/create-pr.sh
  before_run: |
    git fetch --depth 1 origin "+refs/heads/__BASE__:refs/remotes/origin/__BASE__"
    branch="agentdeck/${AGENTDECK_ISSUE_IDENTIFIER}"
    if git fetch --depth 1 origin "+refs/heads/$branch:refs/remotes/origin/$branch" 2>/dev/null; then
      git checkout -B "$branch" "origin/$branch"
    else
      git checkout -B "$branch" "origin/__BASE__"
    fi
  timeout_ms: 180000

__AGENT_BLOCK__

reactions:
  review_comments:
    provider: github
    escalation: label
    escalation_label: "status:blocked"
    poll_interval_ms: 120000
    debounce_ms: 60000
    max_continuation_turns: 3
  label_commands:
    provider: github
    review_label: "agentdeck:review"
    fix_label: "agentdeck:fix"
    poll_interval_ms: 60000

notifications:
  - kind: tracker_comment
    events:
      - session.completed
      - session.stopped
      - session.failed
  - kind: webhook
    url: http://127.0.0.1:__RELAY_PORT__/notify/__PROJECT_ID__
    events:
      - session.completed
      - session.stopped
      - session.failed
---

你是一名资深工程师，负责这个仓库里的一个 issue。

## 任务

**{{ .issue.identifier }}**: {{ .issue.title }}

{{ .issue.description }}

## 交付要求

1. 完成实现，必要时补测试，不要改动与本 issue 无关的文件。
2. 提交改动：

   ```sh
   git add -A
   git commit -m "agentdeck({{ .issue.identifier }}): {{ .issue.title }}"
   ```

3. 推送分支（工作区已配置好凭证）：

   ```sh
   git push -u origin HEAD
   ```

4. 创建 PR 并登记 PR 坐标（脚本会调用 GitHub API，已经配好 token）：

   ```sh
   ./.agentdeck/create-pr.sh
   ```

6. 如果无法继续，按提示把原因写进 `.agentdeck/status`（`blocked` / `needs-human-review` / `no-change-needed`）。
7. 面向人的说明用中文写：`.agentdeck/status` 的原因、给评审人的交付摘要、PR 描述都用中文；代码和提交信息保持仓库现有习惯。
"#;

pub fn render(
    input: &NewProjectInput,
    project_id: &str,
    workspace_root: &str,
    relay_port: u16,
) -> String {
    let (owner, repo_name) = input
        .repo
        .split_once('/')
        .map(|(o, r)| (o.to_string(), r.to_string()))
        .unwrap_or_else(|| (input.repo.clone(), input.repo.clone()));

    let model_line = if input.model.trim().is_empty() {
        String::new()
    } else {
        format!("  model: {}\n", input.model.trim())
    };
    let agent_block = match input.agent_kind.as_str() {
        "opencode" => format!(
            "agent:\n  kind: agent-client-protocol\n  command: opencode acp\n  max_concurrent_agents: {n}\n  max_turns: 20\n  max_cost_usd: 10\n\nagent-client-protocol:\n  permissions: approve-all\n{model}  env:\n    OPENCODE_CONFIG_CONTENT: '{{\"share\":\"disabled\",\"compaction\":{{\"auto\":false}},\"agent\":{{\"title\":{{\"disable\":true}}}}}}'\n    OPENCODE_DISABLE_AUTOUPDATE: \"true\"\n",
            n = input.max_concurrent,
            model = model_line
        ),
        "codex" => format!(
            "agent:\n  kind: codex\n  max_concurrent_agents: {n}\n  max_turns: 20\n  max_cost_usd: 10\n",
            n = input.max_concurrent
        ),
        _ => format!(
            "agent:\n  kind: claude-code\n  max_concurrent_agents: {n}\n  max_turns: 20\n  max_cost_usd: 10\n\nclaude-code:\n  permission_mode: bypassPermissions\n{model}",
            n = input.max_concurrent,
            model = model_line
        ),
    };

    TEMPLATE
        .replace("__AGENT_BLOCK__", agent_block.trim_end())
        .replace("__REPO_NAME__", &repo_name)
        .replace("__OWNER__", &owner)
        .replace("__REPO__", &input.repo)
        .replace("__BASE__", &input.base_branch)
        .replace("__TODO__", &input.status_todo)
        .replace("__DOING__", &input.status_doing)
        .replace("__REVIEW__", &input.status_review)
        .replace("__DONE__", &input.status_done)
        .replace("__WORKSPACE_ROOT__", workspace_root)
        .replace("__RELAY_PORT__", &relay_port.to_string())
        .replace("__PROJECT_ID__", project_id)
}

fn label_color(label: &str, todo: &str, doing: &str, review: &str, done: &str) -> &'static str {
    if label == todo {
        "6e7781"
    } else if label == doing {
        "d4a72c"
    } else if label == review {
        "8250df"
    } else if label == done {
        "1a7f37"
    } else {
        "6e7781"
    }
}

/// Create the workflow state labels the GitHub adapter expects. The adapter
/// never creates labels itself, so a fresh repository would dispatch nothing.
pub async fn ensure_labels(
    client: &reqwest::Client,
    token: &str,
    repo: &str,
    input: &NewProjectInput,
) -> Vec<String> {
    let mut warnings = Vec::new();
    let labels = [
        (&input.status_todo, "待处理"),
        (&input.status_doing, "处理中"),
        (&input.status_review, "待评审"),
        (&input.status_done, "已完成"),
        (&"status:blocked".to_string(), "需要人工"),
        (&"agentdeck:fix".to_string(), "触发修复"),
        (&"agentdeck:review".to_string(), "触发评审"),
    ];

    for (label, description) in labels {
        let url = format!("https://api.github.com/repos/{repo}/labels");
        let body = json!({
            "name": label,
            "color": label_color(label, &input.status_todo, &input.status_doing, &input.status_review, &input.status_done),
            "description": description,
        });
        match client
            .post(&url)
            .header("Accept", "application/vnd.github+json")
            .header("Authorization", format!("Bearer {token}"))
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", "AgentDeck")
            .json(&body)
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {}
            Ok(resp) if resp.status().as_u16() == 422 => {
                // Already exists; the adapter only needs the name.
            }
            Ok(resp) => {
                let status = resp.status().as_u16();
                let text = resp.text().await.unwrap_or_default();
                warnings.push(format!(
                    "创建标签 {label} 失败（HTTP {status}）：{}",
                    text.chars().take(200).collect::<String>()
                ));
            }
            Err(e) => warnings.push(format!("创建标签 {label} 失败：{e}")),
        }
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> NewProjectInput {
        NewProjectInput {
            name: "demo".into(),
            repo: "acme/demo".into(),
            directory: "/tmp/demo".into(),
            base_branch: "main".into(),
            agent_kind: "claude-code".into(),
            model: String::new(),
            max_concurrent: 2,
            port: 7678,
            status_todo: DEFAULT_TODO.into(),
            status_doing: DEFAULT_DOING.into(),
            status_review: DEFAULT_REVIEW.into(),
            status_done: DEFAULT_DONE.into(),
            token: None,
            create_labels: false,
        }
    }

    #[test]
    fn template_fills_every_placeholder() {
        let text = render(&sample(), "p123", "/tmp/workspaces/p123", 7679);
        assert!(text.contains("project: acme/demo"));
        assert!(text.contains("in_progress_state: \"status:doing\""));
        assert!(text.contains("handoff_state: \"status:review\""));
        assert!(text.contains("http://127.0.0.1:7679/notify/p123"));
        assert!(text.contains("root: /tmp/workspaces/p123"));
        assert!(text.contains("token_rates:"));
        assert!(!text.contains("__"));
    }

    fn validate_with_engine(input: &NewProjectInput, label: &str) {
        let Some(binary) = crate::supervisor::resolve_engine("").ok() else {
            eprintln!("agentdeck binary not installed; skipping");
            return;
        };
        let dir = std::env::temp_dir().join(format!(
            "agentdeck-wf-{}-{}",
            std::process::id(),
            label
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("WORKFLOW.md");
        std::fs::write(&path, render(input, "p123", "/tmp/ws", 7679)).unwrap();

        let output = std::process::Command::new(binary)
            .env("AGENTDECK_GITHUB_TOKEN", "test-token")
            .arg("validate")
            .arg(&path)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "validate failed for {}\nstdout: {stdout}\nstderr: {stderr}",
            input.agent_kind
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rendered_workflow_validates_with_the_engine() {
        validate_with_engine(&sample(), "claude");
    }

    #[test]
    fn opencode_uses_acp_without_retired_keys() {
        let mut input = sample();
        input.agent_kind = "opencode".into();
        let text = render(&input, "p123", "/tmp/ws", 7679);
        assert!(text.contains("kind: agent-client-protocol"));
        assert!(text.contains("command: opencode acp"));
        assert!(!text.contains("claude-code:"));
        validate_with_engine(&input, "opencode-acp");
    }

    #[test]
    fn opencode_carries_the_configured_model() {
        let mut input = sample();
        input.agent_kind = "opencode".into();
        input.model = "openrouter/~deepseek/deepseek-v4-flash-latest".into();
        let text = render(&input, "p123", "/tmp/ws", 7679);
        assert!(text.contains("model: openrouter/~deepseek/deepseek-v4-flash-latest"));
        validate_with_engine(&input, "opencode-model");
    }

    #[test]
    fn codex_omits_the_claude_code_block() {
        let mut input = sample();
        input.agent_kind = "codex".into();
        let text = render(&input, "p123", "/tmp/ws", 7679);
        assert!(text.contains("kind: codex"));
        assert!(!text.contains("claude-code:"));
        validate_with_engine(&input, "codex");
    }
}
