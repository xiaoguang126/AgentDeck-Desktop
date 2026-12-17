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
    /// Every `tracker.active_states` entry, in order.
    pub active_states: Vec<String>,
    /// `tracker.handoff_state`, the label written after a successful run.
    pub handoff_state: Option<String>,
    /// `tracker.terminal_states`, the labels that end an issue.
    pub terminal_states: Vec<String>,
    /// `agent.kind`, used to pick the CLI that drafts an issue.
    pub agent_kind: Option<String>,
    /// `tracker.query_filter`, the label query the engine polls.
    pub query_filter: Option<String>,
}

impl WorkflowMeta {
    /// Every label that moves an issue between states, plus the blocked label
    /// the generated workflow uses for escalations. Changing state means
    /// removing all of these and adding the target.
    pub fn state_labels(&self) -> Vec<String> {
        let mut labels: Vec<String> = Vec::new();
        let mut push = |label: &str| {
            let label = label.trim();
            if !label.is_empty() && !labels.iter().any(|existing| existing == label) {
                labels.push(label.to_string());
            }
        };
        for label in &self.active_states {
            push(label);
        }
        if let Some(label) = &self.handoff_state {
            push(label);
        }
        for label in &self.terminal_states {
            push(label);
        }
        push("status:blocked");
        labels
    }

    /// Labels named by `tracker.query_filter` that are not state labels, such
    /// as `platform:ios`. Issues created from the app carry them so the
    /// project that owns this workflow picks the issue up.
    pub fn extra_issue_labels(&self) -> Vec<String> {
        let Some(query) = self.query_filter.as_deref() else {
            return Vec::new();
        };
        let states = self.state_labels();
        let mut out: Vec<String> = Vec::new();
        let mut rest = query;
        while let Some(pos) = rest.find("label:") {
            let excluded = pos > 0 && rest[..pos].ends_with('-');
            rest = &rest[pos + "label:".len()..];
            let value = if let Some(stripped) = rest.strip_prefix('"') {
                match stripped.find('"') {
                    Some(end) => {
                        let value = &stripped[..end];
                        rest = &stripped[end + 1..];
                        value
                    }
                    None => stripped,
                }
            } else if let Some(stripped) = rest.strip_prefix('\'') {
                match stripped.find('\'') {
                    Some(end) => {
                        let value = &stripped[..end];
                        rest = &stripped[end + 1..];
                        value
                    }
                    None => stripped,
                }
            } else {
                let end = rest
                    .find(|c: char| c.is_whitespace())
                    .unwrap_or(rest.len());
                let value = &rest[..end];
                rest = &rest[end..];
                value
            };
            let value = value.trim();
            if !excluded
                && !value.is_empty()
                && !states.iter().any(|state| state == value)
                && !out.iter().any(|existing| existing == value)
            {
                out.push(value.to_string());
            }
        }
        out
    }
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
    let mut list_key: Option<&str> = None;
    for line in front {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') {
            list_key = None;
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
                if let Some(key) = list_key {
                    if let Some(item) = trimmed.strip_prefix("- ") {
                        let label = unquote(item);
                        if key == "active_states" {
                            if meta.todo_label.is_none() {
                                meta.todo_label = Some(label.clone());
                            }
                            meta.active_states.push(label);
                        } else {
                            meta.terminal_states.push(label);
                        }
                        continue;
                    }
                    list_key = None;
                }
                if let Some(value) = trimmed.strip_prefix("project:") {
                    if meta.repo.is_none() {
                        meta.repo = Some(unquote(value));
                    }
                } else if let Some(value) = trimmed.strip_prefix("handoff_state:") {
                    meta.handoff_state = Some(unquote(value));
                } else if let Some(value) = trimmed.strip_prefix("query_filter:") {
                    meta.query_filter = Some(unquote(value));
                } else if trimmed == "active_states:" {
                    list_key = Some("active_states");
                } else if trimmed == "terminal_states:" {
                    list_key = Some("terminal_states");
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
  handoff_state: "status:review"
  terminal_states:
    - "status:done"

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
        assert_eq!(
            meta.active_states,
            vec!["status:todo".to_string(), "status:doing".to_string()]
        );
        assert_eq!(meta.handoff_state.as_deref(), Some("status:review"));
        assert_eq!(meta.terminal_states, vec!["status:done".to_string()]);
    }

    #[test]
    fn state_labels_cover_every_transition() {
        let labels = parse(WORKFLOW).state_labels();
        assert!(labels.contains(&"status:todo".to_string()));
        assert!(labels.contains(&"status:doing".to_string()));
        assert!(labels.contains(&"status:review".to_string()));
        assert!(labels.contains(&"status:done".to_string()));
        assert!(labels.contains(&"status:blocked".to_string()));
    }


    #[test]
    fn extra_issue_labels_come_from_query_filter() {
        let text = WORKFLOW.replace(
            "query_filter: 'is:open label:\"status:todo\"'",
            "query_filter: 'is:open label:\"status:todo\" label:\"platform:ios\" -label:\"wontfix\"'",
        );
        let meta = parse(&text);
        assert_eq!(
            meta.extra_issue_labels(),
            vec!["platform:ios".to_string()]
        );
    }

    #[test]
    fn missing_front_matter_is_empty() {
        assert_eq!(parse("just a prompt"), WorkflowMeta::default());
    }
}
