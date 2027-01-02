//! The hook handlers the crate root's `Hooks` impl delegates to.

use mod_api::{
    Command, CommandArgumentValue, CommandInvocation, CommandSource, Config, ConfigFile,
    ConfigKind, ConfigLoadingEvent, ConfigReloadingEvent, Flow, HostSide, NodeDefault,
    PermissionNode, PermissionNodes, PermissionValueType, RegisterCommandsEvent,
    RegisterConfigsEvent, RegisterNodeCommandsEvent, Registrar, RunModCommandEvent, ServerHost,
    Text,
};

use super::args::{ImageArgument, TimeArgument, UserArgument, on_off_argument};
use super::packglue;
use super::state::{self, CONFIG_FILE, MOD_ID, PREFIXES_FILE};
use super::text;

// ----- registration ---------------------------------------------------------

pub(crate) fn register(r: &mut dyn Registrar, _cx: &mod_api::RegistrationContext) {
    r.register_command_argument("ruchat:user", UserArgument);
    r.register_command_argument("ruchat:time", TimeArgument);
    r.register_command_argument("ruchat:image", ImageArgument);
    r.register_command_argument("ruchat:onoff", on_off_argument());
}

pub(crate) fn register_configs(_host: HostSide<'_>, event: &mut RegisterConfigsEvent<'_>) {
    event.configs.push(
        Config::new(MOD_ID, ConfigKind::Common, state::default_config_toml()).file(CONFIG_FILE),
    );
    event.configs.push(
        Config::new(MOD_ID, ConfigKind::Common, state::default_prefixes_toml()).file(PREFIXES_FILE),
    );
}

pub(crate) fn config_loading(_host: HostSide<'_>, event: &mut ConfigLoadingEvent<'_>) {
    apply_config(event.config);
}

pub(crate) fn config_reloading(_host: HostSide<'_>, event: &mut ConfigReloadingEvent<'_>) {
    apply_config(event.config);
}

fn apply_config(config: &ConfigFile) {
    if config.mod_id != MOD_ID {
        return;
    }
    match config.file.as_str() {
        CONFIG_FILE => match crate::core::parse_config(&config.text) {
            Ok(new_config) => {
                state::write(|engine| engine.config = new_config);
                log("config.toml applied");
            }
            Err(e) => log(format!("config.toml refused, keeping the previous one: {}", e)),
        },
        PREFIXES_FILE => match crate::core::parse_prefixes(&config.text) {
            Ok(groups) => {
                state::write(|engine| engine.group_prefixes = groups);
                log("prefixes.toml applied");
            }
            Err(e) => log(format!("prefixes.toml refused, keeping the previous set: {}", e)),
        },
        _ => {}
    }
}

// ----- permission nodes -----------------------------------------------------

/// The Boolean nodes RuChat asks about, with their op-level defaults. With
/// RuPerms installed these are answered by the ruperms:handler; without it
/// the built-in handler answers from these defaults.
pub(crate) fn permission_gather_nodes(event: &mut mod_api::PermissionGatherNodesEvent<'_>) {
    declare(event.nodes, "ruchat.msg", 0);
    declare(event.nodes, "ruchat.spy", 2);
    declare(event.nodes, "ruchat.mute", 2);
    declare(event.nodes, "ruchat.warn", 2);
    declare(event.nodes, "ruchat.nick", 2);
    declare(event.nodes, "ruchat.prefix", 2);
    declare(event.nodes, "ruchat.pack", 3);
    declare(event.nodes, "ruchat.admin", 3);
}

fn declare(nodes: &mut dyn PermissionNodes, name: &str, level: u8) {
    let _ = nodes.add(
        PermissionNode::new(name, PermissionValueType::Boolean),
        NodeDefault::Level(mod_api::PermissionLevel::from_level(level as i32)),
    );
}

// ----- lifecycle ------------------------------------------------------------

pub(crate) fn server_started(host: &mut dyn ServerHost, _event: &mut mod_api::ServerStartedEvent) {
    for note in state::load_config(host.config_files()) {
        log(note);
    }
    for note in state::load_database(host) {
        log(note);
    }
    if let Some(note) = state::save_database(host) {
        log(note);
    }
    log("ruchat started");
}

pub(crate) fn server_stopping(host: &mut dyn ServerHost, _event: &mut mod_api::ServerStoppingEvent) {
    if let Some(note) = state::save_database(host) {
        log(note);
    }
}

pub(crate) fn player_logged_in(
    host: &mut dyn ServerHost,
    event: &mut mod_api::PlayerLoggedInEvent<'_>,
) {
    let key = state::uuid_key(event.player);
    state::write(|engine| {
        engine.names.insert(key.clone(), event.name.to_owned());
    });
    // Masked nickname: Tab list now; chat and nametags come from the
    // name-format hook.
    let nick = state::read(|engine| engine.db.nick_of(&key).map(String::from));
    if let Some(nick) = nick {
        if let Some(player) = host.player(event.player) {
            let _ = player.set_list_name(host, Some(nick_name_text(&nick)));
        }
    }
    // Auto-push the pack (a no-op without pack.url).
    let auto = state::read(|engine| engine.config.pack_auto_push);
    if auto {
        packglue::push_to(host, &key);
    }
}

/// The nickname as a styled component.
fn nick_name_text(nick: &str) -> Text {
    Text::literal(nick.to_owned())
}

// ----- display names --------------------------------------------------------

pub(crate) fn player_name_format(
    _context: &dyn mod_api::LoopContext,
    event: &mut mod_api::PlayerNameFormatEvent<'_>,
) {
    // The hook runs wherever vanilla builds a display name (chat lines,
    // join/leave, nametags). Map the real name to our key, then apply the
    // masked nickname. On a client install the engine is empty and nothing
    // matches, so the name passes through unchanged.
    let real = event.username.plain();
    let nick = state::read(|engine| {
        let Some(key) = engine
            .names
            .iter()
            .find(|(_, name)| name.as_str() == real)
            .map(|(key, _)| key.clone())
        else {
            return None;
        };
        engine.db.nick_of(&key).map(String::from)
    });
    if let Some(nick) = nick {
        *event.displayname = Text::literal(nick);
    }
}

// ----- chat -----------------------------------------------------------------

pub(crate) fn server_chat(host: &mut dyn ServerHost, event: &mut mod_api::ServerChatEvent<'_>) -> Flow {
    let key = state::uuid_key(event.player);
    let username = event.username.to_owned();
    let raw = event.raw_text.to_owned();
    let now = state::now();

    // The word filter removes the line before delivery and warns.
    let filtered = state::read(|engine| {
        engine
            .config
            .filter
            .iter()
            .any(|word| !word.is_empty() && raw.to_lowercase().contains(&word.to_lowercase()))
    });
    if filtered {
        event.cancelled = true;
        log(format!("removed a chat line from {} (word filter)", key));
        state::write(|engine| {
            let count = engine.db.warn_add(
                &key,
                crate::core::Warn {
                    reason: "word filter".to_owned(),
                    by: "ruchat".to_owned(),
                    at: now,
                },
            );
            engine.dirty = true;
            if engine.config.warn_limit > 0 && count as i64 >= engine.config.warn_limit {
                engine.db.mute_set(
                    &key,
                    crate::core::Mute {
                        reason: format!("warn limit ({})", engine.config.warn_limit),
                        by: "ruchat".to_owned(),
                        until: None,
                    },
                );
            }
        });
        return Flow::Cancel;
    }

    // Muted players' lines are removed before delivery.
    let mute = state::read(|engine| {
        if engine.loaded {
            engine
                .db
                .mute_active(&key, now)
                .map(|m| (m.reason.clone(), m.until))
        } else {
            None
        }
    });
    if let Some((reason, until)) = mute {
        let line = match until {
            Some(until) => format!(
                "you are muted, {} left: {}",
                crate::core::format_remaining(until, now),
                show_reason(&reason)
            ),
            None => format!("you are muted permanently: {}", show_reason(&reason)),
        };
        if let Some(player) = host.player(event.player) {
            let _ = player.tell(host, text::colored(&line, "#FF5555"));
        }
        return Flow::Cancel;
    }

    // Rebuild the line with the prefix and the masked nickname.
    let (config, prefix, nick) = state::read(|engine| {
        (
            engine.config.clone(),
            engine.db.prefixes.get(&key).cloned(),
            engine.db.nick_of(&key).map(String::from),
        )
    });
    let display = nick.unwrap_or_else(|| username.clone());
    let view = prefix.map(|prefix| {
        let glyph = prefix.image.as_ref().and_then(|image| {
            state::read(|engine| {
                engine
                    .pack_images
                    .iter()
                    .position(|file| &file.name == image)
                    .and_then(|index| char::from_u32(crate::core::GLYPH_BASE as u32 + index as u32))
            })
        });
        text::prefix_view(&prefix, glyph, &config.pack_fallback)
    });
    *event.message = text::chat_line(&config, view.as_ref(), &display, &username, &raw);
    Flow::Continue
}

fn show_reason(reason: &str) -> String {
    if reason.is_empty() {
        "(no reason)".to_owned()
    } else {
        reason.to_owned()
    }
}

// ----- whispers (DMs) -------------------------------------------------------

pub(crate) fn whisper_recipient(
    host: &mut dyn ServerHost,
    event: &mut mod_api::WhisperRecipientEvent<'_>,
) -> Flow {
    let sender_key = state::uuid_key(event.sender);
    let recipient_key = state::uuid_key(event.recipient);
    let now = state::now();

    // A muted player's whispers are removed before delivery.
    let muted = state::read(|engine| {
        if engine.loaded {
            engine.db.mute_active(&sender_key, now).is_some()
        } else {
            false
        }
    });
    if muted {
        return Flow::Cancel;
    }

    // Spy: show the whisper to the listeners. The hook fires once per placed
    // receiver, so de-duplicate by (sender, recipient, message) within a few
    // seconds.
    let seen_key = format!("{}\u{1}{}\u{1}{}", sender_key, recipient_key, event.message);
    let fresh = {
        let mut seen = state::spy_seen().lock().unwrap_or_else(|e| e.into_inner());
        seen.retain(|(_, at)| now - *at < 5);
        if seen.iter().any(|(k, _)| *k == seen_key) {
            false
        } else {
            seen.push((seen_key, now));
            true
        }
    };
    if fresh {
        let listeners = state::read(|engine| {
            engine
                .db
                .spy_list()
                .into_iter()
                .filter(|uuid| *uuid != sender_key && *uuid != recipient_key)
                .collect::<Vec<_>>()
        });
        if !listeners.is_empty() {
            let recipient_name = state::read(|engine| {
                engine
                    .names
                    .get(&recipient_key)
                    .cloned()
                    .unwrap_or_else(|| recipient_key.clone())
            });
            let line = text::spy_line(event.sender_name, &recipient_name, event.message);
            for uuid in listeners {
                if let Some(uuid) = state::uuid_of(&uuid) {
                    if let Some(listener) = host.player(uuid) {
                        let _ = listener.tell(host, line.clone());
                    }
                }
            }
        }
    }
    Flow::Continue
}

// ----- commands -------------------------------------------------------------

/// Every admin usage with the node that gates it. The `head` is the first
/// literal after `ruc`.
const ADMIN_USAGES: &[(&str, &str)] = &[
    ("mute", "ruc mute <user:ruchat:user> <time:ruchat:time> [reason:text]"),
    ("mute", "ruc mute <user:ruchat:user> perm [reason:text]"),
    ("unmute", "ruc unmute <user:ruchat:user>"),
    ("mutes", "ruc mutes"),
    ("warn", "ruc warn <user:ruchat:user> [reason:text]"),
    ("warns", "ruc warns <user:ruchat:user>"),
    ("unwarn", "ruc unwarn <user:ruchat:user>"),
    ("nick", "ruc nick <user:ruchat:user> [nick:text]"),
    ("prefix", "ruc prefix set <user:ruchat:user> [prefix:text]"),
    ("prefix", "ruc prefix image <user:ruchat:user> <image:ruchat:image>"),
    ("prefix", "ruc prefix off <user:ruchat:user>"),
    ("spy", "ruc spy [user:ruchat:user] [onoff:ruchat:onoff]"),
    ("pack", "ruc pack rebuild"),
    ("pack", "ruc pack push [user:ruchat:user]"),
    ("reload", "ruc reload"),
];

pub(crate) fn register_commands(
    _host: &mut dyn ServerHost,
    event: &mut RegisterCommandsEvent<'_>,
) {
    // Public usages: help and one's own moderation state.
    event.commands.push(Command::new("ruc"));
    event.commands.push(Command::new("ruc info"));
}

pub(crate) fn register_node_commands(
    _host: &mut dyn ServerHost,
    event: &mut RegisterNodeCommandsEvent<'_>,
) {
    for (head, usage) in ADMIN_USAGES {
        let node = PermissionNode::new(*head, PermissionValueType::Boolean);
        event.commands.push(Command::op(usage, 2).with_node(&node));
    }
}

pub(crate) fn run_mod_command(
    host: &mut dyn ServerHost,
    event: &mut RunModCommandEvent<'_>,
) -> Flow {
    let invocation: &CommandInvocation = event.command;
    let literals = invocation.literals.clone();
    // Pass foreign commands through: the chain stops at the first mod that
    // cancels, so swallowing someone else's `/rup` breaks the other mods.
    if !matches!(
        literals.first().map(|s| s.as_str()),
        Some("ruc") | Some("ruchat")
    ) {
        return Flow::Continue;
    }
    let head = literals.get(1).cloned().unwrap_or_default();

    let sender_uuid = match event.source {
        CommandSource::Player { player, .. } => state::uuid_key(player.uuid()),
        _ => String::new(),
    };

    // The re-check: the game already enforced the usage's node for players;
    // functions and command blocks run at the usage level, which we mirror.
    let admin_ok = match event.source {
        CommandSource::Player { .. } => true,
        other => other.permission().level() >= state::read(|engine| engine.config.op_fallback_level),
    };

    let owned = owned_args(invocation);
    let args = crate::core::Args {
        user: owned.user.as_deref(),
        user2: None,
        duration: owned.duration.as_deref(),
        text: owned.text.as_deref(),
        word: owned.word.as_deref(),
    };
    let sender = crate::core::Sender {
        admin_ok,
        uuid: sender_uuid.clone(),
    };

    let settings = state::read(|engine| engine.settings());
    let outcome = state::write(|engine| {
        crate::core::run(&mut engine.db, &settings, sender, &literals, &args, state::now())
    });

    // Effects the core cannot do itself.
    match outcome.op {
        Some(crate::core::Op::Reload) => {
            for note in state::load_config(host.config_files()) {
                log(note);
            }
            for note in state::load_database(host) {
                log(note);
            }
        }
        Some(crate::core::Op::PackRebuild) => {
            for note in packglue::rebuild(host) {
                log(note);
            }
        }
        Some(crate::core::Op::PackPush) => match args.user {
            Some(key) => {
                if packglue::push_to(host, key) {
                    log(format!("pack pushed to {}", key));
                } else {
                    log(format!("pack push failed for {} (offline or no pack url)", key));
                }
            }
            None => {
                packglue::push_everyone(host);
                log("pack pushed to every online player");
            }
        },
        None => {}
    }
    if outcome.save {
        if let Some(note) = state::save_database(host) {
            log(note);
        }
    }

    // Feedback.
    let feedback_prefix = state::read(|engine| engine.config.feedback_prefix.clone());
    for line in &outcome.lines {
        let text = Text::literal(format!("{}{}", feedback_prefix, line));
        match event.source {
            CommandSource::Player { player, .. } => {
                let _ = player.tell(host, text);
            }
            _ => {
                let _ = host.commands().feedback(text);
            }
        }
    }

    // Nickname changes refresh the Tab list.
    if head == "nick" {
        if let Some(key) = &owned.user {
            let nick = state::read(|engine| engine.db.nick_of(key).map(String::from));
            if let Some(uuid) = state::uuid_of(key) {
                if let Some(player) = host.player(uuid) {
                    let _ = player.set_list_name(host, nick.map(|n| nick_name_text(&n)));
                }
            }
        }
    }

    Flow::Cancel
}

/// The named values one invocation carries.
struct OwnedArgs {
    user: Option<String>,
    duration: Option<String>,
    text: Option<String>,
    word: Option<String>,
}

fn owned_args(invocation: &CommandInvocation) -> OwnedArgs {
    let mut out = OwnedArgs {
        user: None,
        duration: None,
        text: None,
        word: None,
    };
    let text_of = |value: &CommandArgumentValue| -> Option<String> {
        match value {
            CommandArgumentValue::String(text) => Some(text.clone()),
            CommandArgumentValue::Custom { value, .. } => Some(value.clone()),
            _ => None,
        }
    };
    for argument in &invocation.arguments {
        match argument.name.as_str() {
            "user" | "player" => match &argument.value {
                CommandArgumentValue::Player(player) => {
                    out.user = Some(state::uuid_key(player.uuid()))
                }
                other => out.user = text_of(other),
            },
            "time" => out.duration = text_of(&argument.value),
            "reason" | "text" | "nick" | "prefix" => out.text = text_of(&argument.value),
            "image" | "onoff" => out.word = text_of(&argument.value),
            _ => {}
        }
    }
    out
}

fn log(line: impl std::fmt::Display) {
    println!("ruchat: {}", line);
}
