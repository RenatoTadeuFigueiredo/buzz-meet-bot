//! Buzz relay connection: NIP-42 auth, profile, channel membership, subscription
//! and replies. Adapted from block/buzz `examples/countdown-bot` (Apache-2.0).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use futures_util::{SinkExt, StreamExt};
use nostr::{
    Alphabet, Event, EventBuilder, Filter, JsonUtil, Kind, RelayUrl, SingleLetterTag, Tag,
    Timestamp,
};
use serde_json::{json, Value};
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::commands::{self, MeetRequest};
use crate::config::Config;
use crate::google::MeetClient;

const SUBSCRIPTION_ID: &str = "meet-bot";
const BOT_NAME: &str = "meet-bot";
const BOT_DISPLAY_NAME: &str = "Meet Bot";
const BOT_ABOUT: &str =
    "Type !meet or /meet (optionally followed by a topic) to get a Google Meet link for this channel.";
const BOT_ICON_DATA_URL: &str = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 128 128'%3E%3Crect width='128' height='128' rx='28' fill='%23131622'/%3E%3Crect x='22' y='38' width='58' height='52' rx='10' fill='%2334a853'/%3E%3Cpath d='M80 56l26-16v48L80 72z' fill='%23fbbc04'/%3E%3C/svg%3E";

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Last meeting created per channel, so two quick `/meet` requests share one room.
#[derive(Default)]
pub struct RecentMeetings {
    by_channel: HashMap<String, (Instant, String)>,
}

impl RecentMeetings {
    fn get(&self, channel: &str, window: Duration) -> Option<&str> {
        self.by_channel
            .get(channel)
            .filter(|(at, _)| at.elapsed() < window)
            .map(|(_, uri)| uri.as_str())
    }

    fn put(&mut self, channel: &str, uri: String) {
        self.by_channel
            .insert(channel.to_string(), (Instant::now(), uri));
    }
}

/// Connect, set up, and serve until the connection drops or Ctrl-C.
/// Returns `Ok(true)` on Ctrl-C (stop), `Err` on connection problems (reconnect).
pub async fn serve(
    config: &Config,
    meet: &mut MeetClient,
    recent: &mut RecentMeetings,
) -> Result<bool> {
    let mut ws = connect_and_authenticate(config).await?;
    publish_profile(&mut ws, config).await?;
    for channel in &config.channel_ids {
        announce_channel_membership(&mut ws, config, channel).await?;
    }
    let started_at = Timestamp::now();
    subscribe(&mut ws, &config.channel_ids, started_at).await?;
    eprintln!(
        "listening for !meet, /meet and @mentions in {} channel(s)",
        config.channel_ids.len()
    );

    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                eprintln!("shutting down");
                return Ok(true);
            }
            next = ws.next() => {
                let Some(message) = next else { bail!("relay closed the WebSocket"); };
                match message? {
                    Message::Text(text) => handle_relay_text(&mut ws, config, meet, recent, started_at, &text).await?,
                    Message::Ping(bytes) => ws.send(Message::Pong(bytes)).await?,
                    Message::Close(frame) => bail!("relay closed connection: {frame:?}"),
                    _ => {}
                }
            }
        }
    }
}

async fn connect_and_authenticate(config: &Config) -> Result<Ws> {
    let parsed = url::Url::parse(&config.relay_url)?;
    let (mut ws, _) = connect_async(parsed.as_str())
        .await
        .with_context(|| format!("connecting to {}", config.relay_url))?;
    let challenge = wait_for_auth_challenge(&mut ws).await?;
    let auth_event = build_auth_event(config, &challenge)?;
    let auth_event_id = auth_event.id.to_hex();
    send_json(&mut ws, json!(["AUTH", auth_event])).await?;
    wait_for_ok(&mut ws, &auth_event_id).await?;
    Ok(ws)
}

