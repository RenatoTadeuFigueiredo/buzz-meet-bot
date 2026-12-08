# Draft comment for block/buzz PR #6786 (not yet posted)

---

+1 for this. A concrete use case: we want `/meet` in a channel to post a Google Meet link everyone can click. Today the only options are a `message_posted` trigger with a `trigger_text == "/meet"` filter plus `call_webhook`, or an external bot. A first-class `slash_command` trigger with `{{trigger.args}}` (for example `/meet Sprint review`) would make this a few lines of workflow YAML.

For reference, the external-bot version is here: https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot
