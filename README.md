<p align="center">
  <img alt="buzz-meet" src="docs/images/logo.svg" width="120">
</p>

<h1 align="center">buzz-meet</h1>
<p align="center"><b>Google Meet for Buzz channels</b><br>Ask for a meeting in a channel. Get a link everyone can click. Hosted in the account of the person who asked.</p>

<p align="center">
  <img src="https://img.shields.io/badge/status-lab-orange" alt="Status: lab">
  <img src="https://img.shields.io/badge/chat-Buzz-facc15" alt="Buzz">
  <img src="https://img.shields.io/badge/video-Google%20Meet-00897B?logo=googlemeet&logoColor=white" alt="Google Meet">
  <img src="https://img.shields.io/badge/built%20with-Rust-b7410e?logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/license-Apache--2.0-blue" alt="Apache-2.0">
</p>

<p align="center">
  <a href="#how-it-works">How it works</a> ·
  <a href="#features">Features</a> ·
  <a href="#quickstart">Quickstart</a> ·
  <a href="#repository-layout">Layout</a> ·
  <a href="docs/design/per-user-meetings.md">Design</a> ·
  <a href="#status">Status</a>
</p>

---

<p align="center">
  <img src="docs/images/overview.svg" alt="From the desktop plugin, the person's own buzz-meet CLI creates the meeting in their Google account and posts the link; from mobile or web, meet-bot creates it with a shared account and posts the link" width="900">
</p>

