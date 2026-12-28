# RuChat

**English** · [Русский](#русский)

[![CI](https://github.com/Anhelm/RuChat/actions/workflows/ci.yml/badge.svg)](https://github.com/Anhelm/RuChat/actions/workflows/ci.yml)

Chat moderation and chat cosmetics for **[Horizon](https://playhorizon.dev/)** — the Rust
rewrite of Minecraft: Java Edition. A native mod built on the public mod API (no game-code
mixins). Pairs with [RuPerms](https://github.com/Anhelm/RuPerms): every `/ruc` command is gated
by a permission node the Horizon permission service answers — RuPerms' handler when installed,
Horizon's built-in op-level default otherwise.

## Features

* **Mutes** — `/ruc mute <user> 30m [reason]` (temp) or `perm` (permanent); mutes remove the
  message before delivery, public chat and DMs both.
* **Warnings** — `/ruc warn <user> [reason]`, tracked per player; reaching the configured limit
  (`warn-limit`) auto-mutes.
* **Spy** — `/ruc spy` lets a moderator read every private `/msg` (grey `[SPY] a → b: text`).
* **Prefixes** — personal (`/ruc prefix set`) and group (`prefixes.toml`) prefixes, colored,
  rendered before the name in every chat line.
* **Nickname masking** — `/ruc nick <user> <nick>` changes the name in chat, join/leave lines,
  name tags and the Tab list (real name stays in hover and shift-click).
* **Image prefixes → auto resource pack** — drop PNGs into `config/ruchat/images/`, reference
  them with `/ruc prefix image`, and RuChat generates a resource pack (custom font glyphs),
  writes it to `config/ruchat/pack.zip`, and pushes it to clients (`/ruc pack push`, or
  automatically on join once `pack.url` is set).
* **Word filter** — optional case-insensitive substrings that remove a message and warn.

All commands start with `/ruc` (`ruchat` also works).

## Commands

| Usage | Node |
|---|---|
| `ruc info` — your mute/warn state | everyone |
| `ruc msg <user> <text>` / `ruc reply` | `ruchat.msg` |
| `ruc spy [user] [on/off]` | `ruchat.spy` |
| `ruc mute <user> <45s/30m/2h/7d/perm> [reason]` · `ruc unmute <user>` · `ruc mutes` | `ruchat.mute` |
| `ruc warn <user> [reason]` · `ruc warns <user>` · `ruc unwarn <user>` | `ruchat.warn` |
| `ruc nick <user> <nick/off>` | `ruchat.nick` |
| `ruc prefix set/image/off <user> …` | `ruchat.prefix` |
| `ruc pack rebuild` · `ruc pack push [user]` | `ruchat.pack` |
| `ruc reload` | `ruchat.admin` |

Node defaults are op levels (`msg` 0, most 2, `pack`/`admin` 3). With RuPerms installed, grant
them with `/rup group <group> permission set ruchat.mute true` — or any other way the selected
permission handler supports.

## Install

1. Put `ruchat-<version>.hnmod` into the server's `mods/`.
2. (Optional, recommended) install
   [RuPerms](https://github.com/Anhelm/RuPerms) and set `permission-handler=ruperms:handler`
   in `server.properties` — then the `/ruc` nodes become group-manageable.
3. Start the server; `config/ruchat/config.toml` and `prefixes.toml` are created.
4. For image prefixes: put PNGs into `config/ruchat/images/`, run `/ruc pack rebuild`, serve
   `config/ruchat/pack.zip` over any static HTTP server, and set `pack.url` in `config.toml`.

## Known limitation

The Horizon mod API exposes no delete-chat packet, so a message **already delivered** to chat
cannot be removed server-side. RuChat removes messages *before* delivery (mutes, the word
filter) — which is the moderation path servers actually need.

## Build from source

```sh
rustup toolchain install 1.99.1
node tools/fetch-sdk.js     # provisions the pinned SDK into .horizon/sdk/
cargo test
```

`tools/vendor.js` (optional) vendors the registry crates for fully offline builds.

## License

MIT — see [LICENSE](LICENSE). Designed after the moderation model popularized by
[LuckPerms](https://luckperms.net/) and EssentialsChat, implemented from scratch for Horizon.

---

# Русский

[English](#ruchat) · **Русский**

[![CI](https://github.com/Anhelm/RuChat/actions/workflows/ci.yml/badge.svg)](https://github.com/Anhelm/RuChat/actions/workflows/ci.yml)

Модерация и косметика чата для **[Horizon](https://playhorizon.dev/)** — переписанного на Rust
Minecraft: Java Edition. Нативный мод на публичном мод-API (без миксинов в код игры). Работает
в паре с [RuPerms](https://github.com/Anhelm/RuPerms): каждая команда `/ruc` закрыта нодой
пермишенов, которую отвечает сервис пермишенов Horizon — хендлер RuPerms, если он установлен,
иначе ванильный уровень оператора.

## Возможности

* **Муты** — `/ruc mute <игрок> 30m [причина]` (временный) или `perm` (навсегда); сообщения
  замьюченного удаляются до доставки — и в общем чате, и в личных сообщениях.
* **Предупреждения** — `/ruc warn <игрок> [причина]`, учёт по игроку; при достижении лимита
  (`warn-limit`) — автоматический мут.
* **Слежка за ЛС** — `/ruc spy`: модератор видит все приватные `/msg` (серые строки
  `[SPY] кто → кому: текст`).
* **Префиксы** — личные (`/ruc prefix set`) и групповые (`prefixes.toml`), с цветом, выводятся
  перед ником в каждой строке чата.
* **Маскировка ника** — `/ruc nick <игрок> <ник>` меняет имя в чате, строках входа/выхода,
  над головой и в Tab-списке (настоящий ник остаётся в подсказке при наведении и по
  Shift+клику).
* **Картинка вместо префикса → автогенерируемый ресурспак** — положите PNG в
  `config/ruchat/images/`, назначьте их префиксами (`/ruc prefix image`), и RuChat сам соберёт
  ресурспак (свой шрифт с глифами), запишет его в `config/ruchat/pack.zip` и включит клиенту
  (`/ruc pack push`, либо автоматически при входе, если задан `pack.url`).
* **Фильтр слов** — необязательный список подстрок: сообщение удаляется до доставки и
  засчитывается как предупреждение.

Все команды начинаются с `/ruc` (также отвечает `ruchat`).

## Команды

| Команда | Нода |
|---|---|
| `ruc info` — ваши муты и предупреждения | всем |
| `ruc msg <игрок> <текст>` / `ruc reply <текст>` | `ruchat.msg` |
| `ruc spy [игрок] [on/off]` | `ruchat.spy` |
| `ruc mute <игрок> <45s/30m/2h/7d/perm> [причина]` · `ruc unmute <игрок>` · `ruc mutes` | `ruchat.mute` |
| `ruc warn <игрок> [причина]` · `ruc warns <игрок>` · `ruc unwarn <игрок>` | `ruchat.warn` |
| `ruc nick <игрок> <ник/off>` | `ruchat.nick` |
| `ruc prefix set/image/off <игрок> …` | `ruchat.prefix` |
| `ruc pack rebuild` · `ruc pack push [игрок]` | `ruchat.pack` |
| `ruc reload` | `ruchat.admin` |

Ноды по умолчанию равны уровням оператора (`msg` — 0, большинство — 2, `pack`/`admin` — 3).
С установленным RuPerms выдача делается через
`/rup group <группа> permission set ruchat.mute true` — или любым способом выбранного
хендлера пермишенов.

## Установка

1. Положите `ruchat-<версия>.hnmod` в папку `mods/` сервера.
2. (Опционально, рекомендуется) установите
   [RuPerms](https://github.com/Anhelm/RuPerms) и пропишите
   `permission-handler=ruperms:handler` в `server.properties` — тогда ноды `/ruc` можно
   выдавать группами.
3. Запустите сервер; создадутся `config/ruchat/config.toml` и `prefixes.toml`.
4. Для картинок-префиксов: положите PNG в `config/ruchat/images/`, выполните
   `/ruc pack rebuild`, раздавайте `config/ruchat/pack.zip` любым статическим HTTP-сервером
   и укажите `pack.url` в `config.toml`.

## Известное ограничение

В мод-API Horizon нет пакета удаления сообщений, поэтому **уже доставленную** строку чата
нельзя убрать со стороны сервера. RuChat удаляет сообщения *до* доставки (муты, фильтр слов) —
это и есть путь модерации, который нужен серверам на практике.

## Сборка из исходников

```sh
rustup toolchain install 1.99.1
node tools/fetch-sdk.js     # скачает пиннед SDK в .horizon/sdk/
cargo test
```

`tools/vendor.js` (опционально) выкачивает registry-крейты для полностью офлайн-сборки.

## Лицензия

MIT — см. [LICENSE](LICENSE). Модель модерации следует практикам, популяризованным
[LuckPerms](https://luckperms.net/) и EssentialsChat; реализация написана с нуля для Horizon.
