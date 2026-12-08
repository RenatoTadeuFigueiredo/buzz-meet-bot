//! `buzz-meet`: create Google Meet links in your own Google account.
//!
//! Meant to be called by the Buzz desktop plugin (like the bundled GitHub
//! plugin calls `gh`), and usable by hand. Follows the conventions of Buzz's
//! own CLI: JSON on stdout by default, errors as JSON on stderr
//! (`{"error", "message", "retryable"}`), and exit codes 1 usage, 2 network
//! or upstream, 3 auth, 4 other.

#![cfg_attr(test, allow(clippy::disallowed_methods, clippy::disallowed_macros))]

use std::path::PathBuf;

use buzz_meet::{
    commands,
    google::{self, AccessType, ApiError, MeetClient},
    keystore::{self, KeystoreError, StoredCredentials},
};
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::{json, Value};

/// `type` of the JSON `create` prints, and of the plugin's message-data card.
const MEETING_TYPE: &str = "buzz.meet/v1";

#[derive(Parser)]
#[command(
    name = "buzz-meet",
    version,
    about = "Create Google Meet links in your own Google account, for Buzz channels."
)]
struct Cli {
    /// Output format.
    #[arg(long, value_enum, default_value = "json", global = true)]
    format: OutputFormat,

    #[command(subcommand)]
    command: Command,
}

#[derive(Copy, Clone, Default, PartialEq, Eq, ValueEnum)]
enum OutputFormat {
    #[default]
    Json,
    Text,
}

#[derive(Subcommand)]
enum Command {
    /// Connect your Google account (opens the browser once).
    Auth {
        /// OAuth client JSON downloaded from Google Cloud (Desktop app client).
        #[arg(long, env = "BUZZ_MEET_CLIENT_FILE")]
        client_file: Option<PathBuf>,
        /// OAuth client ID, instead of --client-file.
        #[arg(long, env = "GOOGLE_CLIENT_ID")]
        client_id: Option<String>,
        /// OAuth client secret, instead of --client-file.
        #[arg(long, env = "GOOGLE_CLIENT_SECRET", hide_env_values = true)]
        client_secret: Option<String>,
    },
    /// Create a meeting in the connected account and print its link.
    Create {
        /// Topic to echo back with the link (Meet spaces have no title).
        #[arg(long)]
        topic: Option<String>,
        /// Who can join without knocking.
        #[arg(
            long,
            value_enum,
            env = "MEET_ACCESS_TYPE",
            default_value = "trusted",
            ignore_case = true
        )]
        access: Access,
    },
    /// Show which Google account is connected.
    Status,
    /// Revoke the connection at Google and remove it from the keychain.
    Logout,
}

#[derive(Copy, Clone, ValueEnum)]
enum Access {
    /// Anyone with the link joins without knocking.
    Open,
    /// People in your Google Workspace organisation join without knocking.
    Trusted,
    /// Only invitees join without knocking.
    Restricted,
}

impl From<Access> for AccessType {
    fn from(a: Access) -> Self {
        match a {
            Access::Open => AccessType::Open,
            Access::Trusted => AccessType::Trusted,
            Access::Restricted => AccessType::Restricted,
        }
    }
}

#[derive(Debug, thiserror::Error)]
enum CliError {
    /// Invalid argument or input file.
    #[error("{0}")]
    Usage(String),
    /// No account connected, or Google rejected the stored grant.
    #[error("auth error: {0}")]
    Auth(String),
    /// Could not reach Google, or Google failed transiently.
    #[error("network error: {0}")]
    Network(String),
    /// Google answered with a non-transient error.
    #[error("google error: {0}")]
    Google(String),
    /// The OS keychain is unreachable or its entry is unreadable.
    #[error("{0}")]
    Keychain(#[from] KeystoreError),
    /// Anything else.
    #[error("{0}")]
    Other(String),
}

impl CliError {
    fn category(&self) -> &'static str {
        match self {
            Self::Usage(_) => "user_error",
            Self::Auth(_) => "auth_error",
            Self::Network(_) => "network_error",
            Self::Google(_) => "google_error",
            Self::Keychain(_) => "keychain_error",
            Self::Other(_) => "error",
        }
    }

    fn exit_code(&self) -> i32 {
        match self {
            Self::Usage(_) => 1,
            Self::Network(_) | Self::Google(_) => 2,
            Self::Auth(_) => 3,
            Self::Keychain(_) | Self::Other(_) => 4,
        }
    }

    fn retryable(&self) -> bool {
        matches!(self, Self::Network(_))
    }

    /// Classify an error from the Google layer.
    fn from_google(err: anyhow::Error) -> Self {
        if let Some(api) = err.downcast_ref::<ApiError>() {
            return if api.body.contains("invalid_client") {
                Self::Auth(format!(
                    "Google does not recognise the OAuth client; run `buzz-meet auth --client-file <file>` \
                     with your organisation's Desktop app client ({api})"
                ))
            } else if api.needs_reauth() {
                Self::Auth(format!(
                    "Google no longer accepts this connection; run `buzz-meet auth` again ({api})"
                ))
            } else if api.is_transient() {
                Self::Network(api.to_string())
            } else {
                Self::Google(api.to_string())
            };
        }
        if let Some(e) = err.chain().find_map(|c| c.downcast_ref::<reqwest::Error>()) {
            if e.is_connect() || e.is_timeout() || e.is_request() || e.is_body() {
                return Self::Network(format!("{err:#}"));
            }
        }
        Self::Other(format!("{err:#}"))
    }
}

