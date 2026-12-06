use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::auth::{validate_endpoint_url, OAuthConfig, OAuthPreset};
use crate::logging::{log_event, redact_secret, sanitize_log_message, LogLevel};

/// Generated RFC 7636 PKCE session secrets held only in RAM during authorization.
#[derive(Debug, Clone)]
pub struct PkceSession {
    pub preset: OAuthPreset,
    pub code_verifier: String,
    pub code_challenge: String,
    pub state: String,
    pub redirect_uri: String,
    pub authorize_url: String,
}

/// Token response returned from OAuth 2.0 authorization code or OpenRouter PKCE exchange.
#[derive(Debug, Clone)]
pub struct OAuthTokenResult {
    pub access_token: String,
    pub refresh_token: Option<String>,
}

/// Create a cryptographically random RFC 7636 PKCE verifier (base64url, 64 chars).
pub fn generate_code_verifier() -> String {
    let mut bytes = [0u8; 48];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Derive the `S256` PKCE code challenge from `code_verifier`.
pub fn code_challenge_s256(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

/// Generate a random CSRF state nonce.
pub fn generate_state() -> String {
    let mut bytes = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Minimal RFC 3986 percent-encoder for query parameters.
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Minimal percent-decoder for OAuth callback query values.
pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Prepare a full PKCE authorization URL from the player's `OAuthConfig`.
pub fn build_pkce_session(cfg: &OAuthConfig) -> Result<PkceSession, String> {
    let auth_url =
        validate_endpoint_url(&cfg.auth_url).map_err(|e| format!("Invalid OAuth Auth URL: {e}"))?;
    let _ = validate_endpoint_url(&cfg.token_url)
        .map_err(|e| format!("Invalid OAuth Token URL: {e}"))?;

    let verifier = generate_code_verifier();
    let challenge = code_challenge_s256(&verifier);
    let state = generate_state();
    let port = if cfg.redirect_port == 0 {
        14555
    } else {
        cfg.redirect_port
    };
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");

    let sep = if auth_url.contains('?') { '&' } else { '?' };
    let authorize_url = match cfg.preset {
        OAuthPreset::OpenRouterPkce => {
            format!(
                "{auth_url}{sep}callback_url={}&code_challenge={}&code_challenge_method=S256",
                percent_encode(&redirect_uri),
                percent_encode(&challenge),
            )
        }
        _ => {
            if cfg.client_id.trim().is_empty() {
                return Err(
                    "Please enter your own OAuth Client ID before starting PKCE login.".to_string(),
                );
            }
            let mut url = format!(
                "{auth_url}{sep}response_type=code&client_id={}&redirect_uri={}&code_challenge={}\
                 &code_challenge_method=S256&state={}",
                percent_encode(cfg.client_id.trim()),
                percent_encode(&redirect_uri),
                percent_encode(&challenge),
                percent_encode(&state),
            );
            if !cfg.scope.trim().is_empty() {
                url.push_str("&scope=");
                url.push_str(&percent_encode(cfg.scope.trim()));
            }
            url
        }
    };

    Ok(PkceSession {
        preset: cfg.preset,
        code_verifier: verifier,
        code_challenge: challenge,
        state,
        redirect_uri,
        authorize_url,
    })
}

/// Extract `code` and strictly enforce CSRF `state` validation when `expected_state` is set.
pub fn parse_callback_code(raw: &str, expected_state: Option<&str>) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("empty callback input".to_string());
    }
    // Raw manually-pasted code (no query string) is only accepted when caller explicitly permits it
    // AND the input is not a bare path or URL (e.g. "/callback" or "http://.../callback").
    if !trimmed.contains('?') && !trimmed.contains('=') {
        if trimmed.starts_with('/') || trimmed.contains("://") {
            return Err("callback URL is missing query parameter ?code=...".to_string());
        }
        if expected_state.is_some() {
            return Err(
                "Please paste the full callback URL (including ?code=...&state=...) for CSRF \
                 verification."
                    .to_string(),
            );
        }
        return Ok(trimmed.to_string());
    }
    let query = trimmed
        .split_once('?')
        .map(|(_, q)| q)
        .unwrap_or(trimmed)
        .split('#')
        .next()
        .unwrap_or("");

    let mut code = None;
    let mut state = None;
    let mut error = None;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            match k {
                "code" => code = Some(percent_decode(v)),
                "state" => state = Some(percent_decode(v)),
                "error" => error = Some(percent_decode(v)),
                _ => {}
            }
        }
    }
    if let Some(err) = error {
        return Err(format!("OAuth provider returned error: {err}"));
    }
    if let Some(expected) = expected_state {
        match state.as_deref() {
            Some(actual) if actual == expected => {}
            Some(_) => return Err("OAuth CSRF state mismatch".to_string()),
            None => return Err("OAuth callback missing mandatory CSRF state".to_string()),
        }
    }
    code.filter(|c| !c.is_empty())
        .ok_or_else(|| "no authorization code found in callback".to_string())
}

