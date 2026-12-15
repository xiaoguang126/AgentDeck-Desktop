use crate::config::DingTalkConfig;
use base64::{engine::general_purpose::STANDARD, Engine};
use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

pub fn event_style(event: &str) -> (&'static str, &'static str) {
    match event {
        "session.completed" => ("✅", "任务完成"),
        "session.stopped" => ("⚠️", "需要人工处理"),
        "session.failed" => ("❌", "任务失败"),
        "session.started" => ("▶️", "开始执行"),
        "agent.message" => ("💬", "Agent 消息"),
        "budget.held" => ("💸", "预算拦截"),
        "auto_merge.merged" => ("🔀", "已自动合并"),
        e if e.starts_with("escalation.") => ("🚨", "升级处理"),
        _ => ("🔔", "系统通知"),
    }
}

fn str_field<'a>(payload: &'a Value, key: &str) -> &'a str {
    payload.get(key).and_then(|v| v.as_str()).unwrap_or("")
}

fn translate_reason(reason: &str) -> &str {
    match reason {
        "blocked" => "阻塞，需要人工介入",
        "needs-human-review" => "需要人工评审",
        "no-change-needed" => "无需改动",
        other => other,
    }
}

/// The engine renders its notification bodies in English; translate the
/// fixed phrases so the DingTalk message reads in Chinese.
pub fn translate_body(body: &str) -> String {
    let mut lines = Vec::new();
    for line in body.lines() {
        let translated = if let Some(rest) = line.strip_prefix("AgentDeck session completed (agent signaled: ") {
            let reason = rest.trim_end_matches(").").trim_end_matches(')');
            format!("会话结束（agent 报告：{}）", translate_reason(reason))
        } else if line == "AgentDeck session completed." {
            "会话完成。".to_string()
        } else if line == "AgentDeck session completed (re-queuing)." {
            "会话完成（已重新排队）。".to_string()
        } else if line == "AgentDeck session failed." {
            "会话失败。".to_string()
        } else if line == "AgentDeck session started." {
            "会话开始。".to_string()
        } else if let Some(value) = line.strip_prefix("Duration: ") {
            format!("用时：{value}")
        } else if let Some(value) = line.strip_prefix("Turns: ") {
            format!("轮次：{value}")
        } else if line == "Retry: no (not retryable)" {
            "不会重试（不可重试的错误）".to_string()
        } else if let Some(value) = line.strip_prefix("Retry: yes (attempt ") {
            format!("将重试（第 {} 次）", value.trim_end_matches(')'))
        } else if line == "CI fix retries exhausted" {
            "CI 修复次数已用尽".to_string()
        } else if line == "Manual intervention required." {
            "需要人工介入。".to_string()
        } else if let Some(value) = line.strip_prefix("Failing checks: ") {
            format!("失败检查：{value}")
        } else if line.starts_with("Review fix continuation turns exhausted for PR #") {
            line.replace("Review fix continuation turns exhausted for PR #", "PR #")
                .replace(" on branch ", "（分支 ")
                + "）的自动修复次数已用尽。"
        } else {
            line.to_string()
        };
        lines.push(translated);
    }
    lines.join("\n")
}

/// Build the title and the DingTalk markdown body for a webhook payload.
pub fn build_message(payload: &Value, project_name: Option<&str>) -> (String, String) {
    let event = str_field(payload, "event_type");
    let identifier = {
        let id = str_field(payload, "identifier");
        if id.is_empty() { "任务" } else { id }
    };
    let (emoji, label) = event_style(event);
    let title = format!("{emoji} {identifier} · {label}");

    let body = translate_body(str_field(payload, "body"));
    let agent_text = str_field(payload, "agent_text");
    let agent = str_field(payload, "agent");

    let mut text = String::new();
    text.push_str(&format!("### {emoji} {identifier} · {label}\n\n"));
    if !body.is_empty() {
        text.push_str(&body);
        text.push('\n');
    }
    if !agent_text.is_empty() {
        text.push_str("\n> ");
        text.push_str(&agent_text.replace('\n', "\n> "));
        text.push('\n');
    }

    let mut meta: Vec<String> = Vec::new();
    if let Some(name) = project_name {
        meta.push(name.to_string());
    }
    if !agent.is_empty() {
        meta.push(agent.to_string());
    }
    if let Some(attempt) = payload.get("attempt").and_then(|v| v.as_i64()) {
        if attempt > 1 {
            meta.push(format!("第 {attempt} 次尝试"));
        }
    }
    if !event.is_empty() {
        meta.push(format!("`{event}`"));
    }
    if !meta.is_empty() {
        text.push_str(&format!("\n---\n{}", meta.join(" · ")));
    }

    (title, text)
}

