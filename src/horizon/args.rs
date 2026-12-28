//! The argument types RuChat registers: user resolution, durations, spy
//! words and pack image names.

use mod_api::{
    ChoiceArgument, CommandArgumentError, CommandArgumentKind, CommandArgumentType,
    CommandSuggestion, Text,
};

use super::state;

/// `<user:ruchat:user>`: an online or known player. Accepts a UUID (plain
/// hex, hyphenated or urn form) or an account name; the canonical value is
/// our hex key, so commands work for offline users.
pub(crate) struct UserArgument;

impl CommandArgumentType for UserArgument {
    fn kind(&self) -> CommandArgumentKind {
        CommandArgumentKind::Word
    }

    fn parse(&self, input: &str) -> Result<String, CommandArgumentError> {
        let input = input.trim();
        let hex = input
            .trim_start_matches("urn:minecraft:")
            .replace('-', "")
            .to_lowercase();
        if hex.len() == 32 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(hex);
        }
        // RuChat keeps a name cache (fed by joins and moderation targets);
        // the canonical storage key is the UUID hex.
        let found = state::read(|engine| {
            engine
                .names
                .iter()
                .find(|(_, name)| name.eq_ignore_ascii_case(input))
                .map(|(uuid, _)| uuid.clone())
        });
        found.ok_or_else(|| {
            CommandArgumentError::new(Text::literal(format!(
                "'{}' is not a UUID and no player with that name is known yet",
                input
            )))
        })
    }

    fn suggest(&self, _sender: Option<&mod_api::CommandSender>, prefix: &str) -> Vec<CommandSuggestion> {
        let typed = prefix.trim().to_lowercase();
        if typed.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        state::read(|engine| {
            for name in engine.names.values() {
                if name.to_lowercase().starts_with(&typed) {
                    out.push(CommandSuggestion::new(name.clone()));
                }
            }
        });
        out
    }
}

/// `<time:ruchat:time>`: `45s`, `30m`, `2h`, `7d`, `perm`.
pub(crate) struct TimeArgument;

impl CommandArgumentType for TimeArgument {
    fn kind(&self) -> CommandArgumentKind {
        CommandArgumentKind::Word
    }

    fn parse(&self, input: &str) -> Result<String, CommandArgumentError> {
        crate::core::parse_duration(input).map(|_| input.trim().to_lowercase()).map_err(|e| {
            CommandArgumentError::new(Text::literal(e))
        })
    }

    fn suggest(&self, _sender: Option<&mod_api::CommandSender>, prefix: &str) -> Vec<CommandSuggestion> {
        let typed = prefix.trim().to_lowercase();
        ["30m", "1h", "2h", "7d", "perm"]
            .into_iter()
            .filter(|s| s.starts_with(&typed))
            .map(CommandSuggestion::new)
            .collect()
    }
}

/// `<image:ruchat:image>`: an image file name from `config/ruchat/images/`.
pub(crate) struct ImageArgument;

impl CommandArgumentType for ImageArgument {
    fn kind(&self) -> CommandArgumentKind {
        CommandArgumentKind::Word
    }

    fn parse(&self, input: &str) -> Result<String, CommandArgumentError> {
        let name = input.trim().to_lowercase();
        if name.is_empty() || !name.ends_with(".png") || name.contains(['/', '\\', ':']) {
            return Err(CommandArgumentError::new(Text::literal(
                "an image is a .png file name from config/ruchat/images/",
            )));
        }
        let known = state::read(|engine| engine.pack_images.iter().any(|i| i.name == name));
        if known {
            Ok(name)
        } else {
            Err(CommandArgumentError::new(Text::literal(format!(
                "'{}' is not in config/ruchat/images/ (run /ruc pack rebuild)",
                name
            ))))
        }
    }

    fn suggest(&self, _sender: Option<&mod_api::CommandSender>, prefix: &str) -> Vec<CommandSuggestion> {
        let typed = prefix.trim().to_lowercase();
        let mut out = Vec::new();
        state::read(|engine| {
            for image in &engine.pack_images {
                if image.name.starts_with(&typed) {
                    out.push(CommandSuggestion::new(image.name.clone()));
                }
            }
        });
        out
    }
}

/// `[on|off]` for the spy toggle.
pub(crate) fn on_off_argument() -> ChoiceArgument {
    ChoiceArgument::new(["on", "off"])
}
