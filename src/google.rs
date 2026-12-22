//! Google OAuth (refresh-token flow) and Google Meet REST API calls.

use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const REVOKE_URL: &str = "https://oauth2.googleapis.com/revoke";
const MEET_SPACES_URL: &str = "https://meet.googleapis.com/v2/spaces";
/// The `endpoint` of an [`ApiError`] from creating a space.
pub const SPACES_CREATE: &str = "Meet API spaces.create";
/// Smallest scope that can create Meet spaces.
pub const MEET_SCOPE: &str = "https://www.googleapis.com/auth/meetings.space.created";
/// Lets the CLI show which account is connected (`openid email`).
pub const IDENTITY_SCOPES: &str = "openid email";

/// A non-2xx answer from a Google endpoint.
#[derive(Debug, thiserror::Error)]
#[error("{endpoint} returned {status}: {body}")]
pub struct ApiError {
    /// Which call failed, for messages.
    pub endpoint: &'static str,
    /// HTTP status code.
    pub status: u16,
    /// Response body, truncated.
    pub body: String,
}

impl ApiError {
    /// The stored refresh token was revoked or expired: the person must sign in again.
    pub fn needs_reauth(&self) -> bool {
        self.status == 401 || (self.status == 400 && self.body.contains("invalid_grant"))
    }

    /// Google is overloaded or failing; a later retry may succeed.
    pub fn is_transient(&self) -> bool {
        self.status == 429 || self.status >= 500
    }
}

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
    /// Parse `OPEN`, `TRUSTED` or `RESTRICTED`, case-insensitive.
    pub fn parse(s: &str) -> Result<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "OPEN" => Ok(Self::Open),
            "TRUSTED" => Ok(Self::Trusted),
            "RESTRICTED" => Ok(Self::Restricted),
            other => bail!("MEET_ACCESS_TYPE must be OPEN, TRUSTED or RESTRICTED, got {other:?}"),
        }
    }

    /// The value the Meet REST API expects.
    pub fn as_api(self) -> &'static str {
        match self {
            Self::Open => "OPEN",
            Self::Trusted => "TRUSTED",
            Self::Restricted => "RESTRICTED",
        }
    }
}

/// Which of Meet's automatic artifacts a new space asks for. See the Meet
/// REST API `SpaceConfig.ArtifactConfig`. Each one is sent as `ON` or `OFF`,
/// so one that is off also overrides an organisation default that is on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Artifacts {
    /// Transcript, saved as a document in the owner's Drive.
    pub transcription: bool,
    /// Notes written by Gemini.
    pub smart_notes: bool,
    /// Video recording.
    pub recording: bool,
}

impl Artifacts {
    /// Whether anything is turned on.
    pub fn any(self) -> bool {
        self.transcription || self.smart_notes || self.recording
    }
}

/// The body of `spaces.create`. With `None` it says nothing about artifacts,
/// which leaves the account's own defaults in charge.
fn space_body(access: AccessType, artifacts: Option<Artifacts>) -> serde_json::Value {
    let mut config = serde_json::json!({ "accessType": access.as_api() });
    if let Some(artifacts) = artifacts {
        let state = |on: bool| if on { "ON" } else { "OFF" };
        config["artifactConfig"] = serde_json::json!({
            "transcriptionConfig": {
                "autoTranscriptionGeneration": state(artifacts.transcription),
            },
            "smartNotesConfig": {
                "autoSmartNotesGeneration": state(artifacts.smart_notes),
            },
            "recordingConfig": {
                "autoRecordingGeneration": state(artifacts.recording),
            },
        });
    }
    serde_json::json!({ "config": config })
}

/// OAuth client and refresh token for one Google account.
#[derive(Debug, Clone)]
pub struct GoogleCredentials {
    /// OAuth client ID.
    pub client_id: String,
    /// OAuth client secret.
    pub client_secret: String,
    /// Refresh token for the account that owns the meetings.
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
    #[serde(default)]
    id_token: Option<String>,
}

/// Result of a successful consent flow.
#[derive(Debug, Clone)]
pub struct Authorization {
    /// Long-lived refresh token.
    pub refresh_token: String,
    /// The signed-in account's email, when `openid email` was requested.
    pub email: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Space {
    meeting_uri: String,
}

impl MeetClient {
    /// A client that creates spaces with the given access type.
    pub fn new(creds: GoogleCredentials, access_type: AccessType) -> Result<Self> {
        Ok(Self {
            http: http_client()?,
            creds,
            access_type,
            cached_token: None,
        })
    }

    /// Create a new Meet space and return its `meetingUri`. Artifacts follow
    /// the account's own defaults.
    pub async fn create_meeting(&mut self) -> Result<String> {
        self.create_space(None).await
    }

    /// Create a new Meet space with each automatic artifact set on or off.
    pub async fn create_meeting_with(&mut self, artifacts: Artifacts) -> Result<String> {
        self.create_space(Some(artifacts)).await
    }