fn build_auth_event(config: &Config, challenge: &str) -> Result<Event> {
    let relay_url: RelayUrl = RelayUrl::parse(&config.relay_url)?;
    if let Some(auth_tag) = &config.owner_auth_tag {
        let tags = vec![
            Tag::parse(["relay", config.relay_url.as_str()])?,
            Tag::parse(["challenge", challenge])?,
            auth_tag.clone(),
        ];
        Ok(EventBuilder::new(Kind::Authentication, "")
            .tags(tags)
            .sign_with_keys(&config.bot_keys)?)
    } else {
        Ok(EventBuilder::auth(challenge, relay_url).sign_with_keys(&config.bot_keys)?)
    }
}

async fn publish_profile(ws: &mut Ws, config: &Config) -> Result<()> {
    let event = buzz_sdk::builders::build_profile(
        Some(BOT_DISPLAY_NAME),
        Some(BOT_NAME),
        Some(BOT_ICON_DATA_URL),
        Some(BOT_ABOUT),
        None,
    )?
    .sign_with_keys(&config.bot_keys)?;
    let id = event.id.to_hex();
    send_json(ws, json!(["EVENT", event])).await?;
    wait_for_ok(ws, &id).await?;
    eprintln!("published kind:0 profile for {BOT_DISPLAY_NAME}");
    Ok(())
}

async fn announce_channel_membership(ws: &mut Ws, config: &Config, channel: &str) -> Result<()> {
    let event = EventBuilder::new(Kind::Custom(9000), "")
        .tags([
            Tag::parse(["h", channel])?,
            Tag::parse(["p", &config.bot_keys.public_key().to_hex()])?,
            Tag::parse(["role", "bot"])?,
        ])
        .sign_with_keys(&config.bot_keys)?;
    let id = event.id.to_hex();
    send_json(ws, json!(["EVENT", event])).await?;
    match wait_for_ok(ws, &id).await {
        Ok(()) => eprintln!("joined channel {channel} as a bot member"),
        Err(err) => eprintln!(
            "could not self-add to channel {channel}: {err}. For private channels, an admin must add the bot pubkey."
        ),
    }
    Ok(())
}

async fn subscribe(ws: &mut Ws, channels: &[String], since: Timestamp) -> Result<()> {
    let filter = Filter::new()
        .kind(Kind::Custom(9))
        .custom_tags(
            SingleLetterTag::lowercase(Alphabet::H),
            channels.iter().cloned(),
        )
        .since(since);
    send_json(ws, json!(["REQ", SUBSCRIPTION_ID, filter])).await
}

async fn handle_relay_text(
    ws: &mut Ws,
    config: &Config,
    meet: &mut MeetClient,
    recent: &mut RecentMeetings,
    started_at: Timestamp,
    text: &str,
) -> Result<()> {
    let value: Value = serde_json::from_str(text)?;
    match value.get(0).and_then(Value::as_str) {
        Some("EVENT") => {
            let payload = value
                .get(2)
                .ok_or_else(|| anyhow!("EVENT message missing event payload"))?;
            let event = Event::from_json(payload.to_string())?;
            maybe_reply(ws, config, meet, recent, started_at, &event).await?;
        }
        Some("EOSE") | Some("OK") => {}
        Some("NOTICE") | Some("CLOSED") => eprintln!("relay: {value}"),
        Some(other) => eprintln!("ignored relay message type: {other}"),
        None => eprintln!("ignored malformed relay message"),
    }
    Ok(())
}