fn signed_url(webhook: &str, secret: &str) -> Result<String, String> {
    if secret.trim().is_empty() {
        return Ok(webhook.to_string());
    }
    let timestamp = chrono::Utc::now().timestamp_millis();
    let string_to_sign = format!("{timestamp}\n{secret}");
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|e| format!("钉钉签名密钥无效：{e}"))?;
    mac.update(string_to_sign.as_bytes());
    let sign = STANDARD.encode(mac.finalize().into_bytes());
    let sep = if webhook.contains('?') { '&' } else { '?' };
    Ok(format!(
        "{webhook}{sep}timestamp={timestamp}&sign={}",
        urlencoding::encode(&sign)
    ))
}

pub async fn send(
    client: &reqwest::Client,
    cfg: &DingTalkConfig,
    payload: &Value,
    project_name: Option<&str>,
) -> Result<(), String> {
    if cfg.webhook_url.trim().is_empty() {
        return Err("尚未配置钉钉机器人 Webhook 地址".to_string());
    }
    let (title, text) = build_message(payload, project_name);
    let url = signed_url(cfg.webhook_url.trim(), &cfg.secret)?;

    let at_mobiles: Vec<&str> = cfg
        .at_mobiles
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();

    let body = json!({
        "msgtype": "markdown",
        "markdown": { "title": title, "text": text },
        "at": { "atMobiles": at_mobiles, "isAtAll": false }
    });

    let resp = client
        .post(&url)
        .json(&body)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("发送钉钉消息失败：{e}"))?;

    let status = resp.status();
    let raw = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!("钉钉返回 HTTP {}：{raw}", status.as_u16()));
    }
    let parsed: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    let errcode = parsed.get("errcode").and_then(|v| v.as_i64()).unwrap_or(0);
    if errcode != 0 {
        let errmsg = parsed
            .get("errmsg")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown error");
        return Err(format!("钉钉拒绝消息（errcode {errcode}）：{errmsg}"));
    }
    Ok(())
}

pub fn test_payload(product_name: &str) -> Value {
    json!({
        "notification_id": "test",
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "source": "agentdeck",
        "issue_id": "test",
        "identifier": "DEMO-1",
        "dispatch_id": "",
        "session_id": "",
        "attempt": null,
        "agent": "claude-code",
        "severity": "info",
        "title": "DEMO-1: session.completed",
        "body": format!("这是一条来自 {product_name} 的测试消息。\n如果你在钉钉群里看到了它，说明通知链路已经打通。"),
        "event_type": "session.completed",
        "agent_text": ""
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload() -> Value {
        json!({
            "identifier": "PROJ-42",
            "event_type": "session.stopped",
            "agent": "claude-code",
            "attempt": 2,
            "body": "AgentDeck session completed (agent signaled: blocked).\nDuration: 12m4s\nTurns: 7",
            "agent_text": "Which API should expose delete?"
        })
    }

    #[test]
    fn message_carries_identifier_label_and_agent_text() {
        let (title, text) = build_message(&payload(), Some("billing-api"));
        assert!(title.contains("PROJ-42"));
        assert!(title.contains("需要人工"));
        assert!(text.contains("会话结束"));
        assert!(text.contains("用时：12m4s"));
        assert!(text.contains("> Which API should expose delete?"));
        assert!(text.contains("billing-api"));
        assert!(text.contains("第 2 次尝试"));
    }

    #[test]
    fn unknown_event_still_formats() {
        let (title, text) = build_message(&json!({ "identifier": "X-1", "event_type": "custom" }), None);
        assert!(title.contains("X-1"));
        assert!(text.contains("系统通知"));
    }

    #[test]
    fn empty_secret_leaves_url_untouched() {
        let url = signed_url("https://example.com/robot?access_token=abc", "  ").unwrap();
        assert_eq!(url, "https://example.com/robot?access_token=abc");
    }

    #[test]
    fn secret_appends_timestamp_and_signature() {
        let url = signed_url("https://example.com/robot?access_token=abc", "SEC123").unwrap();
        assert!(url.starts_with("https://example.com/robot?access_token=abc&timestamp="));
        assert!(url.contains("&sign="));
    }

    #[test]
    fn translates_engine_bodies_to_chinese() {
        let body = "AgentDeck session completed (agent signaled: needs-human-review).\nDuration: 7m30s\nTurns: 1";
        let out = translate_body(body);
        assert!(out.contains("需要人工评审"));
        assert!(out.contains("用时：7m30s"));
        assert!(out.contains("轮次：1"));
        assert!(!out.contains("AgentDeck session"));

        let failed = translate_body("AgentDeck session failed.\nDuration: 3s\nRetry: yes (attempt 2)");
        assert!(failed.contains("会话失败"));
        assert!(failed.contains("将重试（第 2 次）"));
    }

    #[test]
    fn event_filter_compares_exact_names() {
        let cfg = DingTalkConfig::default();
        assert!(cfg.events.contains(&"session.completed".to_string()));
        assert!(!cfg.events.contains(&"agent.message".to_string()));
    }
}
