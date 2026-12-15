use serde_json::Value;
use std::time::Duration;

pub async fn get_json(
    client: &reqwest::Client,
    port: u16,
    path: &str,
) -> Result<Value, String> {
    let url = format!("http://127.0.0.1:{port}{path}");
    let resp = client
        .get(&url)
        .timeout(Duration::from_secs(3))
        .send()
        .await
        .map_err(|e| format!("无法连接引擎（{url}）：{e}"))?;
    let status = resp.status();
    let body = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "引擎返回 HTTP {}：{}",
            status.as_u16(),
            body.chars().take(300).collect::<String>()
        ));
    }
    serde_json::from_str(&body).map_err(|e| format!("解析响应失败：{e}"))
}

pub async fn state(client: &reqwest::Client, port: u16) -> Result<Value, String> {
    get_json(client, port, "/api/v1/state").await
}

pub async fn runs(client: &reqwest::Client, port: u16, limit: u32) -> Result<Value, String> {
    get_json(client, port, &format!("/api/v1/runs?limit={limit}")).await
}

pub async fn health(client: &reqwest::Client, port: u16) -> bool {
    let url = format!("http://127.0.0.1:{port}/livez");
    matches!(
        client
            .get(&url)
            .timeout(Duration::from_millis(600))
            .send()
            .await,
        Ok(resp) if resp.status().is_success()
    )
}

/// The agent session of the issue's newest recorded run, when the engine is up.
pub async fn latest_session(
    client: &reqwest::Client,
    port: u16,
    identifier: &str,
) -> Option<String> {
    let path = format!(
        "/api/v1/runs?issue={}&limit=10",
        urlencoding::encode(identifier)
    );
    let value = get_json(client, port, &path).await.ok()?;
    value
        .get("runs")?
        .as_array()?
        .iter()
        .find_map(|run| {
            run.get("session_id")
                .and_then(|value| value.as_str())
                .filter(|id| !id.is_empty())
                .map(str::to_string)
        })
}
