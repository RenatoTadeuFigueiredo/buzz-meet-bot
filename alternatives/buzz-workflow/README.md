# Buzz workflow + Apps Script

1. Create an Apps Script project with [`../apps-script/Code.gs`](../apps-script/Code.gs) and
   [`../apps-script/appsscript.json`](../apps-script/appsscript.json).
2. Link it to a standard Google Cloud project and enable the Google Meet REST API.
3. Add the script property `BUZZ_SECRET` with a long random value.
4. Deploy → New deployment → Web app; copy the `/exec` URL.
5. Test: `curl -L -X POST -H 'Content-Type: application/json' -d '{"secret":"<value>"}' <exec URL>`
   must print a `https://meet.google.com/...` link.
6. In each Buzz channel, create a workflow from [`meet.yaml`](meet.yaml) with your URL and secret.

How it works, from Buzz's source: `call_webhook` stores `{status, body}` (body as raw text,
10-second timeout) and `send_message` can use `{{steps.meet.output.body}}`.
If Buzz PR [#6786](https://github.com/block/buzz/pull/6786) is merged, replace the
`message_posted` trigger with `on: slash_command` / `command: meet`.
