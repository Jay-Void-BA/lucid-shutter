use std::time::Duration;

use serde::Deserialize;

use crate::auth::OAuthConfig;
use crate::logging::{log_event, redact_secret, LogLevel};

/// RFC 8628 Device Authorization prompt shown to the player across Desktop & Mobile.
#[derive(Debug, Clone, Deserialize)]
pub struct DeviceCodePrompt {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    #[serde(default = "default_expires")]
    pub expires_in: u64,
    #[serde(default = "default_interval")]
    pub interval: u64,
}

fn default_expires() -> u64 {
    600
}

fn default_interval() -> u64 {
    5
}

#[derive(Deserialize)]
struct DevicePollResponse {
    access_token: Option<String>,
    refresh_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

/// Request a Device Authorization code pair (ideal for GitHub Models across all 5 platforms).
pub async fn start_device_flow(
    client: &reqwest::Client,
    cfg: &OAuthConfig,
) -> Result<DeviceCodePrompt, String> {
    if cfg.client_id.trim().is_empty() {
        return Err("Please enter your own OAuth Client ID for Device Flow login.".to_string());
    }
    if cfg.device_code_url.trim().is_empty() {
        return Err("Device code endpoint URL is empty.".to_string());
    }

    let mut form = vec![("client_id", cfg.client_id.trim())];
    if !cfg.scope.trim().is_empty() {
        form.push(("scope", cfg.scope.trim()));
    }

    let resp = client
        .post(cfg.device_code_url.trim())
        .header("Accept", "application/json")
        .form(&form)
        .send()
        .await
        .map_err(|e| format!("device authorization request failed: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("device flow HTTP {status}: {body}"));
    }

    let prompt: DeviceCodePrompt = resp
        .json()
        .await
        .map_err(|e| format!("failed to parse device code response: {e}"))?;
    log_event(
        LogLevel::Info,
        "oauth",
        format!(
            "device flow initiated: open {} and enter code {}",
            prompt.verification_uri, prompt.user_code
        ),
    );
    Ok(prompt)
}

/// Poll the OAuth token endpoint until the user approves the device code or it expires.
pub async fn poll_device_token(
    client: &reqwest::Client,
    cfg: &OAuthConfig,
    prompt: &DeviceCodePrompt,
) -> Result<(String, Option<String>), String> {
    let mut interval_secs = prompt.interval.max(3);
    let max_polls = (prompt.expires_in / interval_secs).clamp(5, 90);

    for _ in 0..max_polls {
        tokio::time::sleep(Duration::from_secs(interval_secs)).await;

        let form = [
            ("client_id", cfg.client_id.trim()),
            ("device_code", prompt.device_code.as_str()),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ];
        let resp = client
            .post(cfg.token_url.trim())
            .header("Accept", "application/json")
            .form(&form)
            .send()
            .await
            .map_err(|e| format!("device token poll failed: {e}"))?;

        let parsed: DevicePollResponse = resp
            .json()
            .await
            .map_err(|e| format!("failed to decode device token response: {e}"))?;

        if let Some(token) = parsed.access_token.filter(|t| !t.is_empty()) {
            log_event(
                LogLevel::Info,
                "oauth",
                format!("device flow authorized (token={})", redact_secret(&token)),
            );
            return Ok((token, parsed.refresh_token));
        }

        match parsed.error.as_deref() {
            Some("authorization_pending") => continue,
            Some("slow_down") => {
                interval_secs += 5;
                continue;
            }
            Some(err) => {
                let desc = parsed.error_description.unwrap_or_default();
                return Err(format!("device flow failed ({err}): {desc}"));
            }
            None => return Err("unexpected empty device poll response".to_string()),
        }
    }

    Err("device authorization timed out before user approval".to_string())
}
