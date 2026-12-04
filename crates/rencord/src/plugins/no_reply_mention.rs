//! Port of Vencord's NoReplyMention: disables the mention ping on replies by
//! default.

use crate::{Cx, Plugin, PluginMeta, SettingDef};
use discord::model::{AllowedMentions, OutgoingMessage};

pub struct NoReplyMention;

impl Plugin for NoReplyMention {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            id: "NoReplyMention",
            name: "NoReplyMention",
            description: "Stops replies from pinging the author of the message you're replying to.",
            authors: &["RustCord"],
            vencord_equivalent: Some("NoReplyMention"),
            default_enabled: false,
        }
    }

    fn settings(&self) -> Vec<SettingDef> {
        vec![SettingDef::text(
            "ignoreChannels",
            "Ignored channels",
            "Channel IDs where reply pings are kept, comma separated.",
            "123456789012345678, …",
            false,
        )]
    }

    fn before_send(&mut self, cx: &Cx, msg: &mut OutgoingMessage) -> bool {
        if !msg.message_reference.as_ref().is_some_and(|r| r.kind == 0) {
            return true;
        }
        let ch = msg.channel_id.to_string();
        if cx.settings.list("ignoreChannels").iter().any(|x| x == &ch) {
            return true;
        }
        match &mut msg.allowed_mentions {
            Some(am) => am.replied_user = false,
            None => {
                msg.allowed_mentions = Some(AllowedMentions {
                    parse: vec!["users".into(), "roles".into(), "everyone".into()],
                    replied_user: false,
                });
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PluginSettings, Rencord, SettingValue};
    use discord::model::{Id, MessageReference};

    fn settings() -> PluginSettings {
        PluginSettings::new(NoReplyMention.settings(), Default::default())
    }

    fn msg(channel: u64, reference: Option<MessageReference>, allowed: Option<AllowedMentions>) -> OutgoingMessage {
        OutgoingMessage {
            channel_id: Id(channel),
            content: "hello".into(),
            message_reference: reference,
            allowed_mentions: allowed,
            ..Default::default()
        }
    }

    #[test]
    fn metadata_matches_spec() {
        let meta = NoReplyMention.meta();
        assert_eq!(meta.id, "NoReplyMention");
        assert_eq!(meta.name, "NoReplyMention");
        assert_eq!(meta.vencord_equivalent, Some("NoReplyMention"));
        assert!(!meta.default_enabled);
    }

    #[test]
    fn suppresses_ping_on_reply() {
        let s = settings();
        let cx = Cx { me: None, settings: &s };
        let mut m = msg(
            10,
            Some(MessageReference { kind: 0, message_id: Id(1), channel_id: Id(10), guild_id: None }),
            None,
        );
        assert!(NoReplyMention.before_send(&cx, &mut m));
        let am = m.allowed_mentions.expect("allowed_mentions populated");
        assert!(!am.replied_user);
        assert_eq!(am.parse, vec!["users", "roles", "everyone"]);
    }

    #[test]
    fn preserves_existing_allowed_mentions_parse() {
        let s = settings();
        let cx = Cx { me: None, settings: &s };
        let mut m = msg(
            10,
            Some(MessageReference { kind: 0, message_id: Id(1), channel_id: Id(10), guild_id: None }),
            Some(AllowedMentions { parse: vec!["users".into()], replied_user: true }),
        );
        assert!(NoReplyMention.before_send(&cx, &mut m));
        let am = m.allowed_mentions.expect("allowed_mentions kept");
        assert!(!am.replied_user);
        assert_eq!(am.parse, vec!["users"]);
    }

    #[test]
    fn ignores_non_replies_and_forwards() {
        let s = settings();
        let cx = Cx { me: None, settings: &s };

        let mut plain = msg(10, None, None);
        assert!(NoReplyMention.before_send(&cx, &mut plain));
        assert!(plain.allowed_mentions.is_none());

        let mut forward = msg(
            10,
            Some(MessageReference { kind: 1, message_id: Id(1), channel_id: Id(10), guild_id: None }),
            None,
        );
        assert!(NoReplyMention.before_send(&cx, &mut forward));
        assert!(forward.allowed_mentions.is_none());
    }

    #[test]
    fn respects_ignore_channels() {
        let mut s = settings();
        s.set("ignoreChannels", SettingValue::Text("10, 20".into()));
        let cx = Cx { me: None, settings: &s };

        let mut ignored = msg(
            10,
            Some(MessageReference { kind: 0, message_id: Id(1), channel_id: Id(10), guild_id: None }),
            None,
        );
        assert!(NoReplyMention.before_send(&cx, &mut ignored));
        assert!(ignored.allowed_mentions.is_none());

        let mut other = msg(
            30,
            Some(MessageReference { kind: 0, message_id: Id(1), channel_id: Id(30), guild_id: None }),
            None,
        );
        assert!(NoReplyMention.before_send(&cx, &mut other));
        assert!(!other.allowed_mentions.expect("ping suppressed").replied_user);
    }

    #[test]
    fn works_through_rencord_manager() {
        let mut r = Rencord::load(None);
        let idx = r
            .entries()
            .iter()
            .position(|e| e.meta.id == "NoReplyMention")
            .expect("NoReplyMention registered");
        assert!(!r.entries()[idx].enabled);

        let mut m = msg(
            10,
            Some(MessageReference { kind: 0, message_id: Id(1), channel_id: Id(10), guild_id: None }),
            None,
        );
        assert!(r.before_send(&mut m));
        assert!(m.allowed_mentions.is_none());

        r.set_enabled(idx, true);
        assert!(r.before_send(&mut m));
        assert!(!m.allowed_mentions.expect("ping suppressed when enabled").replied_user);
    }
}
