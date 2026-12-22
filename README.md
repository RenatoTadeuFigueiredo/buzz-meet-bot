<p align="center">
  <img alt="buzz-meet" src="docs/images/logo.svg" width="120">
</p>

<h1 align="center">buzz-meet</h1>
<p align="center">Start a Google Meet from a Buzz conversation. Everyone gets the link, and the meeting belongs to whoever asked for it.</p>

<p align="center">
  <a href="https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot/actions/workflows/ci.yml"><img src="https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/status-lab-orange" alt="Status: lab">
  <img src="https://img.shields.io/badge/license-Apache--2.0-blue" alt="Apache-2.0">
</p>

<p align="center">
  <a href="#how-it-works">How it works</a> ·
  <a href="#buzz-desktop-plugin">Plugin</a> ·
  <a href="#buzz-meet-cli">CLI</a> ·
  <a href="#meet-bot">meet-bot</a> ·
  <a href="docs/design/per-user-meetings.md">Design</a> ·
  <a href="#status">Status</a>
</p>

---

<p align="center">
  <img src="docs/images/overview.svg" alt="From the desktop plugin, the person's own buzz-meet CLI creates the meeting in their Google account and the link is sent as their message. From mobile or web, meet-bot creates it with a shared account and posts the link" width="900">
</p>