async fn maybe_reply(
    ws: &mut Ws,
    config: &Config,
    meet: &mut MeetClient,
    recent: &mut RecentMeetings,
    started_at: Timestamp,
    event: &Event,
) -> Result<()> {
    if event.pubkey == config.bot_keys.public_key() || event.created_at < started_at {
        return Ok(());
    }
    let Some(channel) = channel_of(event).filter(|c| config.channel_ids.contains(c)) else {
        return Ok(());
    };
    let Some(request) = parse_request(config, event) else {
        return Ok(());
    };

    let window = Duration::from_secs(config.reuse_seconds);
    let reply = if let Some(uri) = recent.get(&channel, window) {
        commands::reply_text(uri, &request, true)
    } else {
        match meet.create_meeting().await {
            Ok(uri) => {
                let text = commands::reply_text(&uri, &request, false);
                recent.put(&channel, uri);
                text
            }
            Err(err) => {
                eprintln!("failed to create Meet space: {err:#}");
                "Sorry, I could not create a Google Meet link right now. Please try again in a minute.".to_string()
            }
        }
    };

    let reply_event = buzz_sdk::builders::build_message(
        channel.parse().context("channel id is not a UUID")?,
        &reply,
        None,
        &[&event.pubkey.to_hex()],
        false,
        &[],
        &[],
    )?
    .sign_with_keys(&config.bot_keys)?;
    let id = reply_event.id.to_hex();
    send_json(ws, json!(["EVENT", reply_event])).await?;
    eprintln!(
        "answered {} in channel {channel} with {id}",
        event.id.to_hex()
    );
    Ok(())
}

fn parse_request(config: &Config, event: &Event) -> Option<MeetRequest> {
    commands::prefix_command(&event.content).or_else(|| {
        mentions_bot(event, config)
            .then(|| commands::mention_command(&event.content))
            .flatten()
    })
}

fn channel_of(event: &Event) -> Option<String> {
    event.tags.iter().find_map(|tag| {
        let parts = tag.as_slice();
        (parts.first().map(String::as_str) == Some("h"))
            .then(|| parts.get(1).cloned())
            .flatten()
    })
}

fn mentions_bot(event: &Event, config: &Config) -> bool {
    let bot = config.bot_keys.public_key().to_hex();
    event.tags.iter().any(|tag| {
        let parts = tag.as_slice();
        parts.first().map(String::as_str) == Some("p")
            && parts.get(1).map(String::as_str) == Some(bot.as_str())
    })
}

async fn wait_for_ok(ws: &mut Ws, event_id: &str) -> Result<()> {
    loop {
        let text = next_text(ws, Duration::from_secs(5)).await?;
        let value: Value = serde_json::from_str(&text)?;
        if value.get(0).and_then(Value::as_str) != Some("OK")
            || value.get(1).and_then(Value::as_str) != Some(event_id)
        {
            continue;
        }
        if value.get(2).and_then(Value::as_bool) == Some(true) {
            return Ok(());
        }
        let reason = value
            .get(3)
            .and_then(Value::as_str)
            .unwrap_or("unknown reason");
        bail!("relay rejected event {event_id}: {reason}");
    }
}

async fn wait_for_auth_challenge(ws: &mut Ws) -> Result<String> {
    loop {
        let text = next_text(ws, Duration::from_secs(5)).await?;
        let value: Value = serde_json::from_str(&text)?;
        if value.get(0).and_then(Value::as_str) == Some("AUTH") {
            return value
                .get(1)
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| anyhow!("AUTH message missing challenge"));
        }
    }
}

async fn next_text(ws: &mut Ws, timeout: Duration) -> Result<String> {
    loop {
        let message = tokio::time::timeout(timeout, ws.next())
            .await
            .context("timed out waiting for relay message")?
            .ok_or_else(|| anyhow!("relay closed the WebSocket"))??;
        match message {
            Message::Text(text) => return Ok(text.to_string()),
            Message::Ping(bytes) => ws.send(Message::Pong(bytes)).await?,
            Message::Close(frame) => bail!("relay closed connection: {frame:?}"),
            _ => {}
        }
    }
}

async fn send_json(ws: &mut Ws, value: Value) -> Result<()> {
    ws.send(Message::Text(value.to_string().into())).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_meetings_expire() {
        let mut recent = RecentMeetings::default();
        recent.put("c1", "https://meet.google.com/aaa-bbbb-ccc".into());
        assert!(recent.get("c1", Duration::from_secs(60)).is_some());
        assert!(recent.get("c1", Duration::from_secs(0)).is_none());
        assert!(recent.get("c2", Duration::from_secs(60)).is_none());
    }
}
