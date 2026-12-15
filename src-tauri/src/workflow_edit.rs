use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct WorkflowSettings {
    /// polling.interval_ms
    pub poll_interval_ms: Option<u64>,
    /// reactions.review_comments.poll_interval_ms
    pub review_poll_interval_ms: Option<u64>,
    /// reactions.label_commands.poll_interval_ms
    pub label_poll_interval_ms: Option<u64>,
    /// reactions.review_comments.debounce_ms
    pub debounce_ms: Option<u64>,
    /// reactions.review_comments.max_continuation_turns
    pub max_continuation_turns: Option<u32>,
    /// agent.max_concurrent_agents
    pub max_concurrent_agents: Option<u32>,
    /// agent.max_daily_cost_usd; 0 or absent means unlimited
    pub max_daily_cost_usd: Option<f64>,
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn block_bounds(
    lines: &[String],
    start: usize,
    end: usize,
    depth: usize,
    name: &str,
) -> Option<(usize, usize)> {
    let header = format!("{}{}:", "  ".repeat(depth), name);
    let index = (start..end).find(|&i| lines[i].trim_end() == header)?;
    let mut block_end = index + 1;
    while block_end < end {
        let line = &lines[block_end];
        if !line.trim().is_empty() && indent_of(line) <= depth * 2 {
            break;
        }
        block_end += 1;
    }
    Some((index, block_end))
}

/// Find or create the block path and return the range of its body.
fn ensure_block(lines: &mut Vec<String>, path: &[&str]) -> Option<(usize, usize)> {
    let (start, mut end) = front_matter(lines)?;
    let mut depth = 0usize;
    let mut range_start = start + 1;
    for name in path {
        match block_bounds(lines, range_start, end, depth, name) {
            Some((header, block_end)) => {
                range_start = header + 1;
                end = block_end;
                depth += 1;
            }
            None => {
                let indent = "  ".repeat(depth);
                let insert_at = end;
                lines.insert(insert_at, format!("{indent}{name}:"));
                end += 1;
                range_start = insert_at + 1;
                depth += 1;
            }
        }
    }
    Some((range_start, end))
}

fn get_key(lines: &[String], blocks: &[&str], key: &str) -> Option<String> {
    let (start, end) = front_matter(lines)?;
    let mut depth = 0usize;
    let mut range_start = start + 1;
    let mut range_end = end;
    for name in blocks {
        let (header, block_end) = block_bounds(lines, range_start, range_end, depth, name)?;
        range_start = header + 1;
        range_end = block_end;
        depth += 1;
    }
    let indent = "  ".repeat(blocks.len());
    let prefix = format!("{indent}{key}:");
    for line in &lines[range_start..range_end] {
        if line.starts_with(&prefix) {
            return Some(
                line[prefix.len()..]
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .to_string(),
            );
        }
    }
    None
}

fn set_key(lines: &mut Vec<String>, blocks: &[&str], key: &str, value: &str) {
    let Some((range_start, range_end)) = ensure_block(lines, blocks) else {
        return;
    };
    let indent = "  ".repeat(blocks.len());
    let prefix = format!("{indent}{key}:");
    for index in range_start..range_end {
        if lines[index].starts_with(&prefix) {
            lines[index] = format!("{indent}{key}: {value}");
            return;
        }
    }
    lines.insert(range_end, format!("{indent}{key}: {value}"));
}

fn remove_key(lines: &mut Vec<String>, blocks: &[&str], key: &str) {
    let Some((start, end)) = front_matter(lines) else {
        return;
    };
    let mut depth = 0usize;
    let mut range_start = start + 1;
    let mut range_end = end;
    for name in blocks {
        let Some((header, block_end)) = block_bounds(lines, range_start, range_end, depth, name) else {
            return;
        };
        range_start = header + 1;
        range_end = block_end;
        depth += 1;
    }
    let indent = "  ".repeat(blocks.len());
    let prefix = format!("{indent}{key}:");
    if let Some(index) = (range_start..range_end).find(|&i| lines[i].starts_with(&prefix)) {
        lines.remove(index);
    }
}

fn parse_u64(value: &str) -> Option<u64> {
    value.trim().parse().ok()
}

pub fn workspace_root(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    get_key(&lines, &["workspace"], "root")
}

pub fn read_settings(path: &Path) -> WorkflowSettings {
    let Ok(text) = fs::read_to_string(path) else {
        return WorkflowSettings::default();
    };
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    WorkflowSettings {
        poll_interval_ms: get_key(&lines, &["polling"], "interval_ms").and_then(|v| parse_u64(&v)),
        review_poll_interval_ms: get_key(
            &lines,
            &["reactions", "review_comments"],
            "poll_interval_ms",
        )
        .and_then(|v| parse_u64(&v)),
        label_poll_interval_ms: get_key(
            &lines,
            &["reactions", "label_commands"],
            "poll_interval_ms",
        )
        .and_then(|v| parse_u64(&v)),
        debounce_ms: get_key(&lines, &["reactions", "review_comments"], "debounce_ms")
            .and_then(|v| parse_u64(&v)),
        max_continuation_turns: get_key(
            &lines,
            &["reactions", "review_comments"],
            "max_continuation_turns",
        )
        .and_then(|v| v.parse().ok()),
        max_concurrent_agents: get_key(&lines, &["agent"], "max_concurrent_agents")
            .and_then(|v| v.parse().ok()),
        max_daily_cost_usd: get_key(&lines, &["agent"], "max_daily_cost_usd")
            .and_then(|v| v.parse().ok()),
    }
}

/// Apply the settings to the workflow text and return the new content.
pub fn apply_settings(text: &str, settings: &WorkflowSettings) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if let Some(value) = settings.poll_interval_ms {
        set_key(&mut lines, &["polling"], "interval_ms", &value.to_string());
    }
    if let Some(value) = settings.review_poll_interval_ms {
        set_key(
            &mut lines,
            &["reactions", "review_comments"],
            "poll_interval_ms",
            &value.to_string(),
        );
    }
    if let Some(value) = settings.label_poll_interval_ms {
        set_key(
            &mut lines,
            &["reactions", "label_commands"],
            "poll_interval_ms",
            &value.to_string(),
        );
    }
    if let Some(value) = settings.debounce_ms {
        set_key(
            &mut lines,
            &["reactions", "review_comments"],
            "debounce_ms",
            &value.to_string(),
        );
    }
    if let Some(value) = settings.max_continuation_turns {
        set_key(
            &mut lines,
            &["reactions", "review_comments"],
            "max_continuation_turns",
            &value.to_string(),
        );
    }
    if let Some(value) = settings.max_concurrent_agents {
        set_key(
            &mut lines,
            &["agent"],
            "max_concurrent_agents",
            &value.to_string(),
        );
    }
    match settings.max_daily_cost_usd {
        Some(value) if value > 0.0 => set_key(
            &mut lines,
            &["agent"],
            "max_daily_cost_usd",
            &format!("{value}"),
        ),
        _ => remove_key(&mut lines, &["agent"], "max_daily_cost_usd"),
    }
    lines.join("\n") + "\n"
}

