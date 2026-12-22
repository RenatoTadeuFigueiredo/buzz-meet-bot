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
    google::{self, AccessType, ApiError, Artifacts, MeetClient},
    keystore::{self, KeystoreError, StoredCredentials},
    settings::{self as saved_settings, Settings},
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
        /// Start a transcript automatically, for this meeting: --transcribe
        /// or --transcribe=off. Without it, your saved setting decides.
        #[arg(long, value_enum, num_args = 0..=1, require_equals = true, default_missing_value = "on", ignore_case = true)]
        transcribe: Option<Switch>,
        /// Have Gemini take notes automatically: --notes or --notes=off.
        #[arg(long, value_enum, num_args = 0..=1, require_equals = true, default_missing_value = "on", ignore_case = true)]
        notes: Option<Switch>,
        /// Start a video recording automatically: --record or --record=off.
        #[arg(long, value_enum, num_args = 0..=1, require_equals = true, default_missing_value = "on", ignore_case = true)]
        record: Option<Switch>,
    },
    /// Show, or change, what your meetings start automatically.
    Settings {
        /// Transcript: on or off.
        #[arg(long, value_enum, ignore_case = true)]
        transcribe: Option<Switch>,
        /// Notes by Gemini: on or off.
        #[arg(long, value_enum, ignore_case = true)]
        notes: Option<Switch>,
        /// Video recording: on or off.
        #[arg(long, value_enum, ignore_case = true)]
        record: Option<Switch>,
    },
    /// Show which Google account is connected.
    Status,
    /// Revoke the connection at Google and remove it from the keychain.
    Logout,
}

#[derive(Copy, Clone, PartialEq, Eq, ValueEnum)]
enum Switch {
    On,
    Off,
}

/// The `--transcribe`, `--notes` and `--record` flags. Each one that was
/// given wins over the saved setting.
#[derive(Copy, Clone)]
struct Flags {
    transcribe: Option<Switch>,
    notes: Option<Switch>,
    record: Option<Switch>,
}

impl Flags {
    fn any(self) -> bool {
        self.transcribe.is_some() || self.notes.is_some() || self.record.is_some()
    }

