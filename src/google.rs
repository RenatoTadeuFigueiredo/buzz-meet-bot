//! Google OAuth (refresh-token flow) and Google Meet REST API calls.

use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const MEET_SPACES_URL: &str = "https://meet.googleapis.com/v2/spaces";
/// Smallest scope that can create Meet spaces.
pub const MEET_SCOPE: &str = "https://www.googleapis.com/auth/meetings.space.created";

/// Who can join without knocking. See the Meet REST API `SpaceConfig.AccessType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessType {
    /// Anyone with the link joins without knocking.
    Open,
    /// People in the Workspace organization (and invitees) join without knocking.
    Trusted,
    /// Only invitees join without knocking.
    Restricted,
}

impl AccessType {
    pub fn parse(s: &str) -> Result<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "OPEN" => Ok(Self::Open),
            "TRUSTED" => Ok(Self::Trusted),
            "RESTRICTED" => Ok(Self::Restricted),
            other => bail!("MEET_ACCESS_TYPE must be OPEN, TRUSTED or RESTRICTED, got {other:?}"),
        }
    }

    fn as_api(self) -> &'static str {
        match self {
            Self::Open => "OPEN",
            Self::Trusted => "TRUSTED",
            Self::Restricted => "RESTRICTED",
        }
    }
}

#[derive(Debug, Clone)]
pub struct GoogleCredentials {
    pub client_id: String,
    pub client_secret: String,
    pub refresh_token: String,
}

/// Creates Meet spaces, refreshing the OAuth access token when needed.
pub struct MeetClient {
    http: reqwest::Client,
    creds: GoogleCredentials,
    access_type: AccessType,
    cached_token: Option<(String, Instant)>,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    expires_in: Option<u64>,
    #[serde(default)]
    refresh_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Space {
    meeting_uri: String,
}

impl MeetClient {
    pub fn new(creds: GoogleCredentials, access_type: AccessType) -> Result<Self> {
        Ok(Self {
            http: http_client()?,
            creds,
            access_type,
            cached_token: None,
        })
    }

    /// Create a new Meet space and return its `meetingUri`.
    pub async fn create_meeting(&mut self) -> Result<String> {
        let token = self.access_token().await?;
        let body = serde_json::json!({ "config": { "accessType": self.access_type.as_api() } });
        let resp = self
            .http
            .post(MEET_SPACES_URL)
            .bearer_auth(&token)
            .json(&body)
            .send()
            .await
            .context("calling Meet API spaces.create")?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            if status.as_u16() == 401 {
                self.cached_token = None;
            }
            bail!(
                "Meet API spaces.create returned {status}: {}",
                truncate(&text, 500)
            );
        }
        let space: Space = resp.json().await.context("parsing Meet space")?;
        if !space.meeting_uri.starts_with("https://meet.google.com/") {
            bail!("unexpected meetingUri: {}", space.meeting_uri);
        }
        Ok(space.meeting_uri)
    }

    async fn access_token(&mut self) -> Result<String> {
        if let Some((token, expires)) = &self.cached_token {
            if Instant::now() + Duration::from_secs(60) < *expires {
                return Ok(token.clone());
            }
        }
        let form = form_body(&[
            ("grant_type", "refresh_token"),
            ("client_id", &self.creds.client_id),
            ("client_secret", &self.creds.client_secret),
            ("refresh_token", &self.creds.refresh_token),
        ]);
        let tok = post_token(&self.http, form).await?;
        let ttl = Duration::from_secs(tok.expires_in.unwrap_or(3600));
        self.cached_token = Some((tok.access_token.clone(), Instant::now() + ttl));
        Ok(tok.access_token)
    }
}

/// One-time helper: run the OAuth consent flow in a browser and print a refresh token.
///
/// Uses the loopback redirect (127.0.0.1) with PKCE, as Google recommends for
/// desktop OAuth clients.
pub async fn interactive_auth(client_id: &str, client_secret: &str) -> Result<()> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/");

    let verifier = random_token();
    let challenge = pkce_challenge(&verifier);
    let state = random_token();

    let mut auth_url = url::Url::parse(AUTH_URL)?;
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", MEET_SCOPE)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state);

    eprintln!("Open this URL and sign in with the Google account that will own the meetings:\n\n{auth_url}\n");
    open_in_browser(auth_url.as_str());

    let (mut socket, _) = listener.accept().await?;
    let mut buf = vec![0u8; 8192];
    let n = socket.read(&mut buf).await?;
    let request = String::from_utf8_lossy(&buf[..n]);
    let path = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .ok_or_else(|| anyhow!("malformed redirect request"))?;
    let callback = url::Url::parse(&format!("http://127.0.0.1{path}"))?;
    let param = |key: &str| {
        callback
            .query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
    };

    let page = "<html><body><h3>buzz-meet-bot: authorization received. You can close this tab.</h3></body></html>";
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );
    socket.write_all(response.as_bytes()).await?;
    socket.shutdown().await.ok();

    if let Some(err) = param("error") {
        bail!("Google returned an error: {err}");
    }
    if param("state").as_deref() != Some(state.as_str()) {
        bail!("OAuth state mismatch; aborting");
    }
    let code = param("code").ok_or_else(|| anyhow!("redirect had no authorization code"))?;

    let form = form_body(&[
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("redirect_uri", &redirect_uri),
        ("client_id", client_id),
        ("client_secret", client_secret),
        ("code_verifier", &verifier),
    ]);
    let tok = post_token(&http_client()?, form).await?;
    let refresh = tok
        .refresh_token
        .ok_or_else(|| anyhow!("Google returned no refresh_token; remove the app's access at myaccount.google.com/permissions and retry"))?;

    println!("GOOGLE_REFRESH_TOKEN={refresh}");
    eprintln!(
        "\nStore this value as a secret (for example in the bot's .env file). Do not commit it."
    );
    Ok(())
}

async fn post_token(http: &reqwest::Client, form: String) -> Result<TokenResponse> {
    let resp = http
        .post(TOKEN_URL)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form)
        .send()
        .await
        .context("calling Google token endpoint")?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        bail!(
            "Google token endpoint returned {status}: {}",
            truncate(&text, 500)
        );
    }
    resp.json().await.context("parsing Google token response")
}

fn http_client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(concat!("buzz-meet-bot/", env!("CARGO_PKG_VERSION")))
        .build()?)
}

fn form_body(pairs: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs)
        .finish()
}

/// 64 random hex characters, valid as a PKCE verifier (RFC 7636) and as OAuth state.
fn random_token() -> String {
    nostr::Keys::generate().secret_key().to_secret_hex()
}

fn pkce_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

fn open_in_browser(url: &str) {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(opener).arg(url).spawn();
}

fn truncate(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_matches_rfc7636_example() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn random_token_is_a_valid_pkce_verifier() {
        let t = random_token();
        assert_eq!(t.len(), 64);
        assert!(t.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(t, random_token());
    }

    #[test]
    fn access_type_parsing() {
        assert_eq!(AccessType::parse("trusted").unwrap(), AccessType::Trusted);
        assert_eq!(AccessType::parse(" OPEN ").unwrap(), AccessType::Open);
        assert!(AccessType::parse("public").is_err());
    }

    #[test]
    fn form_body_encodes() {
        assert_eq!(form_body(&[("a", "b c"), ("d", "e&f")]), "a=b+c&d=e%26f");
    }
}