/// Agent kinds that carry a settings block with a model key.
const BLOCKS: [&str; 3] = ["agent-client-protocol", "claude-code", "codex"];

fn front_matter(lines: &[String]) -> Option<(usize, usize)> {
    let start = lines.iter().position(|line| line.trim() == "---")?;
    let end = lines
        .iter()
        .enumerate()
        .skip(start + 1)
        .find(|(_, line)| line.trim() == "---")
        .map(|(index, _)| index)?;
    Some((start, end))
}

fn agent_kind(lines: &[String], start: usize, end: usize) -> String {
    let mut in_agent = false;
    for line in &lines[start + 1..end] {
        if line.starts_with("agent:") {
            in_agent = true;
            continue;
        }
        if in_agent {
            if line.trim().is_empty() {
                continue;
            }
            if !line.starts_with(' ') {
                in_agent = false;
                continue;
            }
            if let Some(value) = line.trim().strip_prefix("kind:") {
                return value.trim().trim_matches('"').trim_matches('\'').to_string();
            }
        }
    }
    "agent-client-protocol".to_string()
}

fn block_name(kind: &str) -> &'static str {
    BLOCKS
        .iter()
        .find(|block| **block == kind)
        .copied()
        .unwrap_or("agent-client-protocol")
}

fn block_range(lines: &[String], start: usize, end: usize, block: &str) -> Option<(usize, usize)> {
    let header = format!("{block}:");
    let start_index = (start + 1..end).find(|&i| lines[i].trim_end() == header)?;
    let mut end_index = start_index + 1;
    while end_index < end {
        let line = &lines[end_index];
        if !line.trim().is_empty() && !line.starts_with(' ') {
            break;
        }
        end_index += 1;
    }
    Some((start_index, end_index))
}

