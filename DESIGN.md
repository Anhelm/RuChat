# RuChat — design

Chat moderation and chat cosmetics for **Horizon** (Minecraft 26.4.1 in Rust). Native mod,
public mod API only (hooks + commands + files), built like RuPerms. Repo: `Anhelm/RuChat`.

## Platform pins (same build as RuPerms)

`api = "0.2"`, game `26.4.1`, horizon `32847fd831fbc510add5a2596e3350a8df2d0790`,
mixins `4b21053b491513f3991272cca1898e39889de06c`, SDK toolchain rust 1.99.1, id `ruchat`.
Local builds: junction `.horizon/sdk/api/crates` → `sdk-32847fd8/crates`, vendored crates via
`.cargo/config.toml` (crates-io → `vendor/`), `cargo test --offline`.

## Verified API surfaces used

| Feature | API |
|---|---|
| Intercept/rewrite chat | hook `server_chat(player_id, player, username, raw_text, message: &mut Text, replies: &mut Vec<Text>, cancel: &mut bool)` — mute ⇒ `cancel=true`; prefix/nick ⇒ rebuild `message` |
| Private-message spy + DM mute | hook `whisper_recipient(sender, sender_name, message, recipient, hidden: &mut bool)` (Flow::Cancel = hidden); fires per recipient |
| Nickname masking | hook `player_name_format(username: &Text, displayname: &mut Text)` (chat lines, join/leave, nametags) + `host.player_set_list_name(player, Some(Text))` (Tab) |
| Resource pack push | `player.push_resource_pack(host, ResourcePackOffer{ id, url, sha1, required, prompt })`; answers via `resource_pack_status_v2`; per-player push |
| Files | `world_data_files()` (database.json, pack.zip, 64 MiB cap), `config_files()` (config/prefixes/images, 4 MiB cap); both atomic |
| Text | `Text::literal(..).with_style(TextStyle{ color:"#RRGGBB", font:"ruchat:default", bold, .. }).append(child)`; `.plain()`; no legacy `§` |
| Permissions | declare nodes in `permission_gather_nodes`; gate usages with `Command::op(usage, lvl).with_node(&node)` (RuPerms answers when installed, built-in op-level default otherwise) |

**Not possible in the API (documented honestly):** deleting an *already delivered* chat line
server-side (no delete-chat packet surface). "Deletion" = pre-delivery removal (mute / word
filter / cancel) + `/ruc spy` monitoring. Registered as a known limitation in README.

## Storage (world data `ruchat/database.json`, format version 1)

```json
{ "version":1,
  "mutes":  { "<uuid>": {"reason":"…","by":"…","until":1234567890} },   // until=null ⇒ permanent
  "warns":  { "<uuid>": [ {"reason":"…","by":"…","at":123} ] },
  "nicks":  { "<uuid>": "MaskedNick" },
  "prefixes": { "<uuid>": {"text":"VIP","color":"#FFAA00","image":"vip.png"} },
  "spy":    { "<uuid>": true } }
```

Config (`config/`, per-process `Common`): `ruchat/config.toml` —
`chat-format = "{prefix}{name}{separator}{message}"`, `separator`, `name-color`, `warn-limit`,
`mute-on-warn-limit = "30m"`, `pack.url`, `pack.required`, `pack.format`, `pack.auto-push`.
`ruchat/prefixes.toml` — `[groups.<group>] prefix/color/image` defaults by RuPerms group
name (best effort: RuChat does not read RuPerms files, admin mirrors group names).
Images: `config/ruchat/images/*.png` (≤ 256×256, PNG IHDR parsed by our reader).

## Image prefixes → auto resource pack

* Every `image` referenced by an active prefix is packed into a generated zip:
  `assets/ruchat/font/default.json` maps codepoints U+E000+i → `ruchat:chat/<name>`
  textures `assets/ruchat/textures/chat/<name>.png`, `pack.mcmeta` (`pack.format` config).
* Core implements: SHA-1, CRC-32, ZIP writer (STORE entries), PNG IHDR parser — all pure,
  unit-tested against golden vectors.
* Zip + SHA-1 written to world data `ruchat/pack.zip`; the same bytes copied to
  `config/ruchat/pack.zip` (a stable folder an admin serves with any static HTTP server).
* `pack.url` (config) + `/ruc pack push [player]` pushes `ResourcePackOffer` (id = fixed
  uuid, sha1 set). On join (config `pack.auto-push`) and after every regeneration, if the
  content hash changed. Prompt: "RuChat prefixes". required per config.
* A player with an image prefix renders it in chat via a child component
  `"\u{E000}"` styled `font: "ruchat:default"`. Players without the pack see a fallback
  (config `pack.fallback = "[VIP]"` text shown instead).

## Chat formatting (`server_chat` rebuild)

`{prefix}{name}{separator}{message}` — prefix component (image glyph or styled text),
name styled `name-color` with `insertion = <real name>` and hover "real: X",
separator, message plain. Mute check first (cancel + tell the sender);
warn word-filter optional (`config.filter = [..]` substring list → cancel + warn).
Unmuted players with no prefix get vanilla-looking `name: message`.

## Commands (all `/ruc …`, node-gated)

| Usage | Node (default) |
|---|---|
| `ruc msg <user:ruchat:user> <text…>` / `ruc reply <text…>` | `ruchat.msg` (Level 0) |
| `ruc spy [on/off]` | `ruchat.spy` (Level 2) |
| `ruc mute <user> <time|perm> [reason…]` / `ruc unmute <user>` / `ruc mutes` | `ruchat.mute` (Level 2) |
| `ruc warn <user> [reason…]` / `ruc warns <user>` / `ruc unwarn <user>` | `ruchat.warn` (Level 2) |
| `ruc nick <user> <nick|off>` | `ruchat.nick` (Level 2) |
| `ruc prefix set <user> <prefix…>` / `ruc prefix image <user> <image>` / `ruc prefix off <user>` | `ruchat.prefix` (Level 2) |
| `ruc prefix group <group> set|image|off` | `ruchat.prefix` |
| `ruc pack rebuild|push [user]` | `ruchat.pack` (Level 3) |
| `ruc reload` | `ruchat.admin` (Level 3) |

`<user:ruchat:user>` resolves online name, known name or UUID hex (like RuPerms' user arg).
Time parser: `30m`, `2h`, `7d`, `perm`. Node defaults declared in `permission_gather_nodes`
so the nodes exist even without RuPerms; with RuPerms installed the admin grants them via
`/rup group … permission set ruchat.mute true`.

## Moderation flow

* Muted sender: `server_chat` cancels the line, sender is told the reason + remaining time;
  DMs cancelled via `whisper_recipient`.
* Warn: stored + told; reaching `warn-limit` auto-mutes for `mute-on-warn-limit`.
* Spy: listeners with `ruchat.spy` node + `spy=true` receive a grey `[SPY] a → b: text`
  line (from `whisper_recipient`, de-duplicated per (sender, recipient, message) tick cache).

## Crate layout

Same as RuPerms: `src/core` (pure: model, storage, sha1, crc32, zip, png, time parser,
commands, config, json/toml-lite) + `src/horizon` (hooks, args, state, text, pack glue) +
`src/lib.rs` entry. `cargo test` covers everything pure; glue checked against the SDK path.