    async fn create_space(&mut self, artifacts: Option<Artifacts>) -> Result<String> {
        let token = self.access_token().await?;
        let body = space_body(self.access_type, artifacts);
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
            return Err(ApiError {
                endpoint: SPACES_CREATE,
                status: status.as_u16(),
                body: truncate(&text, 500),
            }
            .into());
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

/// One-time helper for the bot: run the consent flow and print a refresh token.
pub async fn interactive_auth(client_id: &str, client_secret: &str) -> Result<()> {
    eprintln!("Sign in with the Google account that will own the meetings.");
    let auth = authorize(client_id, client_secret, &[MEET_SCOPE]).await?;
    println!("GOOGLE_REFRESH_TOKEN={}", auth.refresh_token);
    eprintln!(
        "\nStore this value as a secret (for example in the bot's .env file). Do not commit it."
    );
    Ok(())
}

/// Run the OAuth consent flow in the browser and return the refresh token.
///
/// Uses the loopback redirect (127.0.0.1) with PKCE, as Google recommends for
/// desktop OAuth clients.
pub async fn authorize(
    client_id: &str,
    client_secret: &str,
    scopes: &[&str],
) -> Result<Authorization> {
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
        .append_pair("scope", &scopes.join(" "))
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state);

    eprintln!("Opening your browser. If it does not open, visit:\n\n{auth_url}\n");
    // Explorer, which opens the browser on Windows, cuts a URL at about 260
    // characters. It gets a short one here that redirects to Google.
    let start = Start {
        path: format!("/{}", random_token()),
        auth_url: auth_url.to_string(),
    };
    if cfg!(windows) {
        open_in_browser(&format!("http://127.0.0.1:{port}{}", start.path));
    } else {
        open_in_browser(auth_url.as_str());
    }

    let (code, socket) = tokio::time::timeout(
        Duration::from_secs(300),
        wait_for_code(&listener, &state, &start),
    )
    .await
    .map_err(|_| anyhow!("timed out after 5 minutes waiting for the browser sign-in"))??;
    drop(socket);

    let form = form_body(&[
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("redirect_uri", &redirect_uri),
        ("client_id", client_id),
        ("client_secret", client_secret),
        ("code_verifier", &verifier),
    ]);
    let tok = post_token(&http_client()?, form).await?;
    let refresh_token = tok
        .refresh_token
        .ok_or_else(|| anyhow!("Google returned no refresh_token; remove the app's access at myaccount.google.com/permissions and retry"))?;
    let email = tok.id_token.as_deref().and_then(email_from_id_token);
    Ok(Authorization {
        refresh_token,
        email,
    })
}

/// A local address that sends the browser on to Google's sign-in page.
struct Start {
    path: String,
    auth_url: String,
}

/// Accept redirects until one carries our `state`; ignore stray requests (favicon etc.).
async fn wait_for_code(
    listener: &tokio::net::TcpListener,
    state: &str,
    start: &Start,
) -> Result<(String, tokio::net::TcpStream)> {
    loop {
        let (mut socket, _) = listener.accept().await?;
        let mut buf = vec![0u8; 8192];
        // Browsers open spare connections and send nothing on them. One of those
        // must not keep the real request waiting.
        let read = tokio::time::timeout(Duration::from_secs(2), socket.read(&mut buf));
        let Ok(Ok(n)) = read.await else {
            continue;
        };
        let request = String::from_utf8_lossy(&buf[..n]);
        let Some(path) = request
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
        else {
            continue;
        };
        if path == start.path {
            let response = format!(
                "HTTP/1.1 302 Found\r\nLocation: {}\r\nCache-Control: no-store\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                start.auth_url
            );
            let _ = socket.write_all(response.as_bytes()).await;
            let _ = socket.shutdown().await;
            continue;
        }
        let callback = url::Url::parse(&format!("http://127.0.0.1{path}"))?;
        let param = |key: &str| {
            callback
                .query_pairs()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.into_owned())
        };
        if param("state").is_none() && param("error").is_none() {
            respond(&mut socket, 404, "Not found").await;
            continue;
        }
        if let Some(err) = param("error") {
            respond(
                &mut socket,
                200,
                "Sign-in was cancelled. You can close this tab.",
            )
            .await;
            bail!("Google returned an error: {err}");
        }
        if param("state").as_deref() != Some(state) {
            respond(
                &mut socket,
                400,
                "State mismatch. Start again from the terminal.",
            )
            .await;
            bail!("OAuth state mismatch; aborting");
        }
        let code = param("code").ok_or_else(|| anyhow!("redirect had no authorization code"))?;
        respond(
            &mut socket,
            200,
            "buzz-meet: Google account connected. You can close this tab.",
        )
        .await;
        return Ok((code, socket));
    }
}

async fn respond(socket: &mut tokio::net::TcpStream, status: u16, message: &str) {
    let page = format!("<html><body><h3>{message}</h3></body></html>");
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        _ => "Not Found",
    };
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );
    let _ = socket.write_all(response.as_bytes()).await;
    let _ = socket.shutdown().await;
}

