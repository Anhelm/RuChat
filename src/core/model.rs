//! The chat-moderation database: mutes, warnings, nicknames, prefixes, spy
//! toggles. Pure data — no host types — so everything here is unit-testable
//! without a running game.

use std::collections::BTreeMap;

use crate::core::json::Json;

/// Why a mutation was refused; the text goes straight to command feedback.
pub type Refused = String;

/// One mute. `until = None` means permanent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mute {
    pub reason: String,
    pub by: String,
    /// Unix seconds; `None` for permanent.
    pub until: Option<i64>,
}

/// One warning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warn {
    pub reason: String,
    pub by: String,
    pub at: i64,
}

/// A prefix: styled text and/or an image from the generated pack.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prefix {
    /// The text form ("VIP"), shown when there is no image or no pack.
    pub text: String,
    /// Optional hex colour for the text form (`#FFAA00`).
    pub color: Option<String>,
    /// Optional image name from `config/ruchat/images/` ("vip.png").
    pub image: Option<String>,
}

/// The whole chat-moderation state of one server.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Database {
    pub mutes: BTreeMap<String, Mute>,
    pub warns: BTreeMap<String, Vec<Warn>>,
    pub nicks: BTreeMap<String, String>,
    pub prefixes: BTreeMap<String, Prefix>,
    pub spy: BTreeMap<String, bool>,
}

impl Database {
    // ----- mutes --------------------------------------------------------

    /// Sets (or replaces) a mute. `until = None` is permanent.
    pub fn mute_set(&mut self, uuid: &str, mute: Mute) {
        self.mutes.insert(uuid.to_owned(), mute);
    }

    /// Removes a mute; `true` when one existed.
    pub fn mute_remove(&mut self, uuid: &str) -> bool {
        self.mutes.remove(uuid).is_some()
    }

    /// The active mute, if any (expired mutes are dropped on read).
    pub fn mute_active(&self, uuid: &str, now: i64) -> Option<&Mute> {
        let mute = self.mutes.get(uuid)?;
        match mute.until {
            Some(until) if until <= now => None,
            _ => Some(mute),
        }
    }

    // ----- warnings -----------------------------------------------------

    /// Adds a warning, returning the new count.
    pub fn warn_add(&mut self, uuid: &str, warn: Warn) -> usize {
        let list = self.warns.entry(uuid.to_owned()).or_default();
        list.push(warn);
        list.len()
    }

    /// Removes the most recent warning; `true` when one existed.
    pub fn warn_remove_last(&mut self, uuid: &str) -> bool {
        match self.warns.get_mut(uuid) {
            None => false,
            Some(list) => {
                if list.pop().is_some() {
                    if list.is_empty() {
                        self.warns.remove(uuid);
                    }
                    true
                } else {
                    false
                }
            }
        }
    }

    // ----- nicks --------------------------------------------------------

    /// Sets (or replaces) a masked nickname.
    pub fn nick_set(&mut self, uuid: &str, nick: &str) {
        self.nicks.insert(uuid.to_owned(), nick.to_owned());
    }

    /// Removes a nickname; returns the removed one.
    pub fn nick_remove(&mut self, uuid: &str) -> Option<String> {
        self.nicks.remove(uuid)
    }

    /// The masked nickname, if any.
    pub fn nick_of(&self, uuid: &str) -> Option<&str> {
        self.nicks.get(uuid).map(String::as_str)
    }

    // ----- prefixes -----------------------------------------------------

    /// Sets (or replaces) a player's personal prefix.
    pub fn prefix_set(&mut self, uuid: &str, prefix: Prefix) {
        self.prefixes.insert(uuid.to_owned(), prefix);
    }

    /// Removes a player's prefix; `true` when one existed.
    pub fn prefix_remove(&mut self, uuid: &str) -> bool {
        self.prefixes.remove(uuid).is_some()
    }

    // ----- spy ----------------------------------------------------------

    /// Toggles (or sets) the spy flag; returns the new value.
    pub fn spy_set(&mut self, uuid: &str, on: bool) -> bool {
        self.spy.insert(uuid.to_owned(), on);
        on
    }

