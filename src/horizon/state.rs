//! The Horizon glue: shared runtime state behind a lock, and the file
//! read/write helpers on the mod's checked roots.

use std::sync::{Mutex, OnceLock, RwLock};

use crate::core::{self, Database};
use mod_api::{ConfigFiles, ConfigPath, ServerHost};

/// The mod id; also the checked file roots' folder (`ruchat/…`).
pub(crate) const MOD_ID: &str = "ruchat";
/// The server's chat-moderation database, under the world's mod data root.
pub(crate) const DATABASE_FILE: &str = "ruchat/database.json";
/// The generated resource pack, under the world's mod data root.
pub(crate) const PACK_FILE: &str = "ruchat/pack.zip";
/// The copy of the pack an admin serves over HTTP.
pub(crate) const PACK_EXPORT_FILE: &str = "ruchat/pack.zip";
/// The config file paths as the config hooks name them.
pub(crate) const CONFIG_FILE: &str = "ruchat/config.toml";
pub(crate) const PREFIXES_FILE: &str = "ruchat/prefixes.toml";
/// The folder image prefixes are read from (config root).
pub(crate) const IMAGES_DIR: &str = "ruchat/images";

/// The engine state one server (or game process) holds.
pub(crate) struct Engine {
    pub db: Database,
    pub config: core::Config,
    /// Group prefixes from `prefixes.toml`.
    pub group_prefixes: Vec<(String, core::GroupPrefix)>,
    /// Known player names (uuid key → name), fed by joins and moderation.
    pub names: std::collections::BTreeMap<String, String>,
    /// The image files last seen in `config/ruchat/images/` (for arg hints).
    pub pack_images: Vec<core::PackImage>,
    /// Whether `database.json` was read (queries before it fail safe).
    pub loaded: bool,
    /// Whether an in-memory mutation still needs a write.
    pub dirty: bool,
    /// The SHA-1 of the last built pack (`None` = never built).
    pub pack_sha1: Option<String>,
}

impl Engine {
    fn fresh() -> Self {
        Self {
            db: Database::default(),
            config: core::Config::default(),
            group_prefixes: Vec::new(),
            names: std::collections::BTreeMap::new(),
            pack_images: Vec::new(),
            loaded: false,
            dirty: false,
            pack_sha1: None,
        }
    }
}

/// The shared engine handle. All game hooks run on the server thread, but the
/// completion providers may run elsewhere, so the lock guards everything.
pub(crate) fn engine() -> &'static RwLock<Engine> {
    static ENGINE: OnceLock<RwLock<Engine>> = OnceLock::new();
    ENGINE.get_or_init(|| RwLock::new(Engine::fresh()))
}

/// The spy listeners' last seen whispers (de-duplication), keyed by
/// `sender\u{1}recipient\u{1}message` with the tick they were seen at.
pub(crate) fn spy_seen() -> &'static Mutex<Vec<(String, i64)>> {
    static SEEN: OnceLock<Mutex<Vec<(String, i64)>>> = OnceLock::new();
    SEEN.get_or_init(|| Mutex::new(Vec::new()))
}

/// Reads the lock, poisoning-tolerant.
pub(crate) fn read<R>(f: impl FnOnce(&Engine) -> R) -> R {
    let guard = engine().read().unwrap_or_else(|e| e.into_inner());
    f(&guard)
}

/// Writes the lock, poisoning-tolerant.
pub(crate) fn write<R>(f: impl FnOnce(&mut Engine) -> R) -> R {
    let mut guard = engine().write().unwrap_or_else(|e| e.into_inner());
    f(&mut guard)
}

/// A UUID as our storage key: plain lowercase hex (32 digits).
pub(crate) fn uuid_key(uuid: u128) -> String {
    format!("{:032x}", uuid)
}

/// The storage key back as a UUID, for player lookups.
pub(crate) fn uuid_of(key: &str) -> Option<u128> {
    if key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit()) {
        u128::from_str_radix(key, 16).ok()
    } else {
        None
    }
}

fn read_data_text(host: &dyn ServerHost, file: &str) -> Option<String> {
    let path = ConfigPath::new(file).ok()?;
    let bytes = host.world_data_files().read(&path).ok()?;
    String::from_utf8(bytes).ok()
}

pub(crate) fn write_data_text(host: &dyn ServerHost, file: &str, bytes: &[u8]) -> Result<(), String> {
    let path =
        ConfigPath::new(file).map_err(|_| format!("invalid data file path '{}'", file))?;
    host.world_data_files()
        .write(&path, bytes)
        .map_err(|e| format!("cannot write '{}': {}", file, e))
}