/// Revoke a refresh token at Google. Succeeds if the token is already invalid.
pub async fn revoke(refresh_token: &str) -> Result<()> {
    let resp = http_client()?
        .post(REVOKE_URL)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form_body(&[("token", refresh_token)]))
        .send()
        .await
        .context("calling Google revoke endpoint")?;
    let status = resp.status();
    if status.is_success() || status.as_u16() == 400 {
        return Ok(());
    }
    bail!("Google revoke endpoint returned {status}")
}

/// Read the `email` claim from an ID token received directly from Google's
/// token endpoint over TLS (OpenID Connect allows skipping signature checks
/// in that case). Used for display only, never for authorization.
fn email_from_id_token(id_token: &str) -> Option<String> {
    let payload = id_token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .ok()?;
    let claims: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    claims.get("email")?.as_str().map(str::to_owned)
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
        return Err(ApiError {
            endpoint: "Google token endpoint",
            status: status.as_u16(),
            body: truncate(&text, 500),
        }
        .into());
    }
    resp.json().await.context("parsing Google token response")
}

fn http_client() -> Result<reqwest::Client> {
    Ok(buzz_core::http::client_builder()
        .timeout(Duration::from_secs(15))
        .user_agent(concat!("buzz-meet/", env!("CARGO_PKG_VERSION")))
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

#[cfg(not(windows))]
fn open_in_browser(url: &str) {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(opener).arg(url).spawn();
}

/// Explorer opens the browser, so it is not a descendant of `buzz-meet`. Buzz
/// ends every descendant once `buzz-meet` exits, which would close a browser
/// that was not already running.
#[cfg(windows)]
fn open_in_browser(url: &str) {
    use std::os::windows::process::CommandExt;
    // Explorer splits an unquoted argument at `=` and `,`. The URL is
    // percent-encoded, so it has no quotes of its own.
    let _ = std::process::Command::new("explorer.exe")
        .raw_arg(format!("\"{url}\""))
        .spawn();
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
    fn body_without_artifacts_does_not_mention_them() {
        assert_eq!(
            space_body(AccessType::Trusted, None),
            serde_json::json!({ "config": { "accessType": "TRUSTED" } })
        );
    }

    #[test]
    fn body_sets_every_artifact_on_or_off() {
        let artifacts = Artifacts {
            transcription: true,
            smart_notes: true,
            recording: false,
        };
        assert_eq!(
            space_body(AccessType::Open, Some(artifacts)),
            serde_json::json!({ "config": {
                "accessType": "OPEN",
                "artifactConfig": {
                    "transcriptionConfig": { "autoTranscriptionGeneration": "ON" },
                    "smartNotesConfig": { "autoSmartNotesGeneration": "ON" },
                    "recordingConfig": { "autoRecordingGeneration": "OFF" },
                },
            } })
        );
        assert!(artifacts.any());
        assert!(!Artifacts::default().any());
    }

    #[test]
    fn access_type_parsing() {
        assert_eq!(AccessType::parse("trusted").unwrap(), AccessType::Trusted);
        assert_eq!(AccessType::parse(" OPEN ").unwrap(), AccessType::Open);
        assert!(AccessType::parse("public").is_err());
    }

    #[test]
    fn email_is_read_from_id_token_payload() {
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(br#"{"iss":"https://accounts.google.com","email":"ana@example.com"}"#);
        let token = format!("eyJhbGciOiJSUzI1NiJ9.{payload}.sig");
        assert_eq!(
            email_from_id_token(&token).as_deref(),
            Some("ana@example.com")
        );
        assert_eq!(email_from_id_token("not-a-jwt"), None);
    }

    #[test]
    fn form_body_encodes() {
        assert_eq!(form_body(&[("a", "b c"), ("d", "e&f")]), "a=b+c&d=e%26f");
    }

    #[tokio::test]
    async fn short_address_redirects_to_google_and_a_silent_connection_does_not_block() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let start = Start {
            path: "/abc".into(),
            auth_url: format!("https://accounts.google.com/auth?x={}", "y".repeat(500)),
        };
        let expected = format!("Location: {}\r\n", start.auth_url);
        let waiting =
            tokio::spawn(async move { wait_for_code(&listener, "st", &start).await.unwrap().0 });

        let silent = tokio::net::TcpStream::connect(address).await.unwrap();
        let get = |path: &'static str| async move {
            let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
            let request = format!("GET {path} HTTP/1.1\r\n\r\n");
            socket.write_all(request.as_bytes()).await.unwrap();
            let mut answer = String::new();
            socket.read_to_string(&mut answer).await.unwrap();
            answer
        };
        let answer = get("/abc").await;
        assert!(answer.starts_with("HTTP/1.1 302") && answer.contains(&expected));
        assert!(get("/favicon.ico").await.starts_with("HTTP/1.1 404"));
        assert!(get("/?state=st&code=the-code").await.contains("connected"));
        assert_eq!(waiting.await.unwrap(), "the-code");
        drop(silent);
    }
}
