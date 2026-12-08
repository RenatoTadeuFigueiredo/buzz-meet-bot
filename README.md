# buzz-meet-bot

A small bot for [Buzz](https://buzz.xyz/) that answers `!meet` or `/meet` in a channel with a fresh Google Meet link that everyone in the channel can click to join.

```text
alice:    /meet Sprint review
Meet Bot: Google Meet for "Sprint review": https://meet.google.com/abc-defg-hij — click to join.
```

Buzz has no Google Meet integration and no custom slash commands yet (see [Status](#status)). This bot fills the gap from outside Buzz, using the same relay protocol as Buzz's own [`countdown-bot`](https://github.com/block/buzz/tree/main/examples/countdown-bot) example.

## How it works

1. The bot connects to the Buzz relay over WebSocket, authenticates (NIP-42) and joins the configured channels as a `bot` member.
2. It listens for channel messages (kind 9) that start with `!meet` or `/meet`, or that mention the bot with the word `meet` (`@Meet Bot meet design sync`).
3. It calls the Google Meet REST API [`spaces.create`](https://developers.google.com/workspace/meet/api/reference/rest/v2/spaces/create) and posts the returned `meetingUri` to the channel, mentioning the person who asked.
4. A second request in the same channel within `MEET_REUSE_SECONDS` (default 120) reuses the same link, so two people typing `/meet` at once land in one room.

### Who owns the meetings

Every meeting is created by the **single Google account** that authorised the bot (`meet-bot google-auth`), whoever typed `/meet`. That account is the meeting owner.

- Use a dedicated account in your Google Workspace (for example `meet-bot@your-company.com`), not a personal one.
- `MEET_ACCESS_TYPE=TRUSTED` (default) lets everyone in that Workspace organisation join without knocking. External guests knock, and nobody may be there to admit them.
- `MEET_ACCESS_TYPE=OPEN` lets anyone with the link join without knocking.

Creating meetings in each requester's own Google account is possible but needs per-user OAuth and token storage; it is not implemented.

## Setup

### 1. Google Cloud

1. In [Google Cloud Console](https://console.cloud.google.com/), create or pick a project and **enable the Google Meet REST API**.
2. Configure the **OAuth consent screen** (Internal, if you use Google Workspace) and add the scope `https://www.googleapis.com/auth/meetings.space.created`.
3. Create an **OAuth client ID** of type **Desktop app**. Note the client ID and secret.

### 2. Build

Requires Rust 1.88 or newer.

```bash
cargo build --release
```

### 3. Configure

```bash
cp .env.example .env
./target/release/meet-bot keygen          # prints BUZZ_BOT_PRIVATE_KEY=... and the bot's npub
./target/release/meet-bot google-auth     # opens a browser; prints GOOGLE_REFRESH_TOKEN=...
```

Fill `.env` with the relay URL, channel UUIDs, bot key and Google values. On a closed relay, add the bot's pubkey as a relay member first (or use `owner-attested` mode, below). For private channels, an admin must add the bot to the channel.

### 4. Run

```bash
./target/release/meet-bot run
```

The bot reconnects automatically with backoff if the relay connection drops.

For a server, use [`deploy/meet-bot.service`](deploy/meet-bot.service) (systemd) or the [`Dockerfile`](Dockerfile).

## Configuration

| Variable | Required | Default | Meaning |
|---|---|---|---|
| `BUZZ_RELAY_URL` | No | `ws://localhost:3000` | Relay WebSocket URL |
| `BUZZ_CHANNEL_IDS` | Yes | — | Comma-separated channel UUIDs (`BUZZ_CHANNEL_ID` also accepted) |
| `BUZZ_BOT_PRIVATE_KEY` | Yes | — | Bot key, nsec or hex |
| `BUZZ_BOT_AUTH_MODE` | No | `standalone` | `standalone` or `owner-attested` |
| `BUZZ_AUTH_TAG` / `BUZZ_OWNER_PRIVATE_KEY` | For `owner-attested` | — | NIP-OA owner attestation, as in `countdown-bot` |
| `GOOGLE_CLIENT_ID` | Yes | — | OAuth Desktop client ID |
| `GOOGLE_CLIENT_SECRET` | Yes | — | OAuth Desktop client secret |
| `GOOGLE_REFRESH_TOKEN` | Yes | — | From `meet-bot google-auth` |
| `MEET_ACCESS_TYPE` | No | `TRUSTED` | `OPEN`, `TRUSTED` or `RESTRICTED` |
| `MEET_REUSE_SECONDS` | No | `120` | Window in which repeated requests reuse the last link |

Variables already set in the environment take precedence over `.env`.

### Owner-attested mode

As in `countdown-bot`: the bot signs with its own key, and its auth event carries a NIP-OA tag signed by an owner who is already a relay member. The relay needs `BUZZ_ALLOW_NIP_OA_AUTH=true`.

## Security notes

- `.env` holds the bot's Nostr key and a Google refresh token. Keep it out of git (it is in `.gitignore`) and readable only by the bot user.
- The refresh token can only create Meet spaces (`meetings.space.created` scope). Revoke it at [myaccount.google.com/permissions](https://myaccount.google.com/permissions).
- The bot ignores its own messages and messages older than its start time.

## Status

- Not yet tested against a live Buzz relay or Google project. Unit tests cover command parsing, PKCE and configuration.
- Buzz PR [#6786](https://github.com/block/buzz/pull/6786) (user-defined slash command workflows) and issue [#10008](https://github.com/block/buzz/issues/10008) (agent media sessions) may later offer native alternatives.
- [`alternatives/`](alternatives/) has a no-server option (Buzz workflow + Google Apps Script).
- Background research: [`docs/research.md`](docs/research.md).

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Commits need a DCO sign-off (`git commit -s`), matching Buzz's contribution rules.

## License

Apache-2.0. Relay connection code is adapted from Buzz's `examples/countdown-bot` (Apache-2.0, © Block, Inc.).
