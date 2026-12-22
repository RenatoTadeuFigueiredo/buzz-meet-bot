# Design: meetings owned by the person who asked

*Status: phases 1 and 2 built and tried in the Buzz desktop app · 9 December 2026*

## Goal

When someone asks for a meeting in a Buzz channel, the Google Meet space is created **in that person's own Google account**. They are the host: they can admit guests, the meeting shows in their Meet history, and nothing depends on a shared account.

The design should be reusable by Buzz without Block having to merge or host anything, and adoptable into Buzz itself later if Block wants it.

## Constraints

- **No central token store.** Holding every user's Google refresh token on one server is the riskiest part of any per-user design.
- **Buzz-native.** Use Buzz's own extension points rather than a parallel system.
- **Works without Block's involvement.** Anyone can install it; Block can adopt it later.
- **Graceful fallback** for clients that cannot run it (mobile, web).

## What exists today

Searched on 8 December 2026: the official plugin index ([block/buzz-plugins](https://github.com/block/buzz-plugins), 4 plugins), every repository tagged `buzz-plugin`, two community plugin collections, GitHub code search for plugin manifests and code mentioning Meet, Zoom or the Meet API, and Buzz issues and pull requests. **No Buzz plugin, bot or workflow creates meetings.** Hermes' official `google-meet` plugin joins meetings but does not create them.

Two findings shape the design:

1. **Buzz desktop plugins** ([plugin docs](https://github.com/block/buzz-app/blob/main/docs/plugins.md), [authoring guide](https://github.com/block/buzz-app/blob/main/docs/plugin-authoring-guide.md)) run inside each person's app. They can add composer accessories (`conversation.registerAccessory`), render structured message cards (`registerMessage`, via a `message-data` tag), preview links (`registerLinkPreview`), add Settings cards, and run declared local processes and commands (`manifest.host`).
2. **The bundled GitHub plugin keeps no token.** It declares `gh` as a host process and lets the person's own signed-in GitHub CLI do the authenticated work ([manifest](https://github.com/block/buzz-app/blob/main/src/bundled/github/manifest.json)). The credential stays in the OS keychain, owned by the person.

## Options

| | A. Shared bot (v1, built) | B. Bot with per-user OAuth | C. Desktop plugin + local CLI (proposed) |
|---|---|---|---|
| Meeting owner | One shared Google account | The requester | The requester |
| Where tokens live | Bot server (one token) | Bot server (one per user) | Each person's OS keychain |
| Infrastructure | Bot process | Bot + public HTTPS callback + encrypted token store | None |
| Works on mobile and web | Yes | Yes | No (desktop plugins only) |
| Path into Buzz | `examples/` proposal | Hard: Buzz would host user credentials | Plugin index listing; optional bundling later |
| Follows a Buzz precedent | `countdown-bot` | None | Bundled GitHub plugin (`gh`) |

**Proposal:** build C, keep A as the fallback for mobile and web. Do not build B.

## How C works

### First use: connect Google

```mermaid
sequenceDiagram
    autonumber
    actor P as Person
    participant S as Buzz Settings (plugin card)
    participant CLI as buzz-meet CLI (local)
    participant G as Google OAuth
    participant K as OS keychain

    P->>S: Connect Google account
    S->>CLI: spawn "buzz-meet auth"
    CLI->>G: open browser (loopback redirect + PKCE)
    P->>G: sign in, consent to "create Meet spaces"
    G-->>CLI: authorization code
    CLI->>G: exchange code for refresh token
    CLI->>K: store refresh token
    CLI-->>S: connected as person@company.com
```

### Every meeting

```mermaid
sequenceDiagram
    autonumber
    actor P as Person
    participant C as Composer (plugin button)
    participant CLI as buzz-meet CLI (local)
    participant M as Google Meet API
    participant R as Buzz relay
    actor T as Teammates

    P->>C: click the Meet Links camera button
    C->>CLI: run "buzz-meet create"
    CLI->>M: spaces.create (person's own token)
    M-->>CLI: meetingUri
    CLI-->>C: {"type": "buzz.meet/v1", "meetingUri": "...", "owner": "person@company.com"}
    C->>R: "Google Meet: link", sent as the person
    R-->>T: message in channel
    T->>T: Join card with the plugin, plain link without it
```

### Components

| Component | Language | Role |
|---|---|---|
| `buzz-meet` CLI | Rust (this crate, built) | `auth`, `create`, `status`, `logout`, `settings`; JSON output; refresh token in the OS keychain; what meetings start automatically in a plain settings file |
| Buzz plugin `io.github.renatotadeufigueiredo.buzz-meet` | TypeScript (plugin API, built) | Composer tool button, Settings card, link preview (Join card) for `meet.google.com` |
| `meet-bot` | Rust (this crate, built) | Fallback: answers `!meet` from mobile and web with the shared account |

The Google code in `src/google.rs` (token refresh, PKCE loopback flow, `spaces.create`) is shared by the CLI and the bot.

### Message format

The message is the plain text `Google Meet: <link>`, sent as the person's own message. Every client can use it; clients with the plugin draw a Join card for the link. `buzz-meet create` prints a typed record (`"type": "buzz.meet/v1"`, provider, link, owner) that a future `message-data` card could carry.

If Buzz accepts agent media sessions ([#10008](https://github.com/block/buzz/issues/10008)), the same record maps onto its session-started event, and Buzz clients could show the meeting next to the huddle indicator.

## Security

- Each person's refresh token stays in their own OS keychain, scoped to `meetings.space.created` (create Meet spaces only). Revoke it with `buzz-meet logout` or at [myaccount.google.com/permissions](https://myaccount.google.com/permissions).
- No server holds user credentials.
- A meeting can start a transcript, notes by Gemini and a video recording automatically. Each person chooses in Settings (transcript and notes on, video recording off, unless changed), every meeting says on or off for each, and Google Meet shows its own notice to everyone in the call. The choice is in `~/.config/buzz-meet/settings.json`, which holds no secrets. A file that cannot be read stops `create` instead of falling back to defaults that are on.
- Buzz plugins are not sandboxed: installing one means trusting its author with the app and the machine. The plugin's declared host access is limited to the `buzz-meet` process.
- The CLI follows `buzz-cli`'s rules: `keyring =3.6.3`, never a file; HTTP through `buzz_core::http::client_builder()` (timeouts, no redirects, so a token is never replayed to a redirect target).
- **Google OAuth client.** An organisation creates its own OAuth client (Internal consent screen) and points the CLI at it. A single public client for everyone would need Google's app verification, which is not planned.

## Open questions to verify

1. **Posting from a plugin.** Settled: a composer tool gets the composer session, so the plugin sends the link with `session.messages.send` (or `reply` in a thread), as Buzz's GitHub plugin does for Resolve. The message is signed by the person. Hosts that don't offer sending get the link in the draft through `insertText`. No `message-data` tag is needed: the Join card comes from a link preview for `meet.google.com`.
2. **Command deadline.** Settled: the plugin uses `host.spawn` (no 5-second limit), as the GitHub plugin does for `gh`, with its own deadlines (45 s for `create`, 5.5 min for `auth`).
3. **A real `/meet` in the composer.** No plugin API for slash commands was found; the composer button covers it until Buzz offers one (see [#6786](https://github.com/block/buzz/pull/6786)).
4. **Windows.** Settled in 0.3.0: the CLI keeps the credentials in the Windows Credential Manager. Buzz ends everything a plugin's process started once that process exits, so the browser for the sign-in is opened by Explorer and not by `buzz-meet`. Explorer cuts a URL at about 260 characters, so it opens a short local address that redirects to Google.
5. **API stability.** The plugin API is a preview (`0.0.0-preview.2`) and may change between Buzz releases.

## Phases

| Phase | Delivers | Depends on |
|---|---|---|
| 1 ✅ | `buzz-meet` CLI: `auth`, `create`, `status`, `logout`, with keychain storage | This crate's Google code |
| 2 ✅ | Plugin MVP: composer button, Settings card, Join card | Phase 1 |
| 3 | Listing in the official plugin index (one line in `sources.txt`) | Phase 2, public repository |
| 4 | Map onto agent media sessions, if #10008 is accepted | Buzz maintainers |

## Path into Buzz

1. **Now, with no permission needed:** publish the plugin from this repository and list it in [block/buzz-plugins](https://github.com/block/buzz-plugins) (`sources.txt`).
2. **If Block wants it:** bundle the plugin in the app, the way GitHub is bundled. The code is Apache-2.0, like Buzz.
3. **Relay level, optional:** the `message-data` schema or #10008's session events make meetings first-class in every client.
