<p align="center">
  <img alt="buzz-meet" src="docs/images/logo.svg" width="120">
</p>

<h1 align="center">buzz-meet</h1>
<p align="center"><b>Google Meet for Buzz channels</b><br>Ask for a meeting in a conversation. Get a link everyone can click, hosted in the Google account of the person who asked.</p>

<p align="center">
  <a href="https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot/actions/workflows/ci.yml"><img src="https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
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
  <a href="#buzz-meet-cli">CLI</a> ·
  <a href="#buzz-desktop-plugin">Plugin</a> ·
  <a href="#repository-layout">Layout</a> ·
  <a href="docs/design/per-user-meetings.md">Design</a> ·
  <a href="#status">Status</a>
</p>

---

<p align="center">
  <img src="docs/images/overview.svg" alt="From the desktop plugin, the person's own buzz-meet CLI creates the meeting in their Google account and the link goes into their draft for them to send; from mobile or web, meet-bot creates it with a shared account and posts the link" width="900">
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
    participant L as buzz-meet (person's computer)
    participant S as meet-bot (server)
    participant G as Google Meet API
    participant C as Channel

    alt desktop, with the plugin
        P->>B: click the Google Meet button
        B->>L: buzz-meet create
        L->>G: spaces.create, as the person
        G-->>L: meetingUri
        L-->>B: JSON with the link
        B->>B: link goes into the person's draft
        P->>C: sends it, signed by them
        Note over C: plugin users also see a Join card
    else any client: !meet or /meet (meet-bot)
        P->>C: "/meet Sprint review"
        C->>S: message event
        S->>G: spaces.create, as the shared account
        G-->>S: meetingUri
        S->>C: Google Meet for Sprint review, with the link
    end
```

Buzz already lets plugins run a local command the person trusts: the bundled GitHub plugin uses the person's own `gh` CLI and never sees a token. buzz-meet follows that pattern, so each person's Google access stays in their own keychain. The full reasoning is in the [design](docs/design/per-user-meetings.md).

## Features

### One message, one room

`!meet` or `/meet`, optionally with a topic, posts a Meet link to the channel and mentions the person who asked. `@Meet Bot meet design sync` works too.

### No duplicate rooms

When two people ask within two minutes in the same channel, both get the same link. The window is configurable.

### The person who asks is the host

The [desktop plugin](plugin/) adds a camera button to the composer. It runs `buzz-meet create`, which makes the meeting in the requester's own Google account, and puts the link in their draft. They send it themselves, so the message is theirs. They can admit guests, and the meeting shows in their own Meet history.

### No server holding everyone's credentials

In plugin mode, each Google refresh token lives in that person's OS keychain, scoped to creating Meet spaces only. The server bot holds one token, for one shared account.

### Works where plugins can't

Buzz plugins run on desktop. On mobile and web, `!meet` is answered by `meet-bot` with a shared Workspace account.

### Buzz-native

Same relay protocol, auth paths (standalone and owner-attested NIP-OA) and structure as Buzz's own [`countdown-bot`](https://github.com/block/buzz/tree/main/examples/countdown-bot). Built on [`buzz-sdk`](https://github.com/block/buzz/tree/main/crates/buzz-sdk), Apache-2.0 like Buzz.

### Built to be adopted

Anyone can install it today. Buzz can list it in its [plugin index](https://github.com/block/buzz-plugins) without merging code, and bundle it later if it wants.

## Quickstart

This sets up `meet-bot`, the shared-account bot. For meetings in your own account, see [`buzz-meet` CLI](#buzz-meet-cli).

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

## Buzz desktop plugin

<img align="right" src="plugin/icon.png" alt="" width="72">

**Meet Links** adds a camera button to the Buzz composer. One click creates a meeting in **your own** Google account and puts `Google Meet: <link>` in your draft; you send it like any message. Meet links get a **Join** card, and **Settings → Meet Links** connects or disconnects your account. It is a community plugin, not made or endorsed by Google or Block.

<img src="plugin/demo/join-card.png" alt="A sent Google Meet link in Buzz, with the plugin's Join card below it" width="540">

1. [Install the `buzz-meet` CLI](#install-buzz-meet) and connect it once (`buzz-meet auth`), or connect later from Settings.
2. In Buzz: **Settings → Plugins → Manage plugins → Add**, then this repository with the folder `plugin` (or **Browse** to a local checkout's `plugin/` folder).
3. Review the access Buzz shows: the plugin may start `buzz-meet create`, `status`, `auth` and `logout`, and nothing else.

Details, platforms and development: [`plugin/README.md`](plugin/README.md).

## `buzz-meet` CLI

Creates meetings in **your own** Google account. It is the piece the [Buzz desktop plugin](plugin/) calls, the way Buzz's bundled GitHub plugin calls `gh`, and it works on its own too.

### Install buzz-meet

Prebuilt for macOS and Linux in [Releases](https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot/releases):

```sh
V=v0.1.0
T=aarch64-apple-darwin   # Intel Mac: x86_64-apple-darwin · Linux: x86_64-unknown-linux-gnu or aarch64-unknown-linux-gnu
curl -fsSL "https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot/releases/download/$V/buzz-meet-$V-$T.tar.gz" | tar -xz
sudo install "buzz-meet-$V-$T/buzz-meet" /usr/local/bin/
```

Checksums are in the release's `SHA256SUMS`. With Rust instead: `cargo install --git https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot --tag v0.1.0 --bin buzz-meet`.

### Use

```bash
buzz-meet auth --client-file ~/Downloads/client_secret_….json   # once: browser sign-in, saved in your keychain
buzz-meet create --topic "Sprint review"
```

```json
{"type":"buzz.meet/v1","provider":"google-meet","meetingUri":"https://meet.google.com/abc-defg-hij","topic":"Sprint review","accessType":"TRUSTED","owner":"ana@example.com"}
```

| Command | Does |
|---|---|
| `buzz-meet auth` | Browser sign-in (loopback + PKCE). Takes `--client-file`, or `--client-id` and `--client-secret` |
| `buzz-meet create` | New meeting; `--topic`, `--access open\|trusted\|restricted` |
| `buzz-meet status` | Which account is connected |
| `buzz-meet logout` | Revokes at Google and deletes the keychain entry |

Running `auth` again replaces the connection and revokes the previous one at Google.

Output is JSON by default; add `--format text` for a plain line (`create` then prints only the link). Errors go to stderr as `{"error","message","retryable"}`, with exit code 1 (usage), 2 (network or Google), 3 (not connected or sign-in expired) or 4 (other), the same contract as Buzz's own `buzz` CLI.

The client file is the OAuth client JSON of type **Desktop app**, downloaded from Google Cloud. An organisation creates one client (consent screen **Internal**) and shares the file with its people; each person signs in with their own account.

Credentials stay in the **macOS Keychain** or, on Linux, the **Secret Service** keyring (gnome-keyring, KWallet). They are never written to a file. Windows is not supported yet.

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
| [`src/bin/meet-bot.rs`](src/bin/meet-bot.rs) | The relay bot (`buzz.rs`, `commands.rs`, `config.rs`) |
| [`src/bin/buzz-meet.rs`](src/bin/buzz-meet.rs) | The per-person CLI (`keystore.rs` for the keychain) |
| [`src/google.rs`](src/google.rs) | Shared: Google OAuth (PKCE, refresh, revoke) and Meet `spaces.create` |
| [`plugin/`](plugin/) | Buzz desktop plugin (TypeScript, from Buzz's plugin template): composer button, Settings card, Join card |
| [`docs/design/per-user-meetings.md`](docs/design/per-user-meetings.md) | How meetings get owned by the requester: options, flows, security, phases |
| [`docs/research.md`](docs/research.md) | What Buzz, Google and Hermes offer today, with sources |
| [`docs/upstream/`](docs/upstream/) | Drafts for the Buzz project (not posted yet) |
| [`alternatives/`](alternatives/) | A no-server option: Buzz workflow + Google Apps Script |
| [`deploy/`](deploy/), [`Dockerfile`](Dockerfile) | Running the bot on a server |

## How it is built

- **Bot:** Rust, one WebSocket per relay, NIP-42 auth, kind 9 channel messages, automatic reconnect with backoff.
- **Google:** OAuth loopback flow with PKCE for the one-time consent; refresh-token flow afterwards; Meet REST API `spaces.create` with the narrow `meetings.space.created` scope.
- **Secrets:** `.env` stays out of git. Per-person tokens live in each person's OS keychain.

### Following Buzz's conventions

So that Buzz can adopt any of this without rework, the crate follows [block/buzz](https://github.com/block/buzz) where it applies:

| Buzz convention | Here |
|---|---|
| `clippy.toml` bans (raw `reqwest` clients, unbounded channels, blocking sleeps, `dbg!`/`todo!`) | Same file, copied verbatim |
| Outbound HTTP via `buzz_core::http::client_builder()` (timeouts, no redirects) | Used for every Google call |
| Toolchain pin (`rust-toolchain.toml`), edition 2021, MSRV 1.88 | Same values |
| `buzz-cli`: clap, JSON output, JSON errors, exit codes 1/2/3/4 | Same contract in `buzz-meet` |
| `buzz-cli`: secrets in the OS keychain via `keyring =3.6.3`, never in files | Same crate, version and features |
| No `unsafe`, no `unwrap`/`expect` in production paths, docs on public API (`missing_docs`) | Enforced |
| Plugin: Buzz's plugin template (Vite, classic JSX, `@buzz/author` types, Node 24), host access declared per process, optional services feature-detected | Same; `check-plugin` from block/buzz-plugins passes |
| DCO sign-off, Conventional Commits, Apache-2.0 | Same |

## Status

This is a lab, not a product.

**Built:**
- `meet-bot` with `!meet`, `/meet` and mentions, link reuse, reconnect, `google-auth` and `keygen`.
- `buzz-meet` CLI with `auth`, `create`, `status` and `logout`; keychain round trip, error classification and `logout` revocation checked on macOS.
- Buzz desktop plugin: composer button, Settings card, Join card.
- Unit tests for command parsing, PKCE (RFC 7636 vector), ID-token email, client files, error classification, configuration and the plugin's CLI bridge.

**Exercised** on macOS with a real Google Workspace (Internal OAuth client) and Buzz desktop 1.0.11 in a test community:
- `buzz-meet auth` and `create`: browser sign-in, Keychain storage, a live Meet space owned by the signed-in person.
- The plugin: installed from a local folder, the composer button created a meeting, the link went into the draft and was sent, and the Join card opened the meeting in the browser.

**Not yet exercised:** `meet-bot` against a live Buzz relay, and the plugin on Linux.

**Released:** [v0.1.0](https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot/releases/tag/v0.1.0), with prebuilt `buzz-meet` and `meet-bot` for macOS and Linux.

**Next:** list the plugin in the [Buzz plugin directory](https://github.com/block/buzz-plugins) ([design](docs/design/per-user-meetings.md), phase 3).

Buzz's Settings shows a generic icon for every plugin that isn't bundled with the app, so this plugin's `icon.png` is packaged but not drawn there yet.

Related Buzz work: slash-command workflows ([#6786](https://github.com/block/buzz/pull/6786)), agent media sessions ([#10008](https://github.com/block/buzz/issues/10008)), video in huddles ([#6384](https://github.com/block/buzz/issues/6384)).

## Development

```bash
# Rust: meet-bot and buzz-meet
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

# Plugin (Node 24, pnpm)
cd plugin && pnpm install && pnpm test && pnpm build   # commit plugin.js with the source
```

CI runs both on every push, on Linux and macOS, and fails if the committed `plugin.js` is out of date.

Commits carry a DCO sign-off (`git commit -s`), as Buzz requires.

## Acknowledgments

- [Buzz](https://buzz.xyz/) by Block, whose `countdown-bot` example this bot's relay code is adapted from (Apache-2.0).
- [Google Meet REST API](https://developers.google.com/workspace/meet/api/guides/overview).
- [Hermes Agent](https://hermes-agent.nousresearch.com/) by Nous Research, whose official `google-meet` plugin can join the meetings this creates and take notes.
