//! Resource-pack generation and push: reads the images, builds the zip,
//! computes its SHA-1, writes it to the world data (and its export copy), and
//! pushes it to players.

use mod_api::{ResourcePackOffer, ServerHost};

use super::state::{self, PACK_EXPORT_FILE, PACK_FILE};
use crate::core;

/// The pack id: fixed, so pushing the same id again replaces the pack.
const PACK_ID: u128 = 0x7255_4368_6174_0000_0000_0000_0000_0001;

/// Rebuilds the pack from `config/ruchat/images/`; logs what happened.
pub(crate) fn rebuild(host: &mut dyn ServerHost) -> Vec<String> {
    let mut notes: Vec<String> = Vec::new();
    let images = state::load_images(host.config_files());
    if images.is_empty() {
        notes.push("no images in config/ruchat/images/ — pack not rebuilt".to_owned());
        return notes;
    }
    let (build, url, required, prompt) = state::read(|engine| {
        (
            core::build_pack(&images, engine.config.pack_format),
            engine.config.pack_url.clone(),
            engine.config.pack_required,
            engine.config.pack_prompt.clone(),
        )
    });
    for skip in &build.skipped {
        notes.push(format!("pack: skipped {}", skip));
    }
    if build.glyphs.is_empty() {
        notes.push("pack: no valid images, nothing to push".to_owned());
        return notes;
    }

    let zip = core::write_zip(&build.entries);
    let sha1 = core::sha1_hex(&zip);
    if let Err(e) = state::write_data_text(host, PACK_FILE, &zip) {
        notes.push(e);
        return notes;
    }
    // The export copy: a stable path the admin can serve with a static HTTP
    // server (config files are shared per process, unlike world data).
    if let Err(e) = state::write_data_text(host, PACK_EXPORT_FILE, &zip) {
        notes.push(format!("export copy failed: {}", e));
    }
    state::write(|state| state.pack_sha1 = Some(sha1.clone()));
    notes.push(format!(
        "pack rebuilt: {} image(s), sha1 {}, {} bytes ({} + {})",
        build.glyphs.len(),
        sha1,
        zip.len(),
        PACK_FILE,
        PACK_EXPORT_FILE
    ));

    // Push to everyone who needs the update.
    if url.is_empty() {
        notes.push("pack.url is empty — set it in config.toml and push via /ruc pack push".to_owned());
        return notes;
    }
    push_to_all(host, &url, required, &prompt);
    notes.push(format!("pack pushed to every online player ({})", url));
    notes
}

/// The current pack offer, if a pack was built and a url is configured.
fn offer() -> Option<ResourcePackOffer> {
    let (url, sha1, required, prompt) = state::read(|engine| {
        (
            engine.config.pack_url.clone(),
            engine.pack_sha1.clone(),
            engine.config.pack_required,
            engine.config.pack_prompt.clone(),
        )
    });
    if url.is_empty() || sha1.is_none() {
        return None;
    }
    let mut offer = ResourcePackOffer::new(PACK_ID, url);
    offer.sha1 = sha1.unwrap_or_default();
    offer.required = required;
    offer.prompt = Some(mod_api::Text::literal(prompt));
    Some(offer)
}

/// Pushes the pack to one player by UUID key; `false` when they are offline
/// or there is nothing to push.
pub(crate) fn push_to(host: &mut dyn ServerHost, key: &str) -> bool {
    let Some(uuid) = state::uuid_of(key) else {
        return false;
    };
    let Some(player) = host.player(uuid) else {
        return false;
    };
    let Some(offer) = offer() else {
        return false;
    };
    player.push_resource_pack(host, offer).is_ok()
}

/// Pushes the pack to every online player.
pub(crate) fn push_everyone(host: &mut dyn ServerHost) {
    let Some(offer) = offer() else {
        return;
    };
    for player in host.players().server_players() {
        let _ = player.push_resource_pack(host, offer.clone());
    }
}

/// Pushes the pack to every online player (internal, after a rebuild).
fn push_to_all(host: &mut dyn ServerHost, url: &str, required: bool, prompt: &str) {
    let sha1 = state::read(|engine| engine.pack_sha1.clone().unwrap_or_default());
    let mut offer = ResourcePackOffer::new(PACK_ID, url.to_owned());
    offer.sha1 = sha1;
    offer.required = required;
    offer.prompt = Some(mod_api::Text::literal(prompt.to_owned()));
    for player in host.players().server_players() {
        let _ = player.push_resource_pack(host, offer.clone());
    }
}