/// Open a validated HTTPS (or local loopback HTTP) authorization URL in the default desktop
/// browser (returns false on mobile or on rejected/unsafe URI schemes).
pub fn open_browser_url(url: &str) -> bool {
    if validate_endpoint_url(url).is_err() {
        return false;
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        webbrowser::open(url).is_ok()
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        false
    }
}

/// Bind the OAuth PKCE loopback TCP listener on `127.0.0.1:<port>` before opening the browser,
/// preventing `EADDRINUSE` / `ERR_CONNECTION_REFUSED` startup races.
pub async fn bind_loopback_listener(port: u16) -> Result<TcpListener, String> {
    let addr = format!("127.0.0.1:{port}");
    TcpListener::bind(&addr)
        .await
        .map_err(|e| format!("failed to bind loopback {addr}: {e}"))
}

/// Wait on a pre-bound loopback listener for a valid `GET /callback?code=...` redirect,
/// ignoring browser probes (`/favicon.ico`, `OPTIONS`, invalid/rogue requests) until deadline.
pub async fn await_loopback_code_on(
    listener: TcpListener,
    expected_state: Option<&str>,
    timeout: Duration,
) -> Result<String, String> {
    if let Ok(addr) = listener.local_addr() {
        log_event(
            LogLevel::Info,
            "oauth",
            format!("awaiting OAuth PKCE loopback on {addr}"),
        );
    }

    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return Err("timed out waiting for browser OAuth callback".to_string());
        }
        let remaining = deadline - now;
        let accept_res = tokio::time::timeout(remaining, listener.accept())
            .await
            .map_err(|_| "timed out waiting for browser OAuth callback".to_string())?;
        let (mut stream, _) = accept_res.map_err(|e| format!("loopback accept failed: {e}"))?;

        let read_deadline = tokio::time::Instant::now() + remaining.min(Duration::from_secs(5));
        let mut req_buf = Vec::with_capacity(1024);
        let mut chunk = [0u8; 1024];
        while req_buf.len() < 8192 {
            let left = read_deadline.saturating_duration_since(tokio::time::Instant::now());
            if left.is_zero() {
                break;
            }
            match tokio::time::timeout(left, stream.read(&mut chunk)).await {
                Ok(Ok(0)) => break,
                Ok(Ok(n)) => {
                    req_buf.extend_from_slice(&chunk[..n]);
                    if req_buf.contains(&b'\n') {
                        break;
                    }
                }
                _ => break,
            }
        }
        if req_buf.is_empty() {
            continue;
        }
        let req = String::from_utf8_lossy(&req_buf);
        let mut parts = req.lines().next().unwrap_or("").split_whitespace();
        let method = parts.next().unwrap_or("");
        let request_target = parts.next().unwrap_or("");

        // Ignore unrelated browser probes (such as /favicon.ico or non-GET preflights).
        let path_only = request_target.split('?').next().unwrap_or("");
        if method != "GET" || path_only != "/callback" {
            let not_found =
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(not_found.as_bytes()).await;
            let _ = stream.shutdown().await;
            continue;
        }

        let result = parse_callback_code(request_target, expected_state);
        let (status_line, body) = if result.is_ok() {
            (
                "HTTP/1.1 200 OK",
                "<html><body style='font-family:sans-serif;text-align:center;padding:48px'>\
                 <h2>Lucid Shutter Authorization Complete</h2>\
                 <p>You can close this tab and return to the dream.</p></body></html>",
            )
        } else {
            (
                "HTTP/1.1 400 Bad Request",
                "<html><body style='font-family:sans-serif;text-align:center;padding:48px'>\
                 <h2>Invalid Callback</h2><p>Waiting for valid OAuth redirect...</p></body></html>",
            )
        };
        let response = format!(
            "{status_line}\r\nContent-Type: text/html; charset=utf-8\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(response.as_bytes()).await;
        let _ = stream.shutdown().await;
        if let Ok(code) = result {
            return Ok(code);
        }
    }
}

/// Convenience wrapper binding `127.0.0.1:<port>` and awaiting a valid callback.
pub async fn await_loopback_code(
    port: u16,
    expected_state: Option<&str>,
    timeout: Duration,
) -> Result<String, String> {
    let listener = bind_loopback_listener(port).await?;
    await_loopback_code_on(listener, expected_state, timeout).await
}

#[derive(Deserialize)]
struct OpenRouterKeyResp {
    key: String,
}

