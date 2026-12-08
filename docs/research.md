---
title: "Buzz + Google Meet — Integration Options"
author: "Renato Figueiredo"
date: "8 December 2026"
---

# Buzz + Google Meet — Integration Options

*As of 8 December 2026 · Prepared by Renato Figueiredo*

## Summary

Buzz has no Google Meet integration and no custom slash commands today, and no one has published one on GitHub. A `/meet`-style command can still be built with a Buzz workflow that calls a small Google Apps Script, which creates a Meet space and returns its link to the channel. This is a design based on Buzz's source code and Google's documentation; it has not been tested end to end.

## What exists today

| Item | Status | Source |
|---|---|---|
| Google Meet integration in Buzz | None in code, docs or issues | [github.com/block/buzz](https://github.com/block/buzz) |
| Custom slash commands in Buzz | Open feature requests | [#6785](https://github.com/block/buzz/issues/6785), [#5700](https://github.com/block/buzz/issues/5700), [#8845](https://github.com/block/buzz/issues/8845) |
| Buzz workflows: message trigger with filter | Available | [schema.rs](https://github.com/block/buzz/blob/main/crates/buzz-workflow/src/schema.rs) |
| Buzz workflows: `call_webhook` returning the response | Available; output is `{status, body}` with the body as raw text, 10-second timeout | [executor.rs](https://github.com/block/buzz/blob/main/crates/buzz-workflow/src/executor.rs) |
| Buzz workflows: templates in messages | `{{trigger.X}}` and `{{steps.ID.output.X}}` | [executor.rs](https://github.com/block/buzz/blob/main/crates/buzz-workflow/src/executor.rs) |
| Google Meet REST API `spaces.create` | Returns a `meetingUri` immediately | [Meet API: manage meeting spaces](https://developers.google.com/workspace/meet/api/guides/manage-meeting-spaces) |
| Google Calendar API with `conferenceData` | Creates a Meet link tied to a calendar event; may return `pending` first | [Calendar API announcement](https://gsuite-developers.googleblog.com/2017/12/hangouts-meet-now-available-in-google.html) |

## Prior work and requests on GitHub

Searched on 8 December 2026 across Buzz issues and pull requests (all states), GitHub repositories and GitHub code. No one has published a Buzz + Google Meet integration, and no issue asks for one directly. Related work:

| Item | What it is | Status | Relevance |
|---|---|---|---|
| [Buzz PR #6786](https://github.com/block/buzz/pull/6786) — user-defined slash command macros | Adds a `slash_command` workflow trigger, with `{{trigger.args}}` for the text after the command | Open since 25 Aug 2026; no reviews | If merged, `/meet` becomes a real slash command instead of a message filter |
| [Buzz issue #6785](https://github.com/block/buzz/issues/6785) — slash-command workflow macros | The feature request behind PR #6786 | Open; no comments | Place to signal demand |
| [Buzz issue #6384](https://github.com/block/buzz/issues/6384) — video in huddles | Native video request; lists "keep using Zoom/Meet/Jitsi alongside Buzz" as the current workaround | Open since 20 Aug 2026; 5 comments | Native video would reduce the need for Meet |
| [Buzz issue #10008](https://github.com/block/buzz/issues/10008) — agent media sessions | Proposes a standard way for an external service to announce a live audio/video room in a channel | Open since 29 Nov 2026; no comments | Closest design to a Meet room announced in a channel |
| [Buzz issue #3227](https://github.com/block/buzz/issues/3227) — app-integration agents | RFC for installing an agent that carries an app's own tools and scoped credentials | Open; 2 comments | Would allow a packaged "Meet agent" |
| [Buzz PR #1382](https://github.com/block/buzz/pull/1382) — Google Calendar integration | Desktop OAuth to Google Calendar, events in the sidebar | Closed for inactivity on 25 Jul 2026, not merged | Shows interest in Google integrations; no Meet link creation |
| [Hermes google-meet plugin](https://github.com/NousResearch/hermes-official-plugins/tree/main/google-meet) (official) | Lets the Hermes agent join a given Meet URL, transcribe captions and speak in the call | Official plugin, v0.4.0; several open bug reports | Does not create meetings; complements a `/meet` link by sending a note-taking agent into the call |

## Options compared

| Option | How it works | Effort | Limits |
|---|---|---|---|
| A. Fixed link per channel | A recurring Google Calendar event per channel; its Meet link pinned in the channel topic or canvas | Minutes, no code | Same room every time; no per-meeting link |
| B. Buzz workflow + Apps Script | Typing `/meet` triggers a workflow that calls an Apps Script web app, which creates a Meet space and returns the link; the workflow posts it to the channel | About 1 hour | One workflow per channel; untested redirect handling (see Risks) |
| C. Hermes skill | Hermes, already connected to Buzz, gets a skill that creates a Meet space or Calendar event and posts the link when mentioned (for example `@hermes meet`) | Half a day | Triggered by a mention, not a bare `/meet`; depends on Hermes server credentials |

## Option B — step by step

### 1. Google side: Apps Script web app

1. Create a project at [script.google.com](https://script.google.com) with the company Google account.
2. Link it to a standard Google Cloud project and enable the **Google Meet REST API** there (Project Settings → Google Cloud Platform project).
3. In Project Settings → Script properties, add `BUZZ_SECRET` with a long random value.
4. Show the manifest (`appsscript.json`) and add the scopes:

```json
{
  "timeZone": "Australia/Sydney",
  "runtimeVersion": "V8",
  "oauthScopes": [
    "https://www.googleapis.com/auth/meetings.space.created",
    "https://www.googleapis.com/auth/script.external_request"
  ],
  "webapp": { "executeAs": "USER_DEPLOYING", "access": "ANYONE_ANONYMOUS" }
}
```

5. Paste this code in `Code.gs`:

```javascript
function doPost(e) {
  const secret = PropertiesService.getScriptProperties().getProperty('BUZZ_SECRET');
  const data = JSON.parse((e.postData && e.postData.contents) || '{}');
  if (!secret || data.secret !== secret) {
    return ContentService.createTextOutput('unauthorized');
  }
  const resp = UrlFetchApp.fetch('https://meet.googleapis.com/v2/spaces', {
    method: 'post',
    contentType: 'application/json',
    payload: JSON.stringify({ config: { accessType: 'TRUSTED' } }),
    headers: { Authorization: 'Bearer ' + ScriptApp.getOAuthToken() },
    muteHttpExceptions: true
  });
  if (resp.getResponseCode() !== 200) {
    return ContentService.createTextOutput('error ' + resp.getResponseCode());
  }
  return ContentService.createTextOutput(JSON.parse(resp.getContentText()).meetingUri);
}
```

6. Deploy → New deployment → Web app. Copy the URL (`https://script.google.com/macros/s/<id>/exec`).

`accessType: TRUSTED` lets people in the company's Google Workspace join without knocking; use `OPEN` if external guests must join without approval.

### 2. Buzz side: channel workflow

Create a workflow in each channel that should support `/meet`:

```yaml
name: Google Meet
description: Post a Google Meet link when someone types /meet
trigger:
  on: message_posted
  filter: 'trigger_text == "/meet"'
steps:
  - id: meet
    action: call_webhook
    url: https://script.google.com/macros/s/<id>/exec
    method: POST
    headers:
      Content-Type: application/json
    body: '{"secret":"<BUZZ_SECRET value>"}'
  - id: post
    if: 'str_contains(steps_meet_output_body, "https://meet.google.com/")'
    action: send_message
    text: 'Google Meet for this channel: {{steps.meet.output.body}}'
```

Everyone in the channel sees the message and clicks the same link to join.

### 3. Test

1. Run `curl -L -X POST -H 'Content-Type: application/json' -d '{"secret":"<value>"}' <web app URL>` and confirm it prints a `https://meet.google.com/...` link.
2. Type `/meet` in a Buzz channel and confirm the link is posted.

## Risks and open points

- **Redirects:** Apps Script web apps answer with a redirect to `script.googleusercontent.com`. Buzz's HTTP client must follow it for the link to come back; this is unverified. If it fails, host the same logic on a small HTTPS endpoint (for example a Cloud Run function) that answers directly.
- **Timeout:** Buzz webhooks time out after 10 seconds; Apps Script cold starts usually stay within this, but it is not guaranteed.
- **Secret in the workflow:** the secret sits in the workflow definition, visible to channel admins. Rotate it if someone leaves.
- **Workflow permissions:** Buzz flags `call_webhook` as a step that can send channel data outside the workspace, so the community owner may need to approve it.
- **Composer behaviour:** Buzz's desktop composer may treat `/` as the start of an agent command in future versions ([#5700](https://github.com/block/buzz/issues/5700)); a fallback trigger word such as `!meet` avoids the clash.
- **Maturity:** Buzz workflows are pre-1.0; approval gates are not finished and some actions are stubs.

## Sources

All pages read on 8 December 2026.

- Buzz repository: <https://github.com/block/buzz>
- Buzz workflow schema: <https://github.com/block/buzz/blob/main/crates/buzz-workflow/src/schema.rs>
- Buzz workflow executor: <https://github.com/block/buzz/blob/main/crates/buzz-workflow/src/executor.rs>
- Google Meet REST API, meeting spaces: <https://developers.google.com/workspace/meet/api/guides/manage-meeting-spaces>
- Google Meet REST API, `spaces.create`: <https://developers.google.com/workspace/meet/api/reference/rest/v2/spaces/create>
- Google Calendar API with Meet: <https://gsuite-developers.googleblog.com/2017/12/hangouts-meet-now-available-in-google.html>
- Google Meet link creation (third-party write-up): <https://brandonwie.dev/posts/google-meet-link-creation>
- Hermes Buzz setup: <https://github.com/NousResearch/hermes-agent/blob/main/website/docs/user-guide/messaging/buzz.md>
- Buzz pull requests and issues cited: <https://github.com/block/buzz/pull/6786>, <https://github.com/block/buzz/issues/6785>, <https://github.com/block/buzz/issues/6384>, <https://github.com/block/buzz/issues/10008>, <https://github.com/block/buzz/issues/3227>, <https://github.com/block/buzz/pull/1382>
- Hermes google-meet plugin: <https://github.com/NousResearch/hermes-official-plugins/tree/main/google-meet>
