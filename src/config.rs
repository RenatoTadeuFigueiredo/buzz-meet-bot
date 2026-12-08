//! Configuration from environment variables (see `.env.example`).

use anyhow::{bail, Context, Result};
use nostr::{Keys, Tag};

use crate::google::{AccessType, GoogleCredentials};

const DEFAULT_RELAY_URL: &str = "ws://localhost:3000";
const DEFAULT_REUSE_SECONDS: u64 = 120;

/// Everything `meet-bot` needs to run.
pub struct Config {
    /// Relay WebSocket URL.
    pub relay_url: String,
    /// Channels the bot listens in (UUIDs).
    pub channel_ids: Vec<String>,
    /// The bot's Nostr identity.
    pub bot_keys: Keys,
    /// NIP-OA owner attestation, in `owner-attested` mode.
    pub owner_auth_tag: Option<Tag>,
    /// The shared Google account that owns the meetings.
    pub google: GoogleCredentials,
    /// Who can join without knocking.
    pub access_type: AccessType,
    /// A second `/meet` in the same channel within this window reuses the last link.
    pub reuse_seconds: u64,
}

impl Config {
    /// Read the configuration from environment variables.
    pub fn from_env() -> Result<Self> {
        let relay_url = env_or("BUZZ_RELAY_URL", DEFAULT_RELAY_URL);
        let channel_ids = parse_channel_ids(
            &std::env::var("BUZZ_CHANNEL_IDS")
                .or_else(|_| std::env::var("BUZZ_CHANNEL_ID"))
                .context("BUZZ_CHANNEL_IDS (comma-separated channel UUIDs) is required")?,
        )?;
        let bot_keys = Keys::parse(&required("BUZZ_BOT_PRIVATE_KEY")?)
            .context("BUZZ_BOT_PRIVATE_KEY must be an nsec or hex private key")?;

        let owner_auth_tag = match env_or("BUZZ_BOT_AUTH_MODE", "standalone").as_str() {
            "standalone" => None,
            "owner-attested" => {
                let tag_json = match std::env::var("BUZZ_AUTH_TAG") {
                    Ok(v) if !v.trim().is_empty() => v,
                    _ => {
                        let owner = Keys::parse(&required("BUZZ_OWNER_PRIVATE_KEY")?)
                            .context("BUZZ_OWNER_PRIVATE_KEY must be an nsec or hex private key")?;
                        buzz_sdk::nip_oa::compute_auth_tag(&owner, &bot_keys.public_key(), "")?
                    }
                };
                let owner = buzz_sdk::nip_oa::verify_auth_tag(&tag_json, &bot_keys.public_key())
                    .context("BUZZ_AUTH_TAG is not valid for BUZZ_BOT_PRIVATE_KEY")?;
                eprintln!("owner-attested auth tag verified; owner={}", owner.to_hex());
                Some(buzz_sdk::nip_oa::parse_auth_tag(&tag_json)?)
            }
            other => {
                bail!("BUZZ_BOT_AUTH_MODE must be 'standalone' or 'owner-attested', got {other:?}")
            }
        };

        let google = GoogleCredentials {
            client_id: required("GOOGLE_CLIENT_ID")?,
            client_secret: required("GOOGLE_CLIENT_SECRET")?,
            refresh_token: required("GOOGLE_REFRESH_TOKEN")?,
        };
        let access_type = AccessType::parse(&env_or("MEET_ACCESS_TYPE", "TRUSTED"))?;
        let reuse_seconds = env_or("MEET_REUSE_SECONDS", &DEFAULT_REUSE_SECONDS.to_string())
            .parse()
            .context("MEET_REUSE_SECONDS must be a whole number of seconds")?;

        Ok(Self {
            relay_url,
            channel_ids,
            bot_keys,
            owner_auth_tag,
            google,
            access_type,
            reuse_seconds,
        })
    }
}

/// Parse a comma-separated list of channel UUIDs.
pub fn parse_channel_ids(raw: &str) -> Result<Vec<String>> {
    let ids: Vec<String> = raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if ids.is_empty() {
        bail!("BUZZ_CHANNEL_IDS is empty");
    }
    for id in &ids {
        uuid::Uuid::parse_str(id).with_context(|| format!("channel id {id:?} is not a UUID"))?;
    }
    Ok(ids)
}

/// A required, non-empty environment variable.
pub fn required(name: &str) -> Result<String> {
    match std::env::var(name) {
        Ok(v) if !v.trim().is_empty() => Ok(v),
        _ => bail!("{name} is required"),
    }
}

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| default.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_ids_are_trimmed_and_validated() {
        let ids = parse_channel_ids(
            " 3f2a9c1e-5b7d-4e8a-9c21-7d4e5f6a8b90 , 6b1d4c3a-2e5f-4a7b-8c9d-0e1f2a3b4c5d,",
        )
        .unwrap();
        assert_eq!(ids.len(), 2);
        assert!(parse_channel_ids("general").is_err());
        assert!(parse_channel_ids(" , ").is_err());
    }
}