fn print_error(e: &CliError) {
    let obj = json!({
        "error": e.category(),
        "message": e.to_string(),
        "retryable": e.retryable(),
    });
    eprintln!("{obj}");
}

fn main() {
    buzz_meet::install_crypto_provider();
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) if e.use_stderr() => {
            print_error(&CliError::Usage(e.to_string()));
            std::process::exit(1);
        }
        Err(e) => {
            // --help and --version.
            let _ = e.print();
            return;
        }
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            print_error(&CliError::Other(format!("starting the async runtime: {e}")));
            std::process::exit(4);
        }
    };
    let format = cli.format;
    match runtime.block_on(run(cli.command)) {
        Ok(output) => emit(format, &output),
        Err(e) => {
            print_error(&e);
            std::process::exit(e.exit_code());
        }
    }
}

/// What a command produced: JSON for programs, a line for people.
struct Output {
    json: Value,
    text: String,
}

fn emit(format: OutputFormat, output: &Output) {
    match format {
        OutputFormat::Json => println!("{}", output.json),
        OutputFormat::Text => println!("{}", output.text),
    }
}

async fn run(command: Command) -> Result<Output, CliError> {
    match command {
        Command::Auth {
            client_file,
            client_id,
            client_secret,
        } => auth(client_file, client_id, client_secret).await,
        Command::Create { topic, access } => create(topic, access.into()).await,
        Command::Status => status(),
        Command::Logout => logout().await,
    }
}

async fn auth(
    client_file: Option<PathBuf>,
    client_id: Option<String>,
    client_secret: Option<String>,
) -> Result<Output, CliError> {
    let (client_id, client_secret) = match (client_file, client_id, client_secret) {
        (Some(path), _, _) => read_client_file(&path)?,
        (None, Some(id), Some(secret)) => (id, secret),
        _ => {
            return Err(CliError::Usage(
                "give --client-file (the OAuth client JSON from Google Cloud), \
                 or both --client-id and --client-secret"
                    .into(),
            ))
        }
    };
    let previous = keystore::load()?;
    let scopes = [google::MEET_SCOPE, google::IDENTITY_SCOPES];
    let grant = google::authorize(&client_id, &client_secret, &scopes)
        .await
        .map_err(CliError::from_google)?;
    let creds = StoredCredentials {
        client_id,
        client_secret,
        refresh_token: grant.refresh_token,
        email: grant.email,
    };
    keystore::save(&creds)?;
    // The new grant is saved; the one it replaces would stay valid at Google
    // until it expires, so revoke it. Failure only costs a stale grant.
    if let Some(old) = previous.filter(|old| old.refresh_token != creds.refresh_token) {
        if let Err(e) = google::revoke(&old.refresh_token).await {
            eprintln!(
                "warning: could not revoke the previous Google connection ({e:#}); \
                 remove it at https://myaccount.google.com/permissions"
            );
        }
    }
    let who = creds.email.as_deref().unwrap_or("your Google account");
    Ok(Output {
        json: json!({ "connected": true, "email": creds.email, "store": keystore::location() }),
        text: format!("Connected {who}. Saved in the {}.", keystore::location()),
    })
}

/// Read `client_id` and `client_secret` from a Google OAuth client JSON file
/// (`{"installed": {...}}` for Desktop app clients).
fn read_client_file(path: &std::path::Path) -> Result<(String, String), CliError> {
    // The Buzz plugin starts buzz-meet without a shell, so nothing expands `~`.
    let path = expand_home(path, std::env::var_os("HOME").map(PathBuf::from));
    let text = std::fs::read_to_string(&path)
        .map_err(|e| CliError::Usage(format!("reading {}: {e}", path.display())))?;
    parse_client_json(&text).map_err(|msg| CliError::Usage(format!("{}: {msg}", path.display())))
}

/// `~` or `~/…` becomes the home directory; any other path is left alone.
fn expand_home(path: &std::path::Path, home: Option<PathBuf>) -> PathBuf {
    let Some(home) = home else {
        return path.to_path_buf();
    };
    match path.strip_prefix("~") {
        Ok(rest) => home.join(rest),
        Err(_) => path.to_path_buf(),
    }
}

fn parse_client_json(text: &str) -> Result<(String, String), String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("not JSON ({e})"))?;
    let client = value.get("installed").ok_or_else(|| {
        "not a Desktop app OAuth client (no \"installed\" key); create one of type Desktop app"
            .to_string()
    })?;
    let field = |name: &str| {
        client
            .get(name)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| format!("missing {name}"))
    };
    Ok((field("client_id")?, field("client_secret")?))
}