fn model_value(line: &str) -> Option<String> {
    line.trim()
        .strip_prefix("model:")
        .map(|value| value.trim().trim_matches('"').trim_matches('\'').to_string())
}

/// Read the model configured for the workflow's agent block.
pub fn read_model(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let (start, end) = front_matter(&lines)?;
    let block = block_name(&agent_kind(&lines, start, end));
    let (block_start, block_end) = block_range(&lines, start, end, block)?;
    for line in &lines[block_start + 1..block_end] {
        if line.starts_with("  ") && !line.starts_with("   ") {
            if let Some(value) = model_value(line) {
                return Some(value);
            }
        }
    }
    None
}

fn update_env_model(lines: &mut [String], model: &str) {
    for line in lines.iter_mut() {
        if !line.contains("OPENCODE_CONFIG_CONTENT") || !line.contains("\"model\":") {
            continue;
        }
        if model.is_empty() {
            // Drop the model member, keeping the rest of the JSON intact.
            let mut value = line.clone();
            if let Some(pos) = value.find("\"model\":") {
                let rest = &value[pos..];
                if let Some(end) = rest.find('}').or_else(|| rest.find(',')) {
                    let mut tail = rest[end..].to_string();
                    if tail.starts_with(',') {
                        tail.remove(0);
                    }
                    value.replace_range(pos.., &tail);
                }
            }
            *line = value;
        } else {
            let mut value = line.clone();
            if let Some(pos) = value.find("\"model\":") {
                let after = &value[pos + "\"model\":".len()..];
                if let Some(open) = after.find('"') {
                    if let Some(close) = after[open + 1..].find('"') {
                        let from = pos + "\"model\":".len() + open + 1;
                        let to = from + close;
                        value.replace_range(from..to, model);
                    }
                }
            }
            *line = value;
        }
    }
}

