# sunrise-holograms

A first-party, modular [DecentHolograms](https://github.com/DecentSoftware-eu/DecentHolograms)-parity hologram engine for [Sunrise](https://github.com/sunrise-org/sunrise) servers.

The crate models holograms the way DecentHolograms does — named holograms with pages, text/icon/head lines, per-viewer visibility and click actions — without depending on a server. Rendering is expressed as minimal spawn/move/update/despawn diffs that a platform adapter applies, so placement, culling and click handling stay pure and testable.

## What it does

- **Model** — `/dh create` at a player's position, multi-line and multi-page holograms, `#ICON:<item>` and `#HEAD:<player>` lines, configurable line spacing, height offset, facing, view range and refresh interval.
- **Per-viewer state** — independent pages per viewer, distance/world culling, throttled placeholder refreshes, and click actions (`NEXT_PAGE`, `PREV_PAGE`, `PAGE:<n>`, `COMMAND:<cmd>`, `CONSOLE:<cmd>`, `MESSAGE:<text>`).
- **Packet diffing** — a render tick emits only the spawns, moves, text updates and despawns a viewer still needs.
- **TOML storage** — versioned `holograms.toml` round-trip with validation of names, lines and settings.

Parity coverage per upstream command and feature is tracked in [`PARITY_LEDGER.toml`](PARITY_LEDGER.toml).

## sunrise-plugin-sdk integration

Built against [`sunrise-plugin-sdk`](https://github.com/darkliro/sunrise-plugin-sdk) v5.0.0.

| Item | Value |
|---|---|
| `Plugin` struct | `HologramsPlugin` |
| Declared API version | `ApiVersion::new(5, 0)` |
| Registered service | `Arc<HologramService>` (`ctx.register_service`) |
| `soft_depends` | none |
| Command | `/hologram` (aliases `/dh`, `/hd`) |

The path dependency in `Cargo.toml` requires `sunrise-plugin-sdk ^5.0.0`; `Cargo.lock` pins 5.0.0, and the plugin advertises API 5.0. A 5.0 host rejects 4.x declarations, so this build loads only on an SDK 5.0 host.

The plugin creates `<data_dir>`, loads `holograms.toml` if present, registers the service and command, and starts one global fixed-rate render task. On disable it cancels the task, saves the store and clears in-memory state.

## Commands

| Command | Permission | Description |
|---|---|---|
| `/hologram create <name>` | `dh.command.create` | Creates a one-line hologram at the sender's position |
| `/hologram delete <name>` (also `del`, `remove`) | `dh.command.delete` | Deletes a hologram and all of its pages |
| `/hologram movehere <name>` (also `move`) | `dh.command.movehere` | Moves a hologram to the sender's position |
| `/hologram line <name> <page> <line> <text>` | `dh.command.line` | Sets a line; `line add <name> <page> <text>` and `line remove <name> <page> <line>` are also accepted |
| `/hologram page <name> add\|insert\|remove ...` | `dh.command.page` | Adds, inserts or removes a page; the first page cannot be removed |
| `/hologram list` | `dh.command.list` | Lists holograms with page and line counts |
| `/hologram reload` | `dh.command.reload` | Re-reads `holograms.toml` |
| `/hologram info <name>` | — | Reports pages, lines and location of one hologram |

Aliases `/dh` and `/hd` are registered on the command spec. Page and line indexes are 1-based.

## Persistence

Holograms live in `<data_dir>/holograms.toml`, written with a `format_version` header. The file is loaded on enable, saved on disable, and re-read by `/hologram reload`. An unsupported format version is rejected instead of being silently rewritten.

## Folia

The plugin schedules one regionless global task with `global_scheduler_mut().run_at_fixed_rate(owner, 1, 20, ..)` — first run after one tick, then once per second. Each run refreshes every online viewer's snapshots and pushes the resulting diffs. The task is cancelled on disable, and Folia ownership is taken from `ctx.folia_owner()`, so the plugin runs on Folia-style schedulers as well as the plain server tick loop.

## Usage

```rust
use sunrise_holograms::line::HologramLine;
use sunrise_holograms::manager::HologramManager;
use sunrise_holograms::{HologramsPlugin, Position};

let mut plugin = HologramsPlugin::new();
let service = plugin.service();

// Outside a running server, drive the manager directly.
let mut manager = HologramManager::new();
manager.create(
    "spawn",
    Position::new("world", 0.5, 65.0, 0.5),
    vec![HologramLine::parse("Welcome!")?],
)?;
```

## Building

Requires Rust 1.95 and edition 2024. The crate depends on a local `../sunrise-plugin-sdk` checkout, so clone [`sunrise-plugin-sdk`](https://github.com/darkliro/sunrise-plugin-sdk) next to this repository before building.

## Testing

```sh
cargo test --locked
```

The suite covers the model, `/dh` routing, viewer culling and diffing, TOML round-trips, and ledger consistency.

## License

PolyForm Shield License 1.0.0, as declared in `Cargo.toml`. This is a source-available license, not an OSI open-source license.