fn read_config_text(host: &dyn ConfigFiles, file: &str) -> Option<String> {
    let path = ConfigPath::new(file).ok()?;
    let bytes = host.read(&path).ok()?;
    String::from_utf8(bytes).ok()
}

/// Unix seconds now.
pub(crate) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// The shipped `config.toml` text (used when the file is missing).
pub(crate) fn default_config_toml() -> &'static str {
    crate::core::DEFAULT_CONFIG_TOML
}

/// The shipped `prefixes.toml` text (used when the file is missing).
pub(crate) fn default_prefixes_toml() -> &'static str {
    crate::core::DEFAULT_PREFIXES_TOML
}

impl Engine {
    /// The settings the command table reads.
    pub(crate) fn settings(&self) -> core::Settings {
        core::Settings {
            op_fallback_level: self.config.op_fallback_level,
            warn_limit: self.config.warn_limit,
        }
    }
}

/// Reads config + prefixes + images from the config root into the engine.
pub(crate) fn load_config(host: &dyn ConfigFiles) -> Vec<String> {
    let mut notes: Vec<String> = Vec::new();
    write(|state| {
        if let Some(text) = read_config_text(host, CONFIG_FILE) {
            match core::parse_config(&text) {
                Ok(config) => state.config = config,
                Err(e) => notes.push(format!("config.toml refused, keeping the previous one: {}", e)),
            }
        }
        if let Some(text) = read_config_text(host, PREFIXES_FILE) {
            match core::parse_prefixes(&text) {
                Ok(groups) => state.group_prefixes = groups,
                Err(e) => notes.push(format!("prefixes.toml refused, keeping the previous set: {}", e)),
            }
        }
        state.pack_images = load_images(host);
    });
    notes
}

/// Loads (or re-reads) the moderation database from `database.json`. Keeps
/// the current state on a parse error so a typo never wipes the moderation.
pub(crate) fn load_database(host: &dyn ServerHost) -> Vec<String> {
    let mut notes: Vec<String> = Vec::new();
    write(|state| {
        let text = read_data_text(host, DATABASE_FILE);
        match text.as_deref() {
            Some(text) if !text.trim().is_empty() => {
                match core::json::parse(text).and_then(|value| core::model::from_json(&value)) {
                    Ok(db) => {
                        notes.push(format!("loaded {} from the world data", DATABASE_FILE));
                        state.db = db;
                    }
                    Err(e) => notes.push(format!(
                        "'{}' does not parse ({}); keeping the in-memory state",
                        DATABASE_FILE, e
                    )),
                }
            }
            _ => {
                notes.push(format!("no '{}' yet; starting fresh", DATABASE_FILE));
                state.db = Database::default();
                state.dirty = true;
            }
        }
        state.loaded = true;
    });
    notes
}

/// Saves the database when it changed; returns the line worth logging.
pub(crate) fn save_database(host: &dyn ServerHost) -> Option<String> {
    let text = read(|state| {
        if !state.dirty {
            return None;
        }
        Some(core::model::to_json(&state.db).to_string_compact())
    })?;
    match write_data_text(host, DATABASE_FILE, text.as_bytes()) {
        Ok(()) => {
            write(|state| state.dirty = false);
            Some(format!("saved {}", DATABASE_FILE))
        }
        Err(e) => Some(e),
    }
}

/// Reads the image files from `config/ruchat/images/`.
pub(crate) fn load_images(host: &dyn ConfigFiles) -> Vec<core::PackImage> {
    let mut images: Vec<core::PackImage> = Vec::new();
    let Ok(folder) = ConfigPath::new(IMAGES_DIR) else {
        return images;
    };
    // Walk the folder page by page.
    let mut after: Option<String> = None;
    loop {
        let Ok(entries) = host.list(&folder, after.as_deref(), 128) else {
            break;
        };
        if entries.is_empty() {
            break;
        }
        for entry in &entries {
            after = Some(entry.name.clone());
            if entry.stat.kind != mod_api::ConfigEntryKind::File
                || !entry.name.to_lowercase().ends_with(".png")
            {
                continue;
            }
            let path = format!("{}/{}", IMAGES_DIR, entry.name);
            if let Ok(path) = ConfigPath::new(&path) {
                if let Ok(bytes) = host.read(&path) {
                    images.push(core::PackImage {
                        name: entry.name.clone(),
                        bytes,
                    });
                }
            }
        }
    }
    images
}