    fn over(self, saved: Settings) -> Settings {
        let pick = |flag: Option<Switch>, saved: bool| flag.map_or(saved, |s| s == Switch::On);
        Settings {
            transcription: pick(self.transcribe, saved.transcription),
            smart_notes: pick(self.notes, saved.smart_notes),
            recording: pick(self.record, saved.recording),
        }
    }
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
    match runtime.block_on(run(cli.command, format)) {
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

async fn run(command: Command, format: OutputFormat) -> Result<Output, CliError> {
    match command {
        Command::Auth {
            client_file,
            client_id,
            client_secret,
        } => auth(client_file, client_id, client_secret).await,
        Command::Create {
            topic,
            access,
            record,
            transcribe,
            notes,
        } => {
            let flags = Flags {
                transcribe,
                notes,
                record,
            };
            create(topic, access.into(), flags, format).await
        }
        Command::Settings {
            transcribe,
            notes,
            record,
        } => settings(Flags {
            transcribe,
            notes,
            record,
        }),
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
    let path = expand_home(unquoted(path), saved_settings::home());
    let text = std::fs::read_to_string(&path)
        .map_err(|e| CliError::Usage(format!("reading {}: {e}", path.display())))?;
    parse_client_json(&text).map_err(|msg| CliError::Usage(format!("{}: {msg}", path.display())))
}

/// The path without the quotes that "Copy as path" in Windows Explorer adds.
/// No Windows file name can contain one.
fn unquoted(path: &std::path::Path) -> &std::path::Path {
    match path.to_str().filter(|_| cfg!(windows)) {
        Some(text) => std::path::Path::new(text.trim_matches('"')),
        None => path,
    }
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

/// Told to the person when Google takes the meeting but not what was asked
/// to start with it.
const REFUSED_NOTICE: &str = "Google did not accept the transcript, notes or recording, \
     so the meeting was created without them. To stop asking for them, turn them off in \
     Settings → Meet Links or with `buzz-meet settings`.";

/// Told once, with the first meeting created after automatic artifacts arrived.
const FIRST_TIME_NOTICE: &str = "Meetings you start now turn on a transcript and notes by \
     Gemini. Google Meet tells everyone in the call. Change this in Settings → Meet Links \
     or with `buzz-meet settings`.";

/// Google rejected the request to create the space itself, which is what we
/// expect an account without transcripts, notes or recording to get when it
/// asks for them. Not seen against such an account yet.
fn refused(err: &anyhow::Error) -> bool {
    err.downcast_ref::<ApiError>().is_some_and(|api| {
        api.endpoint == google::SPACES_CREATE
            && !api.needs_reauth()
            && matches!(api.status, 400 | 403)
    })
}

fn settings_error(err: anyhow::Error) -> CliError {
    CliError::Other(format!("{err:#}"))
}

async fn create(
    topic: Option<String>,
    access: AccessType,
    flags: Flags,
    format: OutputFormat,
) -> Result<Output, CliError> {
    let creds = keystore::load()?.ok_or_else(not_connected)?;
    let topic = topic.as_deref().and_then(commands::clean_topic);
    let saved = saved_settings::load().map_err(settings_error)?;
    let first_time = saved.is_none();
    let wanted = flags.over(saved.unwrap_or_default()).artifacts();
    let mut meet = MeetClient::new(creds.google(), access).map_err(CliError::from_google)?;
    let (uri, artifacts, notice) = match meet.create_meeting_with(wanted).await {
        Ok(uri) => {
            let notice = (first_time && wanted.any()).then_some(FIRST_TIME_NOTICE);
            (uri, wanted, notice)
        }
        // A meeting without them is better than no meeting.
        Err(e) if refused(&e) => {
            eprintln!("warning: {e:#}");
            let uri = meet.create_meeting().await.map_err(CliError::from_google)?;
            let notice = wanted.any().then_some(REFUSED_NOTICE);
            (uri, Artifacts::default(), notice)
        }
        Err(e) => return Err(CliError::from_google(e)),
    };
    if first_time {
        // Writing the file is what makes the first-time notice appear once.
        // The meeting exists, so a failure here must not lose its link.
        if let Err(e) = saved_settings::save(Settings::default()) {
            eprintln!("warning: could not save your meeting settings ({e:#})");
        }
    }
    if let (OutputFormat::Text, Some(notice)) = (format, notice) {
        eprintln!("{notice}");
    }
    Ok(Output {
        json: json!({
            "type": MEETING_TYPE,
            "provider": "google-meet",
            "meetingUri": uri,
            "topic": topic,
            "accessType": access.as_api(),
            "transcription": artifacts.transcription,
            "smartNotes": artifacts.smart_notes,
            "recording": artifacts.recording,
            "notice": notice,
            "owner": creds.email,
        }),
        text: uri,
    })
}

/// Show the saved settings, after applying any flags to them.
fn settings(flags: Flags) -> Result<Output, CliError> {
    let saved = match saved_settings::load() {
        Ok(saved) => saved,
        // Setting all three replaces a file that cannot be read.
        Err(_)
            if flags
                .transcribe
                .and(flags.notes)
                .and(flags.record)
                .is_some() =>
        {
            None
        }
        Err(e) => return Err(settings_error(e)),
    };
    let next = flags.over(saved.unwrap_or_default());
    if flags.any() && saved != Some(next) {
        saved_settings::save(next).map_err(settings_error)?;
    }
    let file = saved_settings::path().map_err(settings_error)?;
    let mut json = serde_json::to_value(next).map_err(|e| CliError::Other(e.to_string()))?;
    json["file"] = json!(file);
    let word = |on: bool| if on { "on" } else { "off" };
    Ok(Output {
        json,
        text: format!(
            "Transcript {}, notes {}, video recording {}. Saved in {}.",
            word(next.transcription),
            word(next.smart_notes),
            word(next.recording),
            file.display()
        ),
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

    #[cfg(windows)]
    #[test]
    fn windows_paths_lose_their_quotes_and_expand() {
        let path = |text| unquoted(std::path::Path::new(text)).to_path_buf();
        assert_eq!(
            path(r#""C:\Users\Ana\My files\c.json""#),
            PathBuf::from(r"C:\Users\Ana\My files\c.json")
        );
        assert_eq!(
            expand_home(&path(r"~\Downloads\c.json"), Some(r"C:\Users\Ana".into())),
            PathBuf::from(r"C:\Users\Ana\Downloads\c.json")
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
    fn flags_win_over_saved_settings_and_absent_flags_keep_them() {
        let parse = |args: &[&str]| {
            let mut all = vec!["buzz-meet", "create"];
            all.extend_from_slice(args);
            match Cli::try_parse_from(all).unwrap().command {
                Command::Create {
                    record,
                    transcribe,
                    notes,
                    ..
                } => Flags {
                    transcribe,
                    notes,
                    record,
                },
                _ => unreachable!(),
            }
        };
        let saved = Settings::default();
        assert!(!parse(&[]).any());
        assert_eq!(parse(&[]).over(saved), saved);
        let s = parse(&["--record", "--notes=OFF"]).over(saved);
        assert!(s.recording && !s.smart_notes && s.transcription);
        assert!(!parse(&["--transcribe=off"]).over(saved).transcription);
        assert!(Cli::try_parse_from(["buzz-meet", "settings", "--record", "on"]).is_ok());
        assert!(Cli::try_parse_from(["buzz-meet", "settings", "--record", "maybe"]).is_err());
    }

    #[test]
    fn only_a_refused_space_falls_back_to_a_plain_meeting() {
        let api = |endpoint, status, body: &str| {
            anyhow::Error::new(ApiError {
                endpoint,
                status,
                body: body.into(),
            })
        };
        let create = google::SPACES_CREATE;
        assert!(refused(&api(create, 403, "PERMISSION_DENIED")));
        assert!(refused(&api(create, 400, "FAILED_PRECONDITION")));
        assert!(!refused(&api(create, 401, "")));
        assert!(!refused(&api(create, 503, "unavailable")));
        let token = "Google token endpoint";
        assert!(!refused(&api(token, 400, r#"{"error":"invalid_grant"}"#)));
        assert!(!refused(&api(token, 403, "access_denied")));
        assert!(!refused(&anyhow::anyhow!("no network")));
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