[Buzz](https://buzz.xyz/) huddles are voice only for now. When a conversation needs video or a shared screen, someone opens Google Meet, creates a room and pastes the link by hand. This project does that from inside Buzz.

There are two parts:

- **Meet Links**, a plugin for the Buzz desktop app. You click a camera button in the composer, a meeting is created in your own Google account and its link is posted to the conversation as your message.
- **meet-bot**, a small bot for channels where people use Buzz on mobile or web, which can't run plugins. It answers `/meet` with a link from a shared Google account.

## How it works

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
        P->>B: click the camera button
        B->>L: buzz-meet create
        L->>G: spaces.create, as the person
        G-->>L: meetingUri
        L-->>B: JSON with the link
        B->>C: link sent as the person's message
        Note over C: plugin users also see a Join card
    else any client, with meet-bot
        P->>C: "/meet Sprint review"
        C->>S: message event
        S->>G: spaces.create, as the shared account
        G-->>S: meetingUri
        S->>C: Google Meet for Sprint review, with the link
    end
```

The plugin never touches a Google token. It runs `buzz-meet`, a command line tool on your computer that keeps your Google sign-in in the system keychain. Buzz's own GitHub plugin works the same way with `gh`. The reasoning behind this, and the options I ruled out, are in the [design notes](docs/design/per-user-meetings.md).

## Buzz desktop plugin

<img align="right" src="plugin/icon.png" alt="" width="72">

With Meet Links installed, the composer gets a camera button. Clicking it creates a meeting in your Google account and sends `Google Meet: <link>` to the conversation (as a reply when you're in a thread). You are the host, so you can admit guests and the meeting shows up in your own Meet history. Meet links in messages get a Join card, and **Settings → Meet Links** connects or disconnects your Google account.

Meet Links is a community plugin. Google and Block have nothing to do with it.

<img src="plugin/demo/join-card.png" alt="A sent Google Meet link in Buzz, with the plugin's Join card below it" width="540">

To install it:

1. [Install `buzz-meet`](#install-buzz-meet). You can connect your Google account now with `buzz-meet auth`, or later from Settings.
2. In Buzz, go to **Settings → Plugins → Manage plugins → Add** and give it this repository with the folder `plugin`. You can also **Browse** to the `plugin/` folder of a local checkout.
3. Buzz shows what the plugin is allowed to do: run `buzz-meet create`, `status`, `auth`, `logout` and `settings`, and nothing else.

More about the plugin, including platforms and development, is in [`plugin/README.md`](plugin/README.md).

## `buzz-meet` CLI

`buzz-meet` creates meetings in your own Google account. The plugin calls it, and you can also use it on its own.

### Install buzz-meet

There are prebuilt binaries for macOS and Linux in [Releases](https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot/releases):

```sh
V=v0.2.0
T=aarch64-apple-darwin   # Intel Mac: x86_64-apple-darwin. Linux: x86_64-unknown-linux-gnu or aarch64-unknown-linux-gnu
curl -fsSL "https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot/releases/download/$V/buzz-meet-$V-$T.tar.gz" | tar -xz
sudo install "buzz-meet-$V-$T/buzz-meet" /usr/local/bin/
```

On Windows, from 0.3.0, run this in PowerShell. It puts the program in `.local\bin` in your user folder, which is the first place Buzz looks, so there is no `PATH` to change:

```powershell
$V = "v0.3.0-rc.1"
$N = "buzz-meet-$V-x86_64-pc-windows-msvc"
Invoke-WebRequest "https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot/releases/download/$V/$N.zip" -OutFile "$env:TEMP\$N.zip"
Expand-Archive "$env:TEMP\$N.zip" "$env:TEMP" -Force
New-Item -ItemType Directory -Force "$HOME\.local\bin" | Out-Null
Copy-Item "$env:TEMP\$N\buzz-meet.exe" "$HOME\.local\bin\"
```

The program is not signed. If you download the zip with the browser instead, Windows may warn you the first time you open it.

Each release has a `SHA256SUMS` file to check the download against. If you have Rust, this works too: `cargo install --git https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot --tag v0.2.0 --bin buzz-meet`.

### Use

```bash
buzz-meet auth --client-file ~/Downloads/client_secret_….json   # once: sign in through the browser
buzz-meet create --topic "Sprint review"
```

```json
{"type":"buzz.meet/v1","provider":"google-meet","meetingUri":"https://meet.google.com/abc-defg-hij","topic":"Sprint review","accessType":"TRUSTED","transcription":true,"smartNotes":true,"recording":false,"notice":null,"owner":"ana@example.com"}
```

| Command | What it does |
|---|---|
| `buzz-meet auth` | Signs in through the browser (loopback with PKCE). Takes `--client-file`, or `--client-id` and `--client-secret` |
| `buzz-meet create` | Creates a meeting. Options: `--topic`, `--access open\|trusted\|restricted`, and `--transcribe`, `--notes`, `--record` (each also takes `=off`) for this meeting only |
| `buzz-meet settings` | Shows what your meetings start automatically, and the file that holds it. Change it with `--transcribe on\|off`, `--notes on\|off`, `--record on\|off` |
| `buzz-meet status` | Shows which Google account is connected |
| `buzz-meet logout` | Revokes access at Google and deletes the keychain entry |

Running `auth` again replaces the connection, and the old one is revoked at Google.

### Transcript, notes and recording

A meeting can start a transcript, notes by Gemini and a video recording automatically when the call begins. Google Meet shows its own notice to everyone in the call, and the files go to the Google Drive of the person who created the meeting.

From 0.2.0 the transcript and the notes are on unless you turn them off, and the video recording is off unless you turn it on. Each person chooses in **Settings → Meet Links** in Buzz or with `buzz-meet settings`. The first meeting you create after updating tells you so, once.

Every meeting says on or off for each of the three, so a switch that is off also turns off a default your organisation set to on.

The choice is kept in `~/.config/buzz-meet/settings.json` on that computer. It holds no secrets. On Linux `XDG_CONFIG_HOME` moves it; on macOS and Windows it does not, because Buzz would not see a variable set in your shell profile. If the file cannot be read, `buzz-meet create` stops instead of falling back to the defaults, since the defaults turn a transcript on. Delete the file, or set all three with `buzz-meet settings`.

These features need a Google Workspace plan that includes them. When Google refuses the request, `buzz-meet` creates the meeting without any of them and says so in `notice`, which the plugin shows. That fallback has unit tests only: it has not been seen against a real account without these features, and it does not yet try the three one by one.

Output is JSON unless you pass `--format text`, which prints a plain line (just the link, for `create`). Errors go to stderr as `{"error","message","retryable"}` with exit code 1 for usage, 2 for network or Google, 3 when you're not connected or the sign-in expired, and 4 for anything else. That's the same contract as Buzz's own `buzz` CLI.

The client file is an OAuth client of type **Desktop app**, downloaded from Google Cloud. An organisation creates one (with an **Internal** consent screen) and shares the file with its people. Everyone then signs in with their own account.

Your sign-in is kept in the macOS Keychain, on Linux in the Secret Service keyring (gnome-keyring or KWallet), or on Windows in the Credential Manager. It is never written to a file.

After you update `buzz-meet` on macOS, the Keychain asks once whether the new version may read your sign-in. If the plugin reports a keychain error instead, run `buzz-meet status` in Terminal and choose **Always Allow**.

## meet-bot

`meet-bot` is for people on Buzz mobile and web, where plugins don't run. You add it to a channel and it answers `!meet`, `/meet` or `@Meet Bot meet`, optionally with a topic, by posting a Meet link and mentioning whoever asked. If two people ask in the same channel within two minutes, they both get the same link. Its meetings belong to one shared Google account, so pick a dedicated one such as `meet-bot@your-company.com`.

It uses the same relay protocol, auth modes (standalone and owner-attested NIP-OA) and layout as Buzz's [`countdown-bot`](https://github.com/block/buzz/tree/main/examples/countdown-bot) example, on top of [`buzz-sdk`](https://github.com/block/buzz/tree/main/crates/buzz-sdk).

To set it up you need a Buzz community, a Google Cloud project with the Google Meet REST API enabled, an OAuth client of type Desktop app, and Rust 1.88 or newer.

```bash
cargo build --release
cp .env.example .env

./target/release/meet-bot keygen        # prints BUZZ_BOT_PRIVATE_KEY=... and the bot's npub
./target/release/meet-bot google-auth   # opens a browser, prints GOOGLE_REFRESH_TOKEN=...
```

Put the relay URL, the channel UUIDs and those two values in `.env`, then start it with `./target/release/meet-bot run` and try `/meet Sprint review` in one of the channels. For a server there's a systemd unit in [`deploy/meet-bot.service`](deploy/meet-bot.service) and a [`Dockerfile`](Dockerfile).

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
| `MEET_REUSE_SECONDS` | `120` | How long repeated requests share one link |

## Repository layout

| Path | What |
|---|---|
| [`src/bin/meet-bot.rs`](src/bin/meet-bot.rs) | The relay bot (`buzz.rs`, `commands.rs`, `config.rs`) |
| [`src/bin/buzz-meet.rs`](src/bin/buzz-meet.rs) | The per-person CLI (`keystore.rs` for the keychain, `settings.rs` for what meetings start automatically) |
| [`src/google.rs`](src/google.rs) | Google OAuth (PKCE, refresh, revoke) and Meet `spaces.create`, shared by both |
| [`plugin/`](plugin/) | The Meet Links plugin, in TypeScript, built from Buzz's plugin template |
| [`docs/design/per-user-meetings.md`](docs/design/per-user-meetings.md) | Why meetings belong to the person who asks, and how |
| [`docs/research.md`](docs/research.md) | What Buzz, Google and Hermes offered when this started, with sources |
| [`docs/upstream/`](docs/upstream/) | Drafts for the Buzz project, not posted yet |
| [`alternatives/`](alternatives/) | A version with no server: a Buzz workflow plus Google Apps Script |
| [`deploy/`](deploy/), [`Dockerfile`](Dockerfile) | Running the bot on a server |

## Following Buzz's conventions

I'd like Buzz to be able to adopt any of this without rework, so the code follows [block/buzz](https://github.com/block/buzz) wherever it applies:

| Buzz convention | Here |
|---|---|
| `clippy.toml` bans (raw `reqwest` clients, unbounded channels, blocking sleeps, `dbg!`/`todo!`) | The same file, copied as is |
| Outbound HTTP through `buzz_core::http::client_builder()` (timeouts, no redirects) | Used for every Google call |
| Pinned toolchain (`rust-toolchain.toml`), edition 2021, MSRV 1.88 | Same values |
| `buzz-cli`: clap, JSON output, JSON errors, exit codes 1/2/3/4 | Same contract in `buzz-meet` |
| `buzz-cli`: secrets in the OS keychain with `keyring =3.6.3`, never in files | Same crate, version and features |
| No `unsafe`, no `unwrap`/`expect` in production code, docs on public API (`missing_docs`) | Enforced |
| Plugins: Buzz's template (Vite, classic JSX, `@buzz/author` types, Node 24), access declared per process, optional services detected at run time | Same, and `check-plugin` from block/buzz-plugins passes |
| DCO sign-off, Conventional Commits, Apache-2.0 | Same |

## Status

This is a lab project, not a product.

What has been tried for real, on macOS with a Google Workspace account (Internal OAuth client) and Buzz desktop 1.0.11 in a test community:

- `buzz-meet auth` and `create`: browser sign-in, Keychain storage, and a live Meet room owned by the person who signed in.
- The plugin: the camera button created a meeting and sent the link to the conversation, both in a channel and inside a thread, and clicking the Join card opened the meeting in the browser.
- Transcript, notes and recording (15 December 2026, same account): all three started automatically with Meet's notice, with the sign-in scope the plugin already had, and the files arrived by email. The switches in Settings kept their state, and the camera button followed them.

Not tried yet: `meet-bot` against a live Buzz relay, anything on Linux, and the sign-in and the plugin on a real Windows computer. Windows support is new in 0.3.0: CI builds and tests it on Windows, including the Credential Manager.

[v0.2.0](https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot/releases/tag/v0.2.0) is out with prebuilt binaries for macOS and Linux. Next up is a listing in the [Buzz plugin directory](https://github.com/block/buzz-plugins).

One known gap: Buzz's Settings shows a generic icon for every plugin that doesn't ship with the app, so the plugin's `icon.png` is packaged but not shown there yet.

Related Buzz work: slash command workflows ([#6786](https://github.com/block/buzz/pull/6786)), agent media sessions ([#10008](https://github.com/block/buzz/issues/10008)) and video in huddles ([#6384](https://github.com/block/buzz/issues/6384)).

## Development

```bash
# Rust: meet-bot and buzz-meet
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

# Plugin (Node 24, pnpm)
cd plugin && pnpm install && pnpm test && pnpm build   # commit plugin.js along with the source
```

CI runs the Rust checks on Linux, macOS and Windows and the plugin's on Linux for every push, and fails if the committed `plugin.js` doesn't match the source.

Commits need a DCO sign-off (`git commit -s`), as in Buzz.

## Acknowledgments

- [Buzz](https://buzz.xyz/) by Block. The bot's relay code is adapted from its `countdown-bot` example (Apache-2.0).
- The [Google Meet REST API](https://developers.google.com/workspace/meet/api/guides/overview).
- [Hermes Agent](https://hermes-agent.nousresearch.com/) by Nous Research, whose `google-meet` plugin can join these meetings and take notes.
