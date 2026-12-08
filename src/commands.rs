//! Pure command parsing: decides whether a channel message asks for a meeting.

/// A request for a Google Meet link, with an optional topic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeetRequest {
    /// Cleaned topic, if the person gave one.
    pub topic: Option<String>,
}

/// Commands accepted at the start of a message.
const PREFIX_COMMANDS: [&str; 2] = ["!meet", "/meet"];

/// Maximum topic length echoed back into the channel.
const MAX_TOPIC_CHARS: usize = 120;

/// `!meet` / `/meet` at the start of the message, optionally followed by a topic.
///
/// `!meeting` or `/meetup` do not match: the command must be a whole word.
pub fn prefix_command(content: &str) -> Option<MeetRequest> {
    let trimmed = content.trim_start();
    let (first, rest) = split_first_word(trimmed);
    let is_command = PREFIX_COMMANDS
        .iter()
        .any(|cmd| first.eq_ignore_ascii_case(cmd));
    is_command.then(|| MeetRequest {
        topic: clean_topic(rest),
    })
}

/// `@Meet Bot meet [topic]` — only used when the message tags the bot's pubkey.
///
/// The bot's own mention text (`@Meet Bot`) is skipped, so the word "Meet" in
/// the bot's name is not mistaken for the command.
pub fn mention_command(content: &str) -> Option<MeetRequest> {
    let words: Vec<&str> = content.split_whitespace().collect();
    let bare = |w: &str| {
        w.trim_matches(|c: char| !c.is_alphanumeric())
            .to_ascii_lowercase()
    };
    let mut i = 0;
    let idx = loop {
        let word = *words.get(i)?;
        if word.starts_with('@') {
            // Skip the mention, plus "Bot" when the mention is "@Meet Bot".
            let skip_bot =
                bare(word) == "meet" && words.get(i + 1).map(|w| bare(w)) == Some("bot".into());
            i += if skip_bot { 2 } else { 1 };
            continue;
        }
        if bare(word) == "meet" {
            break i;
        }
        i += 1;
    };
    let rest = words[idx + 1..].join(" ");
    Some(MeetRequest {
        topic: clean_topic(&rest),
    })
}

/// Text posted back to the channel once a meeting exists.
pub fn reply_text(meeting_uri: &str, request: &MeetRequest, reused: bool) -> String {
    let what = match &request.topic {
        Some(topic) => format!("Google Meet for \"{topic}\""),
        None => "Google Meet".to_string(),
    };
    if reused {
        format!("{what} (already started in this channel): {meeting_uri}")
    } else {
        format!("{what}: {meeting_uri} — click to join.")
    }
}

fn split_first_word(s: &str) -> (&str, &str) {
    match s.find(char::is_whitespace) {
        Some(i) => (&s[..i], &s[i..]),
        None => (s, ""),
    }
}

/// Collapse whitespace, cap at the maximum length; `None` when empty.
pub fn clean_topic(raw: &str) -> Option<String> {
    let topic: String = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_TOPIC_CHARS)
        .collect();
    (!topic.is_empty()).then_some(topic)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_commands_match_whole_word_only() {
        assert_eq!(prefix_command("!meet"), Some(MeetRequest { topic: None }));
        assert_eq!(prefix_command("/meet"), Some(MeetRequest { topic: None }));
        assert_eq!(
            prefix_command("  /MEET  "),
            Some(MeetRequest { topic: None })
        );
        assert_eq!(prefix_command("!meeting"), None);
        assert_eq!(prefix_command("/meetup now"), None);
        assert_eq!(prefix_command("let's !meet"), None);
        assert_eq!(prefix_command(""), None);
    }

    #[test]
    fn prefix_command_keeps_a_clean_topic() {
        assert_eq!(
            prefix_command("/meet   Sprint   review "),
            Some(MeetRequest {
                topic: Some("Sprint review".into())
            })
        );
        let long = format!("!meet {}", "x".repeat(500));
        assert_eq!(
            prefix_command(&long).unwrap().topic.unwrap().len(),
            MAX_TOPIC_CHARS
        );
    }

    #[test]
    fn mention_command_finds_meet_keyword() {
        assert_eq!(
            mention_command("@Meet Bot meet design sync"),
            Some(MeetRequest {
                topic: Some("design sync".into())
            })
        );
        assert_eq!(
            mention_command("@Meet Bot, meet!"),
            Some(MeetRequest { topic: None })
        );
        assert_eq!(mention_command("@Meet Bot hello"), None);
        assert_eq!(mention_command("@Meet Bot"), None);
        assert_eq!(
            mention_command("@Meet Bot can we meet about billing?"),
            Some(MeetRequest {
                topic: Some("about billing?".into())
            })
        );
    }

    #[test]
    fn reply_text_variants() {
        let uri = "https://meet.google.com/abc-defg-hij";
        let plain = MeetRequest { topic: None };
        let topic = MeetRequest {
            topic: Some("Standup".into()),
        };
        assert_eq!(
            reply_text(uri, &plain, false),
            "Google Meet: https://meet.google.com/abc-defg-hij — click to join."
        );
        assert_eq!(
            reply_text(uri, &topic, true),
            "Google Meet for \"Standup\" (already started in this channel): https://meet.google.com/abc-defg-hij"
        );
    }
}
