//! The shipped defaults and the settings they parse into.

use super::toml_lite::{self, Document};

/// The default `config/ruchat/config.toml` the game writes when missing.
pub const DEFAULT_CONFIG_TOML: &str = r##"# RuChat settings. See https://github.com/Anhelm/RuChat.

# Chat line layout: {prefix} {name} {separator} {message}
chat-format = "{prefix}{name}{separator}{message}"
separator = ": "
name-color = "#FFFFFF"

# The prefix on RuChat's own feedback lines and the operator level that
# passes the admin re-check for non-player sources (0-4).
feedback-prefix = "[RuChat] "
op-fallback-level = 2

# Warnings before the automatic mute; the mute length ("" = permanent).
warn-limit = 3
mute-on-warn-limit = ""

# Optional word filter: a matching message is removed before delivery and
# counts as a warning. Case-insensitive substrings.
filter = []

# The resource pack with image prefixes. Build: /ruc pack rebuild, then serve
# config/ruchat/pack.zip (copy of the generated pack) over any static HTTP
# server and set the URL here; players get it pushed automatically.
pack.url = ""
pack.required = false
pack.auto-push = true
pack.prompt = "RuChat chat prefixes"
# The fallback text shown to players without the pack (or set pack.required).
pack.fallback = ""
# pack.mcmeta pack_format (client-dependent; raise if the client refuses the pack).
pack.format = 46
"##;

/// The default `config/ruchat/prefixes.toml` the game writes when missing.
/// Group prefixes are applied by group name (best effort: mirror the RuPerms
/// group names); personal prefixes set via /ruc prefix … win.
pub const DEFAULT_PREFIXES_TOML: &str = r##"# RuChat group prefixes.
# Per group: prefix (text), color (#RRGGBB), image (a file name from
# config/ruchat/images/, shown to players with the generated resource pack).

[groups.vip]
prefix = "[VIP]"
color = "#FFAA00"

[groups.moderator]
prefix = "[MOD]"
color = "#55FFFF"

[groups.admin]
prefix = "[ADMIN]"
color = "#FF5555"
"##;

/// The settings the glue layer reads out of `config.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// Chat line template: `{prefix}{name}{separator}{message}`.
    pub chat_format: String,
    /// Prefix on RuChat's own feedback lines.
    pub feedback_prefix: String,
    /// Operator level non-player sources need for admin commands.
    pub op_fallback_level: u8,
    /// Text between the name and the message.
    pub separator: String,
    /// Name colour (`#RRGGBB` or a named colour).
    pub name_color: String,
    /// Warnings before the automatic mute (0 disables it).
    pub warn_limit: i64,
    /// The automatic mute at the warn limit (`""` = permanent).
    pub mute_on_warn_limit: String,
    /// Word filter: case-insensitive substrings that remove the message.
    pub filter: Vec<String>,
    /// The resource pack URL (empty disables pushing).
    pub pack_url: String,
    /// Whether the pack prompt cannot be declined.
    pub pack_required: bool,
    /// Push the pack to players on join and after rebuilds.
    pub pack_auto_push: bool,
    /// The prompt text the client's pack screen shows.
    pub pack_prompt: String,
    /// Fallback text for the image prefix without the pack.
    pub pack_fallback: String,
    /// pack.mcmeta pack_format.
    pub pack_format: i64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            chat_format: "{prefix}{name}{separator}{message}".to_owned(),
            feedback_prefix: "[RuChat] ".to_owned(),
            op_fallback_level: 2,
            separator: ": ".to_owned(),
            name_color: "#FFFFFF".to_owned(),
            warn_limit: 3,
            mute_on_warn_limit: String::new(),
            filter: Vec::new(),
            pack_url: String::new(),
            pack_required: false,
            pack_auto_push: true,
            pack_prompt: "RuChat chat prefixes".to_owned(),
            pack_fallback: String::new(),
            pack_format: 46,
        }
    }
}

