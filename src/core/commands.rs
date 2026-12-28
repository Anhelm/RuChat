//! The command surface, game-agnostic: routing, argument shaping, feedback
//! lines, and the mutation effects the glue layer applies (save, mute
//! feedback, spy send, pack push).
//!
//! The game gates admin usages by the ruchat.* nodes, but the dispatcher
//! re-checks here for every player-run admin command, so functions and
//! command blocks cannot reach a mutation through a stale tree.

use super::model::{Database, Mute};
use super::time::{format_remaining, parse_duration};

/// The named argument values the glue layer resolved for one run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args<'a> {
    /// The `<user:ruchat:user>` argument's UUID key.
    pub user: Option<&'a str>,
    /// A second user argument (`ruc spy` toggle target never needs one).
    pub user2: Option<&'a str>,
    /// The duration word (`30m`, `perm`).
    pub duration: Option<&'a str>,
    /// A greedy text tail (reason / message / prefix text / nick).
    pub text: Option<&'a str>,
    /// A word argument (`on`, `off`, an image name, a group name).
    pub word: Option<&'a str>,
}

/// Whether the command came from the console/RCON (always trusted) or a
/// player (subject to the admin node).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sender {
    /// Whether the sender passes the admin check (node answer or op fallback).
    pub admin_ok: bool,
    /// The running player's UUID key (empty for non-player sources).
    pub uuid: String,
}

/// A whole-command effect the glue layer performs after the core ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// Re-read config + prefixes + database from disk.
    Reload,
    /// Rebuild the pack zip and push it to everyone.
    PackRebuild,
    /// Push the current pack to one player (`user`).
    PackPush,
}

/// What a command did: feedback lines, whether to persist, which players to
/// notify, and a whole-command effect.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub lines: Vec<String>,
    pub save: bool,
    pub op: Option<Op>,
}

impl Outcome {
    fn say(mut self, line: impl Into<String>) -> Outcome {
        self.lines.push(line.into());
        self
    }

    fn refuse(mut self, line: impl Into<String>) -> Outcome {
        self.lines.push(line.into());
        self
    }

    fn saved(mut self) -> Outcome {
        self.save = true;
        self
    }

    fn with_op(mut self, op: Op) -> Outcome {
        self.op = Some(op);
        self
    }
}

/// The settings the commands read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Operator level that passes the admin re-check without a grant.
    pub op_fallback_level: u8,
    /// Warnings before the automatic mute.
    pub warn_limit: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            op_fallback_level: 2,
            warn_limit: 3,
        }
    }
}

