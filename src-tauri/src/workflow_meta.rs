use std::fs;
use std::path::Path;

/// Values the desktop app needs from a WORKFLOW.md so it can talk to the same
/// repository the engine polls.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct WorkflowMeta {
    /// `tracker.project`, i.e. `owner/repo`.
    pub repo: Option<String>,
    /// Base branch named by the hooks (`refs/heads/<branch>`).
    pub base_branch: Option<String>,
    /// First entry of `tracker.active_states`, the label that dispatches work.
    pub todo_label: Option<String>,
    /// `agent.kind`, used to pick the CLI that drafts an issue.
    pub agent_kind: Option<String>,
}

pub fn read(path: &Path) -> WorkflowMeta {
    fs::read_to_string(path)
        .map(|text| parse(&text))
        .unwrap_or_default()
}

fn unquote(value: &str) -> String {
    value
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim()
        .to_string()
}

pub fn parse(text: &str) -> WorkflowMeta {
    let mut meta = WorkflowMeta::default();
    let lines: Vec<&str> = text.lines().collect();

    let Some(start) = lines.iter().position(|line| line.trim() == "---") else {
        return meta;
    };
    let Some(end) = lines
        .iter()
        .enumerate()
        .skip(start + 1)
        .find(|(_, line)| line.trim() == "---")
        .map(|(index, _)| index)
    else {
        return meta;
    };
    let front = &lines[start + 1..end];

    let mut section: Option<&str> = None;
    let mut in_active_states = false;
    for line in front {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') {
            in_active_states = false;
            section = line
                .trim_end()
                .strip_suffix(':')
                .map(str::trim)
                .filter(|key| !key.is_empty());
            continue;
        }
        let trimmed = line.trim();
        match section {
            Some("tracker") => {
                if in_active_states {
                    if let Some(item) = trimmed.strip_prefix("- ") {
                        if meta.todo_label.is_none() {
                            meta.todo_label = Some(unquote(item));
                        }
                        in_active_states = false;
                    }
                    continue;
                }
                if let Some(value) = trimmed.strip_prefix("project:") {
                    if meta.repo.is_none() {
                        meta.repo = Some(unquote(value));
                    }
                } else if trimmed == "active_states:" {
                    in_active_states = true;
                }
            }
            Some("agent") => {
                if let Some(value) = trimmed.strip_prefix("kind:") {
                    if meta.agent_kind.is_none() {
                        meta.agent_kind = Some(unquote(value));
                    }
                }
            }
            _ => {}
        }
    }

    // The generated hooks name the base branch as `refs/heads/<branch>`. The
    // agent branch line uses `$branch`, which is skipped.
    for line in front {
        let Some(pos) = line.find("refs/heads/") else {
            continue;
        };
        let rest = &line[pos + "refs/heads/".len()..];
        let value: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
            .collect();
        if !value.is_empty() && !value.starts_with('$') {
            meta.base_branch = Some(value);
            break;
        }
    }

    meta
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORKFLOW: &str = r#"---
tracker:
  kind: github
  api_key: $AGENTDECK_GITHUB_TOKEN
  project: acme/demo
  query_filter: 'is:open label:"status:todo"'
  active_states:
    - "status:todo"
    - "status:doing"

workspace:
  root: /tmp/ws

hooks:
  before_run: |
    git fetch --depth 1 origin "+refs/heads/trunk:refs/remotes/origin/trunk"
    branch="agentdeck/${AGENTDECK_ISSUE_IDENTIFIER}"
    git checkout -B "$branch" "origin/trunk"

agent:
  kind: claude-code
  max_turns: 20
---
prompt
"#;

    #[test]
    fn reads_repo_branch_label_and_agent() {
        let meta = parse(WORKFLOW);
        assert_eq!(meta.repo.as_deref(), Some("acme/demo"));
        assert_eq!(meta.base_branch.as_deref(), Some("trunk"));
        assert_eq!(meta.todo_label.as_deref(), Some("status:todo"));
        assert_eq!(meta.agent_kind.as_deref(), Some("claude-code"));
    }

    #[test]
    fn missing_front_matter_is_empty() {
        assert_eq!(parse("just a prompt"), WorkflowMeta::default());
    }
}