#[derive(Deserialize)]
struct StandardTokenResp {
    access_token: Option<String>,
    refresh_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

/// Exchange an authorization code + PKCE verifier for an access token (or OpenRouter API key).
pub async fn exchange_code_for_token(
    client: &reqwest::Client,
    cfg: &OAuthConfig,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<OAuthTokenResult, String> {
    let token_url = validate_endpoint_url(&cfg.token_url)
        .map_err(|e| format!("Invalid OAuth Token URL: {e}"))?;

    if cfg.preset == OAuthPreset::OpenRouterPkce {
        let payload = serde_json::json!({
            "code": code,
            "code_verifier": verifier,
            "code_challenge_method": "S256"
        });
        let resp = client
            .post(&token_url)
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("OpenRouter PKCE exchange request failed: {e}"))?;
        let status = resp.status();
        let text = read_bounded_text(resp, 256 * 1024).await?;
        if !status.is_success() {
            let snippet = sanitize_and_truncate_error(&text, 240);
            return Err(format!("OpenRouter PKCE HTTP {status}: {snippet}"));
        }
        let parsed: OpenRouterKeyResp = serde_json::from_str(&text)
            .map_err(|e| format!("failed to decode OpenRouter key response: {e}"))?;
        log_event(
            LogLevel::Info,
            "oauth",
            format!(
                "OpenRouter PKCE succeeded (token={})",
                redact_secret(&parsed.key)
            ),
        );
        return Ok(OAuthTokenResult {
            access_token: parsed.key,
            refresh_token: None,
        });
    }

    let mut form: Vec<(&str, &str)> = vec![
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("client_id", cfg.client_id.trim()),
        ("code_verifier", verifier),
    ];
    if !cfg.client_secret.trim().is_empty() {
        form.push(("client_secret", cfg.client_secret.trim()));
    }

    let resp = client
        .post(&token_url)
        .header("Accept", "application/json")
        .form(&form)
        .send()
        .await
        .map_err(|e| format!("OAuth token exchange request failed: {e}"))?;

    let status = resp.status();
    let text = read_bounded_text(resp, 256 * 1024).await?;
    let parsed: StandardTokenResp = serde_json::from_str(&text)
        .map_err(|e| format!("OAuth token decode failed (HTTP {status}): {e}"))?;

    if let Some(err) = parsed.error {
        let desc = parsed.error_description.unwrap_or_default();
        return Err(format!("OAuth error {err}: {desc}"));
    }
    if !status.is_success() {
        return Err(format!("OAuth token HTTP {status}"));
    }

    let access_token = parsed
        .access_token
        .filter(|t| !t.is_empty())
        .ok_or_else(|| format!("OAuth token response missing access_token (HTTP {status})"))?;

    log_event(
        LogLevel::Info,
        "oauth",
        format!(
            "OAuth PKCE token acquired (token={})",
            redact_secret(&access_token)
        ),
    );
    Ok(OAuthTokenResult {
        access_token,
        refresh_token: parsed.refresh_token,
    })
}

pub(crate) fn sanitize_and_truncate_error(raw: &str, max_chars: usize) -> String {
    let clean = sanitize_log_message(raw);
    let mut out: String = clean.chars().take(max_chars).collect();
    if clean.chars().count() > max_chars {
        out.push_str("...");
    }
    out
}

pub(crate) async fn read_bounded_text(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Result<String, String> {
    let mut out = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("HTTP read error: {e}"))?
    {
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return Err(format!("HTTP response exceeded {max_bytes} byte limit"));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_matches_rfc7636_vector() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let expected = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert_eq!(code_challenge_s256(verifier), expected);
    }

    #[test]
    fn parses_callback_code_and_rejects_missing_or_mismatched_state() {
        let ok = parse_callback_code("/callback?code=abc%20123&state=xyz", Some("xyz"));
        assert_eq!(ok.unwrap(), "abc 123");

        let bad = parse_callback_code("/callback?code=abc&state=wrong", Some("xyz"));
        assert!(bad.is_err());

        // Security regression test: omitting state when expected_state is set MUST fail!
        let missing = parse_callback_code("/callback?code=abc", Some("xyz"));
        assert!(missing.is_err());

        let direct_when_required = parse_callback_code("raw_code", Some("xyz"));
        assert!(direct_when_required.is_err());

        let direct = parse_callback_code("manual_code_token", None);
        assert_eq!(direct.unwrap(), "manual_code_token");

        // Bare callback path or queryless URL must never be treated as a raw code!
        assert!(parse_callback_code("/callback", None).is_err());
        assert!(parse_callback_code("http://127.0.0.1:14555/callback", None).is_err());
        assert!(!open_browser_url("file:///etc/passwd"));
    }
}