/// Runs one parsed `/ruc вЂ¦` line. `literals` is the full literal path
/// (`["ruc", "mute"]`); `args` holds the named values.
pub fn run(
    db: &mut Database,
    settings: &Settings,
    sender: Sender,
    literals: &[String],
    args: &Args<'_>,
    now: i64,
) -> Outcome {
    let lit = |i: usize| -> Option<&str> { literals.get(i).map(|s| s.as_str()) };
    match lit(0) {
        Some("ruc") | Some("ruchat") => {}
        _ => return Outcome::default().refuse("unknown command"),
    }

    // Public: help and one's own moderation state.
    if matches!(lit(1), None | Some("help")) {
        return help();
    }
    if lit(1) == Some("info") {
        return self_info(db, &sender.uuid, now);
    }

    if !sender.admin_ok {
        return Outcome::default().refuse("you do not have permission to use this command");
    }

    let user = || -> Result<&str, Outcome> {
        args.user
            .ok_or_else(|| Outcome::default().refuse("usage: the command needs a player"))
    };

    match (lit(1), lit(2)) {
        // ----- mutes ----------------------------------------------------
        (Some("mute"), _) => {
            let uuid = match user() {
                Ok(uuid) => uuid,
                Err(out) => return out,
            };
            let duration = args.duration.unwrap_or("perm");
            let until = match parse_duration(duration) {
                Ok(until) => until.map(|secs| now.saturating_add(secs)),
                Err(e) => return Outcome::default().refuse(e),
            };
            let reason = args.text.unwrap_or("").trim().to_owned();
            let by = display_of(&sender);
            db.mute_set(
                uuid,
                Mute {
                    reason: reason.clone(),
                    by: by.clone(),
                    until,
                },
            );
            let mut out = Outcome::default().saved();
            out.lines.push(match until {
                Some(until) => format!(
                    "'{}' muted until {} (by {}): {}",
                    uuid,
                    format_remaining(until, now),
                    by,
                    show_reason(&reason)
                ),
                None => format!("'{}' muted permanently (by {}): {}", uuid, by, show_reason(&reason)),
            });
            out
        }
        (Some("unmute"), _) => {
            let uuid = match user() {
                Ok(uuid) => uuid,
                Err(out) => return out,
            };
            if db.mute_remove(uuid) {
                Outcome::default().saved().say(format!("'{}' unmuted", uuid))
            } else {
                Outcome::default().refuse(format!("'{}' is not muted", uuid))
            }
        }
        (Some("mutes"), _) => mute_list(db, now),

        // ----- warnings -------------------------------------------------
        (Some("warn"), _) => {
            let uuid = match user() {
                Ok(uuid) => uuid,
                Err(out) => return out,
            };
            let reason = args.text.unwrap_or("").trim().to_owned();
            let by = display_of(&sender);
            let count = db.warn_add(
                uuid,
                super::model::Warn {
                    reason: reason.clone(),
                    by: by.clone(),
                    at: now,
                },
            );
            let mut out = Outcome::default().saved();
            out.lines.push(format!(
                "'{}' warned ({} of {}): {}",
                uuid,
                count,
                settings.warn_limit,
                show_reason(&reason)
            ));
            if settings.warn_limit > 0 && count as i64 >= settings.warn_limit {
                db.mute_set(
                    uuid,
                    Mute {
                        reason: format!("warn limit ({})", settings.warn_limit),
                        by: "ruchat".to_owned(),
                        until: None,
                    },
                );
                out.lines
                    .push(format!("'{}' reached the warn limit and is now muted", uuid));
            }
            out
        }
        (Some("warns"), _) => {
            let uuid = match user() {
                Ok(uuid) => uuid,
                Err(out) => return out,
            };
            warn_list(db, uuid)
        }
        (Some("unwarn"), _) => {
            let uuid = match user() {
                Ok(uuid) => uuid,
                Err(out) => return out,
            };
            if db.warn_remove_last(uuid) {
                Outcome::default().saved().say(format!("'{}': last warning removed", uuid))
            } else {
                Outcome::default().refuse(format!("'{}' has no warnings", uuid))
            }
        }

        // ----- nicknames ------------------------------------------------
        (Some("nick"), _) => {
            let uuid = match user() {
                Ok(uuid) => uuid,
                Err(out) => return out,
            };
            let nick = args.text.map(str::trim).unwrap_or("");
            if nick.is_empty() || nick.eq_ignore_ascii_case("off") || nick == "-" {
                match db.nick_remove(uuid) {
                    Some(old) => Outcome::default().saved().say(format!("'{}' nickname '{}' removed", uuid, old)),
                    None => Outcome::default().refuse(format!("'{}' has no masked nickname", uuid)),
                }
            } else if valid_nick(nick) {
                db.nick_set(uuid, nick);
                Outcome::default().saved().say(format!("'{}' now shows as '{}'", uuid, nick))
            } else {
                Outcome::default().refuse(
                    "a nickname uses 1-16 letters, digits or '_'",
                )
            }
        }

        // ----- prefixes -------------------------------------------------
        (Some("prefix"), Some("set")) => {
            let uuid = match user() {
                Ok(uuid) => uuid,
                Err(out) => return out,
            };
            let text = args.text.map(str::trim).unwrap_or("");
            if text.is_empty() {
                return Outcome::default().refuse("usage: ruc prefix set <user> <prefix>");
            }
            let mut prefix = db.prefixes.get(uuid).cloned().unwrap_or_default();
            prefix.text = text.to_owned();
            db.prefix_set(uuid, prefix);
            Outcome::default().saved().say(format!("'{}' prefix text set to '{}'", uuid, text))
        }
        (Some("prefix"), Some("image")) => {
            let uuid = match user() {
                Ok(uuid) => uuid,
                Err(out) => return out,
            };
            let image = args.word.unwrap_or("");
            if image.is_empty() {
                return Outcome::default().refuse("usage: ruc prefix image <user> <image.png>");
            }
            let mut prefix = db.prefixes.get(uuid).cloned().unwrap_or_default();
            prefix.image = Some(image.to_owned());
            db.prefix_set(uuid, prefix);
            Outcome::default()
                .saved()
                .say(format!("'{}' prefix image set to '{}'", uuid, image))
                .with_op(Op::PackRebuild)
        }
        (Some("prefix"), Some("off")) => {
            let uuid = match user() {
                Ok(uuid) => uuid,
                Err(out) => return out,
            };
            if db.prefix_remove(uuid) {
                Outcome::default().saved().say(format!("'{}' prefix removed", uuid))
            } else {
                Outcome::default().refuse(format!("'{}' has no prefix", uuid))
            }
        }
        (Some("prefix"), _) => Outcome::default()
            .refuse("usage: ruc prefix set|image|off <user> вЂ¦"),

        // ----- spy ------------------------------------------------------
        (Some("spy"), _) => {
            let uuid = match user() {
                Ok(uuid) => uuid,
                Err(out) => return out,
            };
            let on = match args.word {
                Some("on") => true,
                Some("off") => false,
                _ => !db.spy_on(uuid),
            };
            let on = db.spy_set(uuid, on);
            Outcome::default()
                .saved()
                .say(format!("'{}' spy {}", uuid, if on { "on" } else { "off" }))
        }

        // ----- pack -----------------------------------------------------
        (Some("pack"), Some("rebuild")) => Outcome::default().with_op(Op::PackRebuild).say("pack rebuild requested"),
        (Some("pack"), Some("push")) => Outcome::default()
            .with_op(Op::PackPush)
            .say(match args.user {
                Some(uuid) => format!("pack push requested for '{}'", uuid),
                None => "pack push requested for everyone".to_owned(),
            }),
        (Some("pack"), _) => Outcome::default().refuse("usage: ruc pack rebuild|push [user]"),

        // ----- misc -----------------------------------------------------
        (Some("reload"), _) => Outcome::default().with_op(Op::Reload).say("reload requested"),
        _ => help(),
    }
}