> *[Buzz](https://buzz.xyz/) puts people and AI agents in the same channels, and its huddles
> are voice-only for now. When a conversation needs faces or a shared screen, the team
> leaves for Google Meet and someone pastes a link by hand.*
>
> *buzz-meet closes that gap: ask in the channel, and a fresh Meet link appears for
> everyone, owned by whoever asked. No meeting room to book, no link to copy.*

## How it works

There are two ways in. Both end with a link in the channel.

```mermaid
sequenceDiagram
    autonumber
    actor P as Person
    participant B as Buzz app
    participant L as buzz-meet (person's Mac)
    participant S as meet-bot (server)
    participant G as Google Meet API
    participant C as Channel

    alt desktop, with the plugin (planned)
        P->>B: click "Google Meet"
        B->>L: buzz-meet create --json
        L->>G: spaces.create, as the person
        G-->>L: meetingUri
        B->>C: message with the link and a "Join" card
    else any client: !meet or /meet (built)
        P->>C: "/meet Sprint review"
        C->>S: message event
        S->>G: spaces.create, as the shared account
        G-->>S: meetingUri
        S->>C: "Google Meet for "Sprint review": https://meet.google.com/…"
    end
```

Buzz already lets plugins run a local command the person trusts: the bundled GitHub plugin uses the person's own `gh` CLI and never sees a token. buzz-meet follows that pattern, so each person's Google access stays in their own keychain. The full reasoning is in the [design](docs/design/per-user-meetings.md).

## Features

### One message, one room

`!meet` or `/meet`, optionally with a topic, posts a Meet link to the channel and mentions the person who asked. `@Meet Bot meet design sync` works too.

### No duplicate rooms

When two people ask within two minutes in the same channel, both get the same link. The window is configurable.

### The person who asks is the host *(planned)*

With the desktop plugin, the meeting is created in the requester's own Google account. They can admit guests, and the meeting shows in their own Meet history.

### No server holding everyone's credentials

In plugin mode, each Google refresh token lives in that person's OS keychain, scoped to creating Meet spaces only. The server bot holds one token, for one shared account.

### Works where plugins can't

Buzz plugins run on desktop. On mobile and web, `!meet` is answered by `meet-bot` with a shared Workspace account.

### Buzz-native

Same relay protocol, auth paths (standalone and owner-attested NIP-OA) and structure as Buzz's own [`countdown-bot`](https://github.com/block/buzz/tree/main/examples/countdown-bot). Built on [`buzz-sdk`](https://github.com/block/buzz/tree/main/crates/buzz-sdk), Apache-2.0 like Buzz.

### Built to be adopted

Anyone can install it today. Buzz can list it in its [plugin index](https://github.com/block/buzz-plugins) without merging code, and bundle it later if it wants.

## Quickstart

You need a Buzz community, a Google Cloud project with the **Google Meet REST API** enabled, an OAuth client of type **Desktop app**, and Rust 1.88 or newer.

1. **Build.**

   ```bash
   cargo build --release
   cp .env.example .env
   ```

2. **Give the bot an identity.**

   ```bash
   ./target/release/meet-bot keygen        # BUZZ_BOT_PRIVATE_KEY=... and the bot's npub
   ```

3. **Connect the Google account that will own the meetings.** Use a dedicated Workspace account, such as `meet-bot@your-company.com`.

   ```bash
   ./target/release/meet-bot google-auth   # opens a browser, prints GOOGLE_REFRESH_TOKEN=...
   ```

4. **Fill `.env`** with the relay URL, channel UUIDs and the values above, then run:

   ```bash
   ./target/release/meet-bot run
   ```

5. **Ask for a meeting.** In a channel: `/meet Sprint review`

On a server, use [`deploy/meet-bot.service`](deploy/meet-bot.service) (systemd) or the [`Dockerfile`](Dockerfile).

## Configuration

| Variable | Default | Meaning |
|---|---|---|
| `BUZZ_RELAY_URL` | `ws://localhost:3000` | Relay WebSocket URL |
| `BUZZ_CHANNEL_IDS` | *required* | Comma-separated channel UUIDs |
| `BUZZ_BOT_PRIVATE_KEY` | *required* | Bot key, nsec or hex |
| `BUZZ_BOT_AUTH_MODE` | `standalone` | `standalone` or `owner-attested` |
| `BUZZ_AUTH_TAG` / `BUZZ_OWNER_PRIVATE_KEY` | | Owner attestation for `owner-attested` |
| `GOOGLE_CLIENT_ID` / `GOOGLE_CLIENT_SECRET` | *required* | OAuth Desktop client |
| `GOOGLE_REFRESH_TOKEN` | *required* | From `meet-bot google-auth` |
| `MEET_ACCESS_TYPE` | `TRUSTED` | `OPEN`, `TRUSTED` (same Workspace) or `RESTRICTED` |
| `MEET_REUSE_SECONDS` | `120` | Window in which repeated requests share one link |

## Repository layout

| Path | What |
|---|---|
| [`src/`](src/) | `meet-bot`: relay connection, command parsing, Google OAuth and Meet API |
| [`docs/design/per-user-meetings.md`](docs/design/per-user-meetings.md) | How meetings get owned by the requester: options, flows, security, phases |
| [`docs/research.md`](docs/research.md) | What Buzz, Google and Hermes offer today, with sources |
| [`docs/upstream/`](docs/upstream/) | Drafts for the Buzz project (not posted yet) |
| [`alternatives/`](alternatives/) | A no-server option: Buzz workflow + Google Apps Script |
| [`deploy/`](deploy/), [`Dockerfile`](Dockerfile) | Running the bot on a server |

## How it is built

- **Bot:** Rust, one WebSocket per relay, NIP-42 auth, kind 9 channel messages, automatic reconnect with backoff.
- **Google:** OAuth loopback flow with PKCE for the one-time consent; refresh-token flow afterwards; Meet REST API `spaces.create` with the narrow `meetings.space.created` scope.
- **Secrets:** `.env` stays out of git. In plugin mode, tokens live in each person's OS keychain.

## Status

This is a lab, not a product.

**Built:** `meet-bot` with `!meet`, `/meet` and mentions, link reuse, reconnect, `google-auth` and `keygen`. Unit tests cover command parsing, PKCE (RFC 7636 vector) and configuration.

**Not yet exercised:** a run against a live Buzz relay and a real Google project.

**Planned:** the `buzz-meet` CLI and the desktop plugin, so meetings belong to the person who asked ([design](docs/design/per-user-meetings.md)).

Related Buzz work: slash-command workflows ([#6786](https://github.com/block/buzz/pull/6786)), agent media sessions ([#10008](https://github.com/block/buzz/issues/10008)), video in huddles ([#6384](https://github.com/block/buzz/issues/6384)).

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Commits carry a DCO sign-off (`git commit -s`), as Buzz requires.

## Acknowledgments

- [Buzz](https://buzz.xyz/) by Block, whose `countdown-bot` example this bot's relay code is adapted from (Apache-2.0).
- [Google Meet REST API](https://developers.google.com/workspace/meet/api/guides/overview).
- [Hermes Agent](https://hermes-agent.nousresearch.com/) by Nous Research, whose official `google-meet` plugin can join the meetings this creates and take notes.
