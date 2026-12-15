use std::fs;
use std::path::Path;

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
