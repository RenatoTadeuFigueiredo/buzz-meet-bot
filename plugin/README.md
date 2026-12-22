<img align="right" src="icon.png" alt="" width="96">

# Meet Links for Buzz

A plugin for the Buzz desktop app that starts a Google Meet from the composer, in your own Google account. It's a community plugin; Google and Block have nothing to do with it.

<img src="demo/join-card.png" alt="A sent Google Meet link in Buzz, with the Join card below it" width="540">

What it adds:

- A camera button in the composer. Click it and a meeting is created in your Google account, then `Google Meet: https://meet.google.com/…` is sent to the conversation as your own message (as a reply if you're in a thread). Anyone there can join, from desktop, mobile or web. If Buzz doesn't let the plugin send in that conversation, the link lands in your draft instead.
- A Join card under Meet links in messages. Clicking it opens the meeting in your browser. It shows up on Buzz versions that support link previews.
- A card in **Settings → Meet Links** to connect or disconnect your Google account, and to choose what your meetings start automatically: a transcript and notes by Gemini (on unless you turn them off) and a video recording (off unless you turn it on). Google Meet tells everyone in the call. These features need a Google Workspace plan that includes them.

The plugin doesn't hold any Google token. It runs the `buzz-meet` command on your computer, which keeps your sign-in in the macOS Keychain or the Linux Secret Service. Buzz's bundled GitHub plugin does the same with `gh`.

## Setup

1. Install `buzz-meet`. There are prebuilt binaries for macOS, Linux and Windows ([steps](../README.md#install-buzz-meet)), or you can build it with [Rust](https://rustup.rs):

   ```sh
   cargo install --git https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot --tag v0.2.0 --bin buzz-meet
   ```

2. Get your organisation's OAuth client file. In Google Cloud, enable the Google Meet REST API and create an OAuth client of type **Desktop app** (with an Internal consent screen, for a Workspace organisation), then download its JSON. One client is enough for the whole organisation, since everyone signs in with their own account.

3. Add the plugin. In Buzz, open **Settings → Plugins → Add** and give it this repository with the folder `plugin`. Buzz will show that the plugin may run `buzz-meet create`, `status`, `auth`, `logout` and `settings`, and nothing else.

4. Connect. In **Settings → Meet Links**, type the path to the client file (`~/Downloads/…` is fine, and so is what "Copy as path" gives you on Windows), choose **Connect Google account** and sign in in your browser.

## Access it asks for

| Declared in `manifest.json` | Used for |
|---|---|
| Process `buzz-meet create` | The composer button |
| Process `buzz-meet status` | Settings: which account is connected |
| Process `buzz-meet auth` | Settings: Connect (opens your browser) |
| Process `buzz-meet logout` | Settings: Disconnect (revokes access at Google) |
| Process `buzz-meet settings` | Settings: whether your meetings start a transcript, notes by Gemini or a video recording automatically |

It asks for no network origins, files, MCP or agent hooks. All the Google calls happen inside `buzz-meet`.

## Platforms

It runs in the Buzz desktop app on macOS, Linux and Windows. Windows needs `buzz-meet` 0.3.0 or newer. Buzz mobile and web don't run plugins, but people there can still open the links others send, and a channel can also run [`meet-bot`](../README.md#meet-bot) so `/meet` works from any client.

## Development

The plugin is built from Buzz's [plugin template](https://github.com/block/buzz-plugins/tree/main/template), with Node 24 and pnpm:

```sh
pnpm install
pnpm test     # unit tests (node --test)
pnpm build    # type-checks, then writes plugin.js
```

Buzz runs the built file, so commit `plugin.js` together with the source. Before a release, run Buzz's listing check from a checkout of [block/buzz-plugins](https://github.com/block/buzz-plugins): `pnpm run check-plugin /path/to/plugin`.