fn display_of(sender: &Sender) -> String {
    if sender.uuid.is_empty() {
        "console".to_owned()
    } else {
        sender.uuid.clone()
    }
}

fn show_reason(reason: &str) -> String {
    if reason.is_empty() {
        "(no reason)".to_owned()
    } else {
        reason.to_owned()
    }
}

fn valid_nick(nick: &str) -> bool {
    let bytes = nick.as_bytes();
    (1..=16).contains(&bytes.len())
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

fn mute_list(db: &Database, now: i64) -> Outcome {
    if db.mutes.is_empty() {
        return Outcome::default().say("no mutes are set");
    }
    let mut out = Outcome::default();
    for (uuid, mute) in &db.mutes {
        let state = match mute.until {
            None => "permanent".to_owned(),
            Some(until) => format!("until {} (left {})", until, format_remaining(until, now)),
        };
        out.lines.push(format!(
            "  {}: {} by {}: {}",
            uuid,
            state,
            mute.by,
            show_reason(&mute.reason)
        ));
    }
    out
}

fn warn_list(db: &Database, uuid: &str) -> Outcome {
    match db.warns.get(uuid) {
        None => Outcome::default().say(format!("'{}' has no warnings", uuid)),
        Some(list) => {
            let mut out = Outcome::default();
            out.lines.push(format!("'{}' has {} warning(s):", uuid, list.len()));
            for warn in list {
                out.lines.push(format!(
                    "  at {} by {}: {}",
                    warn.at,
                    warn.by,
                    show_reason(&warn.reason)
                ));
            }
            out
        }
    }
}

fn self_info(db: &Database, uuid: &str, now: i64) -> Outcome {
    let mut out = Outcome::default();
    let state = match db.mute_active(uuid, now) {
        Some(mute) => match mute.until {
            Some(until) => format!("muted, {} left: {}", format_remaining(until, now), show_reason(&mute.reason)),
            None => format!("muted permanently: {}", show_reason(&mute.reason)),
        },
        None => "not muted".to_owned(),
    };
    out.lines.push(format!("you are {}", state));
    let warns = db.warns.get(uuid).map(Vec::len).unwrap_or(0);
    out.lines.push(format!("warnings: {}", warns));
    out.lines.push(format!(
        "nickname: {}",
        db.nick_of(uuid).unwrap_or("(real name)")
    ));
    out
}

fn help() -> Outcome {
    Outcome::default()
        .say("RuChat вЂ” chat moderation and cosmetics for Horizon")
        .say("ruc info вЂ” your mute/warn state")
        .say("ruc msg <user> <text>, ruc reply <text>")
        .say("ruc mute <user> <30m|2h|7d|perm> [reason], ruc unmute <user>, ruc mutes")
        .say("ruc warn <user> [reason], ruc warns <user>, ruc unwarn <user>")
        .say("ruc nick <user> <nick|off>")
        .say("ruc prefix set|image|off <user> вЂ¦, ruc spy [on|off]")
        .say("ruc pack rebuild|push [user], ruc reload")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn console() -> Sender {
        Sender {
            admin_ok: true,
            uuid: String::new(),
        }
    }

    fn args<'a>(
        user: Option<&'a str>,
        duration: Option<&'a str>,
        text: Option<&'a str>,
        word: Option<&'a str>,
    ) -> Args<'a> {
        Args {
            user,
            user2: None,
            duration,
            text,
            word,
        }
    }

    fn run_line(db: &mut Database, sender: Sender, line: &str, a: &Args<'_>) -> Outcome {
        let literals: Vec<String> = line.split_whitespace().map(String::from).collect();
        let settings = Settings::default();
        run(db, &settings, sender, &literals, a, 1000)
    }

    #[test]
    fn info_is_public() {
        let mut db = Database::default();
        let sender = Sender {
            admin_ok: false,
            uuid: "u1".to_owned(),
        };
        let out = run_line(&mut db, sender, "ruc info", &args(None, None, None, None));
        assert!(out.lines.iter().any(|l| l.contains("not muted")));
    }

    #[test]
    fn admin_check_blocks_mutations() {
        let mut db = Database::default();
        let sender = Sender {
            admin_ok: false,
            uuid: "u1".to_owned(),
        };
        let out = run_line(&mut db, sender, "ruc mutes", &args(None, None, None, None));
        assert!(out.lines.iter().any(|l| l.contains("do not have permission")));
    }

    #[test]
    fn mute_and_unmute_round_trip() {
        let mut db = Database::default();
        let out = run_line(
            &mut db,
            console(),
            "ruc mute",
            &args(Some("u1"), Some("30m"), Some("spam"), None),
        );
        assert!(out.save);
        assert!(out.lines.iter().any(|l| l.contains("muted until")));
        assert!(db.mute_active("u1", 1000).is_some());
        let out = run_line(&mut db, console(), "ruc unmute", &args(Some("u1"), None, None, None));
        assert!(out.lines.iter().any(|l| l.contains("unmuted")));
        assert!(db.mute_active("u1", 1000).is_none());
    }

    #[test]
    fn permanent_mute_reports_permanent() {
        let mut db = Database::default();
        let out = run_line(
            &mut db,
            console(),
            "ruc mute",
            &args(Some("u2"), Some("perm"), Some("toxic"), None),
        );
        assert!(out.lines.iter().any(|l| l.contains("permanently")));
        assert!(db.mute_active("u2", 999_999).is_some());
    }

    #[test]
    fn bad_duration_refuses() {
        let mut db = Database::default();
        let out = run_line(
            &mut db,
            console(),
            "ruc mute",
            &args(Some("u1"), Some("30x"), None, None),
        );
        assert!(out.lines.iter().any(|l| l.contains("not a duration")));
    }

    #[test]
    fn warn_limit_auto_mutes() {
        let mut db = Database::default();
        let settings = Settings::default();
        for _ in 0..settings.warn_limit {
            let out = run_line(
                &mut db,
                console(),
                "ruc warn",
                &args(Some("u1"), None, Some("rule 4"), None),
            );
            assert!(out.save);
        }
        assert!(db.mute_active("u1", 1000).is_some());
    }

    #[test]
    fn nick_set_and_off() {
        let mut db = Database::default();
        let out = run_line(
            &mut db,
            console(),
            "ruc nick",
            &args(Some("u1"), None, Some("MaskedNick"), None),
        );
        assert!(out.lines.iter().any(|l| l.contains("MaskedNick")));
        assert_eq!(db.nick_of("u1"), Some("MaskedNick"));
        let out = run_line(
            &mut db,
            console(),
            "ruc nick",
            &args(Some("u1"), None, Some("off"), None),
        );
        assert!(out.lines.iter().any(|l| l.contains("removed")));
        assert_eq!(db.nick_of("u1"), None);
        let out = run_line(
            &mut db,
            console(),
            "ruc nick",
            &args(Some("u1"), None, Some("bad nick!"), None),
        );
        assert!(out.lines.iter().any(|l| l.contains("1-16 letters")));
    }

    #[test]
    fn prefix_set_image_off() {
        let mut db = Database::default();
        let out = run_line(
            &mut db,
            console(),
            "ruc prefix set",
            &args(Some("u1"), None, Some("[VIP]"), None),
        );
        assert!(out.lines.iter().any(|l| l.contains("[VIP]")));
        let out = run_line(
            &mut db,
            console(),
            "ruc prefix image",
            &args(Some("u1"), None, None, Some("vip.png")),
        );
        assert_eq!(out.op, Some(Op::PackRebuild));
        assert_eq!(
            db.prefixes.get("u1").map(|p| p.image.clone()),
            Some(Some("vip.png".to_owned()))
        );
        let out = run_line(&mut db, console(), "ruc prefix off", &args(Some("u1"), None, None, None));
        assert!(out.lines.iter().any(|l| l.contains("removed")));
        assert!(!db.prefix_remove("u1"));
    }

    #[test]
    fn spy_toggle_reports_state() {
        let mut db = Database::default();
        let out = run_line(&mut db, console(), "ruc spy", &args(Some("u1"), None, None, None));
        assert!(out.lines.iter().any(|l| l.contains("spy on")));
        let out = run_line(
            &mut db,
            console(),
            "ruc spy",
            &args(Some("u1"), None, None, Some("off")),
        );
        assert!(out.lines.iter().any(|l| l.contains("spy off")));
    }

    #[test]
    fn pack_ops_report() {
        let mut db = Database::default();
        let out = run_line(&mut db, console(), "ruc pack rebuild", &args(None, None, None, None));
        assert_eq!(out.op, Some(Op::PackRebuild));
        let out = run_line(&mut db, console(), "ruc pack push", &args(Some("u1"), None, None, None));
        assert_eq!(out.op, Some(Op::PackPush));
        let out = run_line(&mut db, console(), "ruc reload", &args(None, None, None, None));
        assert_eq!(out.op, Some(Op::Reload));
    }

    #[test]
    fn unknown_roots_refuse() {
        let mut db = Database::default();
        let out = run_line(&mut db, console(), "notruc info", &args(None, None, None, None));
        assert!(out.lines.iter().any(|l| l.contains("unknown command")));
    }
}
