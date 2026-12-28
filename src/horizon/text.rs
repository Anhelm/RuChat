//! The chat line builder: turns the config template plus a player's prefix,
//! name and message into a component tree, and renders the spy line.
//! Pure against the SDK types, so formatting tests run everywhere.

use mod_api::{Text, text::TextStyle};

use crate::core::{Config, Prefix};

/// Builds a style by mutating the default (the style struct is
/// non-exhaustive, so it cannot be written as a literal).
pub(crate) fn style(color: Option<&str>, font: Option<&str>, italic: bool) -> TextStyle {
    let mut style = TextStyle::default();
    style.color = color.map(String::from);
    style.font = font.map(String::from);
    if italic {
        style.italic = Some(true);
    }
    style
}

/// A coloured literal component.
pub(crate) fn colored(text: &str, color: &str) -> Text {
    Text::literal(text.to_owned()).with_style(style(Some(color), None, false))
}

/// A glyph component in the pack's font.
pub(crate) fn glyph(glyph: char) -> Text {
    Text::literal(glyph.to_string()).with_style(style(None, Some(crate::core::FONT_ID), false))
}

/// A glyph reference: the codepoint a pack shows as the image, plus the
/// fallback text for players without the pack.
pub struct PrefixView {
    /// `"\u{E000}"`-style glyph, when the prefix references an image that is
    /// in the pack. `None` shows the fallback text.
    pub glyph: Option<char>,
    /// The styled text prefix (from image fallback or text form).
    pub text: Text,
}

/// Resolves what a player's chat prefix looks like.
pub fn prefix_view(prefix: &Prefix, glyph: Option<char>, fallback: &str) -> PrefixView {
    let image_glyph = prefix.image.as_ref().and(glyph);
    let styled = |text: &str| {
        Text::literal(text.to_owned()).with_style(style(prefix.color.as_deref(), None, false))
    };
    match image_glyph {
        Some(glyph) => PrefixView {
            glyph: Some(glyph),
            // The text form rides on the glyph as the fallback: clients
            // without the pack render this instead (see README).
            text: styled(&format!("{} ", prefix.text)),
        },
        None => {
            let text_form = if prefix.text.is_empty() {
                fallback.to_owned()
            } else {
                prefix.text.clone()
            };
            PrefixView {
                glyph: None,
                text: styled(&format!("{} ", text_form)),
            }
        }
    }
}

/// Builds a chat line from the config template.
///
/// `name_display` is the masked (or real) name; `name_real` rides as the
/// hover/insertion so moderators can always tell who said it.
pub fn chat_line(
    config: &Config,
    prefix: Option<&PrefixView>,
    name_display: &str,
    name_real: &str,
    message: &str,
) -> Text {
    let mut out = Text::literal(String::new());
    for part in split_template(&config.chat_format) {
        let piece: Text = match part {
            "prefix" => match prefix {
                Some(view) => {
                    let mut line = view.text.clone();
                    if let Some(code) = view.glyph {
                        // The image glyph first, then the styled text as the
                        // same component's sibling.
                        line = glyph(code).append(line);
                    }
                    line
                }
                None => Text::literal(String::new()),
            },
            "name" => {
                let mut name_style = style(Some(&config.name_color), None, false);
                // Shift-click inserts the real name for moderators.
                name_style.insertion = Some(name_real.to_owned());
                Text::literal(name_display.to_owned()).with_style(name_style)
            }
            "separator" => Text::literal(config.separator.clone()),
            "message" => Text::literal(message.to_owned()),
            other => Text::literal(other.to_owned()),
        };
        out = out.append(piece);
    }
    out
}

/// Splits the template into literal parts and `{placeholder}` names.
fn split_template(template: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = template;
    while let Some(at) = rest.find('{') {
        let (before, after) = rest.split_at(at);
        if !before.is_empty() {
            parts.push(before);
        }
        let after = &after[1..];
        match after.find('}') {
            Some(end) => {
                parts.push(&after[..end]);
                rest = &after[end + 1..];
            }
            None => {
                parts.push(after);
                rest = "";
                break;
            }
        }
    }
    if !rest.is_empty() {
        parts.push(rest);
    }
    parts
}

/// The spy line: grey, italic, for the moderator's eyes only.
pub fn spy_line(sender: &str, recipient: &str, message: &str) -> Text {
    let mut line = Text::literal("[SPY] ".to_owned()).with_style(style(
        Some("#AAAAAA"),
        None,
        true,
    ));
    line = line.append(
        Text::literal(format!("{} → {}: {}", sender, recipient, message)).with_style(style(
            Some("#AAAAAA"),
            None,
            true,
        )),
    );
    line
}

/// A component's plain text when the game hands us a formatted one.
pub fn plain_of(text: &Text) -> String {
    text.plain()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Prefix;

    fn config() -> Config {
        Config {
            separator: ": ".to_owned(),
            name_color: "#FFFFFF".to_owned(),
            ..Config::default()
        }
    }

    #[test]
    fn plain_line_without_prefix() {
        let line = chat_line(&config(), None, "Steve", "Steve", "hello");
        assert_eq!(line.plain(), "Steve: hello");
    }

    #[test]
    fn text_prefix_line() {
        let prefix = Prefix {
            text: "[VIP]".into(),
            color: Some("#FFAA00".into()),
            image: None,
        };
        let view = prefix_view(&prefix, None, "");
        let line = chat_line(&config(), Some(&view), "Steve", "Steve", "hi");
        assert_eq!(line.plain(), "[VIP] Steve: hi");
    }

    #[test]
    fn image_prefix_line_carries_glyph_and_fallback() {
        let prefix = Prefix {
            text: "[VIP]".into(),
            color: None,
            image: Some("vip.png".into()),
        };
        let view = prefix_view(&prefix, Some('\u{E000}'), "[VIP]");
        let line = chat_line(&config(), Some(&view), "Steve", "Steve", "hi");
        let plain = line.plain();
        // The glyph codepoint is present, followed by the fallback text.
        assert!(plain.starts_with('\u{E000}'));
        assert!(plain.contains("Steve: hi"));
    }

    #[test]
    fn custom_template_parts() {
        let cfg = Config {
            chat_format: "{prefix}<{name}> {message}".to_owned(),
            separator: ": ".to_owned(),
            ..Config::default()
        };
        let line = chat_line(&cfg, None, "Steve", "Steve", "yo");
        assert_eq!(line.plain(), "<Steve> yo");
    }

    #[test]
    fn spy_line_shapes() {
        let line = spy_line("a", "b", "secret");
        assert_eq!(line.plain(), "[SPY] a → b: secret");
    }
}
