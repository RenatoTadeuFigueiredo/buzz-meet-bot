<img align="right" src="icon.png" alt="" width="96">

# Meet Links for Buzz (plugin)

A Buzz desktop plugin that starts a Google Meet from the composer, **in your own Google account**. A community plugin, not made or endorsed by Google or Block.

<img src="demo/join-card.png" alt="A sent Google Meet link in Buzz, with the Join card below it" width="540">

- **Composer button.** Click the camera button: a meeting is created in your Google account and `Google Meet: https://meet.google.com/…` goes into your draft. You send it like any message, so it is signed by you and everyone can join, on desktop, mobile and web.
- **Join card.** Meet links in messages get a card; clicking it opens the meeting in your browser. Shown on Buzz versions that support link previews.
- **Settings → Meet Links.** Connect or disconnect your Google account.

The plugin holds no Google token. It runs the `buzz-meet` command on your computer, which keeps your sign-in in the macOS Keychain or the Linux Secret Service. Buzz's bundled GitHub plugin works the same way with `gh`.

## Setup

1. **Install `buzz-meet`**, prebuilt for macOS and Linux ([steps](../README.md#install-buzz-meet)), or with [Rust](https://rustup.rs):

   ```sh
   cargo install --git https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot --tag v0.1.0 --bin buzz-meet
   ```

2. **Get your organisation's OAuth client file.** In Google Cloud, enable the *Google Meet REST API* and create an OAuth client of type **Desktop app** (consent screen *Internal* for a Workspace organisation). Download its JSON. One client serves the whole organisation; each person signs in with their own account.

3. **Add the plugin.** In Buzz, **Settings → Plugins → Add**, then this repository with folder `plugin`. Buzz shows that the plugin may start `buzz-meet create`, `status`, `auth` and `logout`, and nothing else.

4. **Connect.** **Settings → Meet Links**, give the client file's path (`~/…` works), choose **Connect Google account** and sign in in your browser.

## Access it asks for

| Declared in `manifest.json` | Used for |
|---|---|
| Process `buzz-meet create` | The composer button |
| Process `buzz-meet status` | Settings: which account is connected |
| Process `buzz-meet auth` | Settings: Connect (opens your browser) |
| Process `buzz-meet logout` | Settings: Disconnect (revokes at Google) |

No network origins, files, MCP or agent hooks. The Google calls happen in `buzz-meet`.

## Platforms

The Buzz desktop app on macOS and Linux. Windows needs `buzz-meet` support for the Windows credential store, which is not built yet. Buzz mobile and web don't run plugins; people there can join links others send, and a channel can also run [`meet-bot`](../README.md) for `/meet` from any client.

## Development

Built from Buzz's [plugin template](https://github.com/block/buzz-plugins/tree/main/template), with Node 24 and pnpm:

```sh
pnpm install
pnpm test     # unit tests (node --test)
pnpm build    # type-checks, then writes plugin.js
```

Commit `plugin.js` with the source: Buzz runs the built file. Before a release, run Buzz's listing check from a checkout of [block/buzz-plugins](https://github.com/block/buzz-plugins): `pnpm run check-plugin /path/to/plugin`.