    /// Whether the player has spy on.
    pub fn spy_on(&self, uuid: &str) -> bool {
        self.spy.get(uuid).copied().unwrap_or(false)
    }

    /// Every UUID with spy on.
    pub fn spy_list(&self) -> Vec<String> {
        self.spy
            .iter()
            .filter(|(_, on)| **on)
            .map(|(uuid, _)| uuid.clone())
            .collect()
    }
}

// ----- serialization --------------------------------------------------------

/// The file format version this build writes.
pub const FORMAT_VERSION: i64 = 1;

/// Serializes the database into one JSON value.
pub fn to_json(db: &Database) -> Json {
    let mut mutes = Vec::new();
    for (uuid, mute) in &db.mutes {
        mutes.push((
            uuid.clone(),
            Json::obj([
                ("reason", Json::s(mute.reason.clone())),
                ("by", Json::s(mute.by.clone())),
                (
                    "until",
                    mute.until.map(Json::i).unwrap_or(Json::Null),
                ),
            ]),
        ));
    }
    let mut warns = Vec::new();
    for (uuid, list) in &db.warns {
        warns.push((
            uuid.clone(),
            Json::Arr(
                list.iter()
                    .map(|warn| {
                        Json::obj([
                            ("reason", Json::s(warn.reason.clone())),
                            ("by", Json::s(warn.by.clone())),
                            ("at", Json::i(warn.at)),
                        ])
                    })
                    .collect(),
            ),
        ));
    }
    let mut nicks = Vec::new();
    for (uuid, nick) in &db.nicks {
        nicks.push((uuid.clone(), Json::s(nick.clone())));
    }
    let mut prefixes = Vec::new();
    for (uuid, prefix) in &db.prefixes {
        prefixes.push((
            uuid.clone(),
            Json::obj([
                ("text", Json::s(prefix.text.clone())),
                (
                    "color",
                    prefix.color.as_ref().map(|c| Json::s(c.clone())).unwrap_or(Json::Null),
                ),
                (
                    "image",
                    prefix.image.as_ref().map(|c| Json::s(c.clone())).unwrap_or(Json::Null),
                ),
            ]),
        ));
    }
    let mut spy = Vec::new();
    for (uuid, on) in &db.spy {
        spy.push((uuid.clone(), Json::Bool(*on)));
    }

    Json::obj([
        ("version", Json::i(FORMAT_VERSION)),
        ("mutes", Json::Obj(mutes)),
        ("warns", Json::Obj(warns)),
        ("nicks", Json::Obj(nicks)),
        ("prefixes", Json::Obj(prefixes)),
        ("spy", Json::Obj(spy)),
    ])
}

