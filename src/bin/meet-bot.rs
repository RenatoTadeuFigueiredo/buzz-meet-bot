//! buzz-meet-bot: answers `!meet` / `/meet` in Buzz channels with a fresh
//! Google Meet link that everyone in the channel can click to join.
//!
//! Usage:
//!   meet-bot             run the bot (configuration from environment / .env)
//!   meet-bot google-auth one-time OAuth consent; prints GOOGLE_REFRESH_TOKEN
//!   meet-bot keygen      print a new bot keypair (nsec + npub)

#![cfg_attr(test, allow(clippy::disallowed_methods, clippy::disallowed_macros))]

use buzz_meet::{buzz, config, google};

use std::time::Duration;

use anyhow::Result;
use nostr::ToBech32;

fn main() -> Result<()> {
    // Load .env before the async runtime starts any threads.
    load_dotenv();
    buzz_meet::install_crypto_provider();
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(dispatch())
}

async fn dispatch() -> Result<()> {
    match std::env::args().nth(1).as_deref() {
        None | Some("run") => run().await,
        Some("google-auth") => {
            google::interactive_auth(
                &config::required("GOOGLE_CLIENT_ID")?,
                &config::required("GOOGLE_CLIENT_SECRET")?,
            )
            .await
        }
        Some("keygen") => {
            let keys = nostr::Keys::generate();
            println!("BUZZ_BOT_PRIVATE_KEY={}", keys.secret_key().to_bech32()?);
            eprintln!("bot npub: {}", keys.public_key().to_bech32()?);
            eprintln!("bot hex pubkey: {}", keys.public_key().to_hex());
            Ok(())
        }
        Some("-h") | Some("--help") | Some("help") => {
            println!("meet-bot [run | google-auth | keygen]");
            Ok(())
        }
        Some(other) => anyhow::bail!("unknown command {other:?}; try --help"),
    }
}

async fn run() -> Result<()> {
    let config = config::Config::from_env()?;
    eprintln!("meet-bot pubkey: {}", config.bot_keys.public_key().to_hex());
    let mut meet = google::MeetClient::new(config.google.clone(), config.access_type)?;
    let mut recent = buzz::RecentMeetings::default();

    let mut backoff = Duration::from_secs(1);
    loop {
        eprintln!("connecting to {}", config.relay_url);
        match buzz::serve(&config, &mut meet, &mut recent).await {
            Ok(true) => return Ok(()),
            Ok(false) => backoff = Duration::from_secs(1),
            Err(err) => eprintln!("connection error: {err:#}"),
        }
        eprintln!("reconnecting in {}s", backoff.as_secs());
        tokio::select! {
            _ = tokio::time::sleep(backoff) => {}
            _ = tokio::signal::ctrl_c() => return Ok(()),
        }
        backoff = (backoff * 2).min(Duration::from_secs(60));
    }
}

/// Minimal `.env` loader: KEY=VALUE lines, `#` comments, optional quotes.
/// Variables already set in the environment win.
fn load_dotenv() {
    let Ok(text) = std::fs::read_to_string(".env") else {
        return;
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().trim_start_matches("export ").trim();
        let value = value.trim().trim_matches('"').trim_matches('\'');
        if std::env::var_os(key).is_none() {
            // Single-threaded at this point (called before the runtime starts).
            std::env::set_var(key, value);
        }
    }
}