/// Write the model into the workflow's agent block. An empty model removes it.
pub fn write_model(path: &Path, model: &str) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("读取 WORKFLOW.md 失败：{e}"))?;
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let (start, end) = front_matter(&lines).ok_or_else(|| "WORKFLOW.md 缺少 YAML front matter".to_string())?;
    let block = block_name(&agent_kind(&lines, start, end));

    let (block_start, block_end) = match block_range(&lines, start, end, block) {
        Some(range) => range,
        None => {
            let insert_at = end;
            lines.insert(insert_at, format!("{block}:"));
            lines.insert(insert_at + 1, "  model:".to_string());
            (insert_at, insert_at + 2)
        }
    };

    let mut model_line = None;
    for index in block_start + 1..block_end {
        if lines[index].starts_with("  ") && !lines[index].starts_with("   ") && lines[index].trim_start().starts_with("model:") {
            model_line = Some(index);
            break;
        }
    }

    match model_line {
        Some(index) => {
            if model.is_empty() {
                lines.remove(index);
            } else {
                lines[index] = format!("  model: {model}");
            }
        }
        None => {
            if !model.is_empty() {
                lines.insert(block_start + 1, format!("  model: {model}"));
            }
        }
    }

    update_env_model(&mut lines, model);
    fs::write(path, lines.join("\n") + "\n").map_err(|e| format!("写入 WORKFLOW.md 失败：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> tempfile_path::TempPath {
        tempfile_path::TempPath::new(
            "---\ntracker:\n  kind: github\nagent:\n  kind: agent-client-protocol\nagent-client-protocol:\n  permissions: approve-all\n  model: old/model\n  env:\n    OPENCODE_CONFIG_CONTENT: '{\"share\":\"disabled\",\"model\":\"old/model\"}'\n---\nprompt\n",
        )
    }

    mod tempfile_path {
        use std::path::{Path, PathBuf};
        pub struct TempPath(pub PathBuf);
        impl TempPath {
            pub fn new(body: &str) -> Self {
                let path = std::env::temp_dir().join(format!(
                    "agentdeck-wfedit-{}-{}.md",
                    std::process::id(),
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_nanos()
                ));
                std::fs::write(&path, body).unwrap();
                Self(path)
            }
            pub fn path(&self) -> &Path {
                &self.0
            }
        }
        impl Drop for TempPath {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }
    }

    #[test]
    fn reads_the_model_from_the_agent_block() {
        let file = sample();
        assert_eq!(read_model(file.path()).as_deref(), Some("old/model"));
    }

    #[test]
    fn replaces_the_model_and_the_env_copy() {
        let file = sample();
        write_model(file.path(), "openrouter/deepseek/deepseek-v4.1-flash-1017").unwrap();
        let text = std::fs::read_to_string(file.path()).unwrap();
        assert!(text.contains("  model: openrouter/deepseek/deepseek-v4.1-flash-1017"));
        assert!(text.contains("\"model\":\"openrouter/deepseek/deepseek-v4.1-flash-1017\""));
        assert!(!text.contains("old/model"));
        assert_eq!(
            read_model(file.path()).as_deref(),
            Some("openrouter/deepseek/deepseek-v4.1-flash-1017")
        );
    }

    fn settings_sample() -> String {
        "---\n# keep me\npolling:\n  interval_ms: 30000\nagent:\n  kind: agent-client-protocol\n  max_concurrent_agents: 2\nreactions:\n  review_comments:\n    provider: github\n    poll_interval_ms: 120000\n    debounce_ms: 60000\n    max_continuation_turns: 3\n  label_commands:\n    provider: github\n    poll_interval_ms: 60000\n---\nprompt\n".to_string()
    }

    #[test]
    fn reads_workflow_settings() {
        let file = tempfile_path::TempPath::new(&settings_sample());
        let settings = read_settings(file.path());
        assert_eq!(settings.poll_interval_ms, Some(30000));
        assert_eq!(settings.review_poll_interval_ms, Some(120000));
        assert_eq!(settings.label_poll_interval_ms, Some(60000));
        assert_eq!(settings.debounce_ms, Some(60000));
        assert_eq!(settings.max_continuation_turns, Some(3));
        assert_eq!(settings.max_concurrent_agents, Some(2));
        assert_eq!(settings.max_daily_cost_usd, None);
    }

    #[test]
    fn applies_workflow_settings_and_keeps_comments() {
        let text = settings_sample();
        let settings = WorkflowSettings {
            poll_interval_ms: Some(60000),
            review_poll_interval_ms: Some(180000),
            label_poll_interval_ms: Some(90000),
            debounce_ms: Some(30000),
            max_continuation_turns: Some(5),
            max_concurrent_agents: Some(4),
            max_daily_cost_usd: Some(25.5),
        };
        let updated = apply_settings(&text, &settings);
        assert!(updated.contains("# keep me"));
        assert!(updated.contains("interval_ms: 60000"));
        assert!(updated.contains("poll_interval_ms: 180000"));
        assert!(updated.contains("poll_interval_ms: 90000"));
        assert!(updated.contains("debounce_ms: 30000"));
        assert!(updated.contains("max_continuation_turns: 5"));
        assert!(updated.contains("max_concurrent_agents: 4"));
        assert!(updated.contains("max_daily_cost_usd: 25.5"));
        assert!(updated.contains("prompt"));
    }

    #[test]
    fn creates_missing_blocks() {
        let text = "---\nagent:\n  kind: agent-client-protocol\n---\nprompt\n";
        let settings = WorkflowSettings {
            poll_interval_ms: Some(45000),
            review_poll_interval_ms: Some(120000),
            ..Default::default()
        };
        let updated = apply_settings(text, &settings);
        assert!(updated.contains("polling:\n  interval_ms: 45000"));
        assert!(updated.contains("reactions:\n  review_comments:\n    poll_interval_ms: 120000"));
    }

    #[test]
    fn empty_model_removes_the_line_and_the_env_member() {
        let file = sample();
        write_model(file.path(), "").unwrap();
        let text = std::fs::read_to_string(file.path()).unwrap();
        assert!(!text.contains("model: old/model"));
        assert!(!text.contains("\"model\""));
        assert_eq!(read_model(file.path()), None);
    }
}