/// Parses the database JSON; refuses a wrong version or malformed entries.
pub fn from_json(value: &Json) -> Result<Database, String> {
    let version = value
        .get("version")
        .and_then(|v| v.as_int())
        .ok_or("missing 'version'")?;
    if version != FORMAT_VERSION {
        return Err(format!(
            "unsupported format version {} (this build writes {})",
            version, FORMAT_VERSION
        ));
    }

    let mut db = Database::default();

    let mutes = value
        .get("mutes")
        .and_then(|v| v.as_obj())
        .ok_or("missing 'mutes'")?;
    for (uuid, body) in mutes {
        let reason = body.get("reason").and_then(|v| v.as_str()).unwrap_or("");
        let by = body.get("by").and_then(|v| v.as_str()).unwrap_or("");
        let until = match body.get("until") {
            Some(Json::Null) | None => None,
            Some(v) => Some(v.as_int().ok_or("mutes: 'until' must be a number")?),
        };
        db.mutes.insert(
            uuid.clone(),
            Mute {
                reason: reason.to_owned(),
                by: by.to_owned(),
                until,
            },
        );
    }

    let warns = value
        .get("warns")
        .and_then(|v| v.as_obj())
        .ok_or("missing 'warns'")?;
    for (uuid, list) in warns {
        let mut out = Vec::new();
        for warn in list.as_arr().ok_or("warns: not an array")? {
            let reason = warn.get("reason").and_then(|v| v.as_str()).unwrap_or("");
            let by = warn.get("by").and_then(|v| v.as_str()).unwrap_or("");
            let at = warn.get("at").and_then(|v| v.as_int()).unwrap_or(0);
            out.push(Warn {
                reason: reason.to_owned(),
                by: by.to_owned(),
                at,
            });
        }
        db.warns.insert(uuid.clone(), out);
    }

    let nicks = value
        .get("nicks")
        .and_then(|v| v.as_obj())
        .ok_or("missing 'nicks'")?;
    for (uuid, nick) in nicks {
        let nick = nick.as_str().ok_or("nicks: not a string")?;
        db.nicks.insert(uuid.clone(), nick.to_owned());
    }

    let prefixes = value
        .get("prefixes")
        .and_then(|v| v.as_obj())
        .ok_or("missing 'prefixes'")?;
    for (uuid, body) in prefixes {
        let text = body.get("text").and_then(|v| v.as_str()).unwrap_or("");
        let color = match body.get("color") {
            Some(Json::Str(c)) => Some(c.clone()),
            _ => None,
        };
        let image = match body.get("image") {
            Some(Json::Str(i)) => Some(i.clone()),
            _ => None,
        };
        db.prefixes.insert(
            uuid.clone(),
            Prefix {
                text: text.to_owned(),
                color,
                image,
            },
        );
    }

    let spy = value
        .get("spy")
        .and_then(|v| v.as_obj())
        .ok_or("missing 'spy'")?;
    for (uuid, on) in spy {
        let on = on.as_bool().ok_or("spy: not a boolean")?;
        db.spy.insert(uuid.clone(), on);
    }

    Ok(db)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::json::parse;

    #[test]
    fn mutes_expire_on_read() {
        let mut db = Database::default();
        db.mute_set(
            "u1",
            Mute {
                reason: "spam".into(),
                by: "console".into(),
                until: Some(1000),
            },
        );
        assert!(db.mute_active("u1", 999).is_some());
        assert!(db.mute_active("u1", 1000).is_none());
        assert!(db.mute_active("u1", 5000).is_none());
        // Permanent mutes never expire.
        db.mute_set("u1", Mute { reason: "x".into(), by: "y".into(), until: None });
        assert!(db.mute_active("u1", 9_999_999_999).is_some());
    }

    #[test]
    fn warns_add_and_remove_last() {
        let mut db = Database::default();
        let count = db.warn_add("u1", Warn { reason: "r1".into(), by: "a".into(), at: 1 });
        assert_eq!(count, 1);
        let count = db.warn_add("u1", Warn { reason: "r2".into(), by: "a".into(), at: 2 });
        assert_eq!(count, 2);
        assert!(db.warn_remove_last("u1"));
        assert_eq!(db.warns.get("u1").unwrap().len(), 1);
        assert!(db.warn_remove_last("u1"));
        assert!(db.warns.get("u1").is_none());
        assert!(!db.warn_remove_last("u1"));
    }

    #[test]
    fn spy_tracks_toggles() {
        let mut db = Database::default();
        assert!(!db.spy_on("u1"));
        assert!(db.spy_set("u1", true));
        assert!(db.spy_on("u1"));
        assert_eq!(db.spy_list(), vec!["u1".to_owned()]);
        db.spy_set("u1", false);
        assert!(db.spy_list().is_empty());
    }

    #[test]
    fn round_trips_a_database() {
        let mut db = Database::default();
        db.mute_set("u1", Mute { reason: "spam".into(), by: "admin".into(), until: Some(500) });
        db.mute_set("u2", Mute { reason: "toxic".into(), by: "admin".into(), until: None });
        db.warn_add("u1", Warn { reason: "rule 4".into(), by: "mod".into(), at: 42 });
        db.nick_set("u1", "MaskedNick");
        db.prefix_set(
            "u1",
            Prefix {
                text: "VIP".into(),
                color: Some("#FFAA00".into()),
                image: Some("vip.png".into()),
            },
        );
        db.spy_set("u2", true);

        let text = to_json(&db).to_string_compact();
        let db2 = from_json(&parse(&text).unwrap()).unwrap();
        assert_eq!(db, db2);
    }

    #[test]
    fn refuses_unknown_version() {
        let bad = parse("{\"version\": 99}").unwrap();
        assert!(from_json(&bad).is_err());
    }
}
