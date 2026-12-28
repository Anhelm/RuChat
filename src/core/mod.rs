//! RuChat core: the chat-moderation engine and everything testable without a
//! running game. The Horizon glue lives in [`crate::horizon`].

pub mod commands;
pub mod crypto;
pub mod defaults;
pub mod json;
pub mod model;
pub mod pack;
pub mod png;
pub mod time;
pub mod toml_lite;
pub mod zip;

pub use commands::{run, Args, Op, Outcome, Sender, Settings};
pub use crypto::{crc32, sha1_hex};
pub use defaults::{parse_config, parse_prefixes, Config, GroupPrefix, DEFAULT_CONFIG_TOML, DEFAULT_PREFIXES_TOML};
pub use model::{from_json, to_json, Database, Mute, Prefix, Warn, FORMAT_VERSION};
pub use pack::{build_pack, PackImage, FONT_ID, GLYPH_BASE};
pub use time::{format_remaining, parse_duration};
pub use zip::{write_zip, ZipEntry};