/// Parses `config.toml`; broken files refuse with `"line N: …"` so the glue
/// can log and keep the previous config.
pub fn parse_config(text: &str) -> Result<Config, String> {
    let doc = toml_lite::parse(text)?;
    Ok(config_from_document(&doc))
}

/// Applies a parsed document onto a config (shared by parse and reload).
pub fn config_from_document(doc: &Document) -> Config {
    let mut config = Config::default();
    if let Some(v) = doc.str("", "chat-format") {
        config.chat_format = v.to_owned();
    }
    if let Some(v) = doc.str("", "separator") {
        config.separator = v.to_owned();
    }
    if let Some(v) = doc.str("", "name-color") {
        config.name_color = v.to_owned();
    }
    if let Some(v) = doc.str("", "feedback-prefix") {
        config.feedback_prefix = v.to_owned();
    }
    if let Some(v) = doc.int("", "op-fallback-level") {
        config.op_fallback_level = v.clamp(0, 4) as u8;
    }
    if let Some(v) = doc.int("", "warn-limit") {
        config.warn_limit = v;
    }
    if let Some(v) = doc.str("", "mute-on-warn-limit") {
        config.mute_on_warn_limit = v.to_owned();
    }
    if let Some(list) = doc.str_list("", "filter") {
        config.filter = list;
    }
    if let Some(v) = doc.str("", "pack.url") {
        config.pack_url = v.to_owned();
    }
    if let Some(v) = doc.bool("", "pack.required") {
        config.pack_required = v;
    }
    if let Some(v) = doc.bool("", "pack.auto-push") {
        config.pack_auto_push = v;
    }
    if let Some(v) = doc.str("", "pack.prompt") {
        config.pack_prompt = v.to_owned();
    }
    if let Some(v) = doc.str("", "pack.fallback") {
        config.pack_fallback = v.to_owned();
    }
    if let Some(v) = doc.int("", "pack.format") {
        config.pack_format = v;
    }
    config
}

/// A group prefix definition from `prefixes.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupPrefix {
    pub prefix: String,
    pub color: Option<String>,
    pub image: Option<String>,
}

/// Parses `prefixes.toml` into group definitions (replaces the set).
pub fn parse_prefixes(text: &str) -> Result<Vec<(String, GroupPrefix)>, String> {
    let doc = toml_lite::parse(text)?;
    let mut out = Vec::new();
    for name in doc.tables("groups") {
        let section = format!("groups.{}", name);
        let mut def = GroupPrefix::default();
        if let Some(prefix) = doc.str(&section, "prefix") {
            def.prefix = prefix.to_owned();
        }
        if let Some(color) = doc.str(&section, "color") {
            def.color = Some(color.to_owned());
        }
        if let Some(image) = doc.str(&section, "image") {
            def.image = Some(image.to_owned());
        }
        out.push((name, def));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_parses() {
        let config = parse_config(DEFAULT_CONFIG_TOML).unwrap();
        assert_eq!(config.chat_format, "{prefix}{name}{separator}{message}");
        assert_eq!(config.warn_limit, 3);
        assert_eq!(config.name_color, "#FFFFFF");
        assert!(config.pack_auto_push);
        assert!(!config.pack_required);
    }

    #[test]
    fn broken_config_reports_the_line() {
        assert_eq!(
            parse_config("chat-format =\n"),
            Err("line 1: missing value".to_owned())
        );
    }

    #[test]
    fn default_prefixes_parse() {
        let groups = parse_prefixes(DEFAULT_PREFIXES_TOML).unwrap();
        assert_eq!(groups.len(), 3);
        let vip = groups.iter().find(|(n, _)| n == "vip").unwrap();
        assert_eq!(vip.1.prefix, "[VIP]");
        assert_eq!(vip.1.color.as_deref(), Some("#FFAA00"));
        assert!(vip.1.image.is_none());
    }
}
