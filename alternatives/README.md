# Alternatives without running the bot

The bot in this repository is the recommended path. These alternatives need no
long-running process, at the cost of the limits listed below. Neither has been
tested end to end.

| Alternative | What it needs | Limits |
|---|---|---|
| Fixed link per channel | A recurring Google Calendar event per channel; pin its Meet link in the channel topic or canvas | Same room every time |
| [Buzz workflow + Apps Script](buzz-workflow/) | A Google Apps Script web app and one Buzz workflow per channel | Apps Script answers with a redirect that Buzz's webhook client must follow (unverified); 10-second webhook timeout; secret stored in the workflow definition |