async fn create(topic: Option<String>, access: AccessType) -> Result<Output, CliError> {
    let creds = keystore::load()?.ok_or_else(not_connected)?;
    let topic = topic.as_deref().and_then(commands::clean_topic);
    let mut meet = MeetClient::new(creds.google(), access).map_err(CliError::from_google)?;
    let uri = meet.create_meeting().await.map_err(CliError::from_google)?;
    Ok(Output {
        json: json!({
            "type": MEETING_TYPE,
            "provider": "google-meet",
            "meetingUri": uri,
            "topic": topic,
            "accessType": access.as_api(),
            "owner": creds.email,
        }),
        text: uri,
    })
}

fn status() -> Result<Output, CliError> {
    let creds = keystore::load()?;
    let email = creds.as_ref().and_then(|c| c.email.clone());
    let text = match (&creds, &email) {
        (None, _) => "Not connected. Run `buzz-meet auth`.".to_string(),
        (Some(_), Some(email)) => format!("Connected as {email}."),
        (Some(_), None) => "Connected.".to_string(),
    };
    Ok(Output {
        json: json!({ "connected": creds.is_some(), "email": email, "store": keystore::location() }),
        text,
    })
}

async fn logout() -> Result<Output, CliError> {
    let Some(creds) = keystore::load()? else {
        return Ok(Output {
            json: json!({ "connected": false, "revoked": false }),
            text: "Not connected.".into(),
        });
    };
    // Revoke first, but always remove the local copy: a person logging out
    // must not be left with a token they believe is gone.
    let revoked = google::revoke(&creds.refresh_token).await;
    keystore::delete()?;
    match revoked {
        Ok(()) => Ok(Output {
            json: json!({ "connected": false, "revoked": true }),
            text: "Disconnected and revoked at Google.".into(),
        }),
        Err(e) => {
            eprintln!(
                "warning: removed from the keychain, but revoking at Google failed ({e:#}); \
                 remove access at https://myaccount.google.com/permissions"
            );
            Ok(Output {
                json: json!({ "connected": false, "revoked": false }),
                text: "Disconnected locally; revoke at myaccount.google.com/permissions.".into(),
            })
        }
    }
}

fn not_connected() -> CliError {
    CliError::Auth("no Google account connected; run `buzz-meet auth`".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tilde_paths_expand_to_home() {
        let home = Some(PathBuf::from("/Users/ana"));
        assert_eq!(
            expand_home(std::path::Path::new("~/Downloads/c.json"), home.clone()),
            PathBuf::from("/Users/ana/Downloads/c.json")
        );
        assert_eq!(
            expand_home(std::path::Path::new("~"), home.clone()),
            PathBuf::from("/Users/ana")
        );
        assert_eq!(
            expand_home(std::path::Path::new("/tmp/~x.json"), home.clone()),
            PathBuf::from("/tmp/~x.json")
        );
        // `~bob/…` (another user's home) is not supported: left as is.
        assert_eq!(
            expand_home(std::path::Path::new("~bob/c.json"), home),
            PathBuf::from("~bob/c.json")
        );
        assert_eq!(
            expand_home(std::path::Path::new("~/c.json"), None),
            PathBuf::from("~/c.json")
        );
    }

    #[test]
    fn desktop_client_file_is_parsed() {
        let text = r#"{"installed":{"client_id":"123.apps.googleusercontent.com","client_secret":"s","redirect_uris":["http://localhost"]}}"#;
        assert_eq!(
            parse_client_json(text).unwrap(),
            ("123.apps.googleusercontent.com".into(), "s".into())
        );
    }

    #[test]
    fn web_client_file_is_rejected_with_a_hint() {
        let err =
            parse_client_json(r#"{"web":{"client_id":"x","client_secret":"y"}}"#).unwrap_err();
        assert!(err.contains("Desktop app"), "{err}");
        assert!(parse_client_json(r#"{"installed":{"client_id":"x"}}"#).is_err());
    }

    #[test]
    fn reauth_and_transient_google_errors_are_classified() {
        let api = |status, body: &str| {
            anyhow::Error::new(ApiError {
                endpoint: "Google token endpoint",
                status,
                body: body.into(),
            })
        };
        let e = CliError::from_google(api(400, r#"{"error":"invalid_grant"}"#));
        assert_eq!((e.category(), e.exit_code()), ("auth_error", 3));
        let e = CliError::from_google(api(503, "unavailable"));
        assert!(e.retryable());
        assert_eq!(e.exit_code(), 2);
        let e = CliError::from_google(api(403, "PERMISSION_DENIED"));
        assert_eq!((e.category(), e.retryable()), ("google_error", false));
    }

    #[test]
    fn cli_parses_like_the_plugin_calls_it() {
        let cli = Cli::try_parse_from([
            "buzz-meet",
            "create",
            "--topic",
            "Sprint review",
            "--access",
            "OPEN",
        ])
        .unwrap();
        assert!(cli.format == OutputFormat::Json);
        assert!(matches!(
            cli.command,
            Command::Create {
                access: Access::Open,
                ..
            }
        ));
        assert!(Cli::try_parse_from(["buzz-meet", "status", "--format", "text"]).is_ok());
    }
}
