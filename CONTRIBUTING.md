# Working on Vapor

Bug reports, ideas and pull requests are welcome, in English or German. For something large, open an issue first.

## Test

```powershell
cargo test
```

```powershell
Get-ChildItem tests\*.test.mjs | ForEach-Object { node $_.FullName }
```

`cargo test -- --ignored` also asks the real services and expects Steam with games on this PC. CheapShark blocks an address for a while after too many questions, then its test and the feed tests fail.

Try changes without touching your own library: a second identifier gets its own data folder.

```powershell
$env:TAURI_CONFIG='{"identifier":"com.gamelauncher.test"}'; cargo build --release --features tauri/custom-protocol --target-dir target/test; Remove-Item Env:TAURI_CONFIG
```

Without `--features tauri/custom-protocol` the window stays empty, because the frontend is then not built in.

## Release

1. Raise the version in `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`.
2. Build as in the README, then run `node scripts/package.mjs`. It checks the programs in `Vapor/`, adds all licenses and writes the installer `target/Vapor-Setup.exe` (`scripts/setup.iss`). This needs Inno Setup: `winget install JRSoftware.InnoSetup`.
3. Commit, then create a release with the tag `v<version>` and attach `Vapor-Setup.exe` and `README.md`, nothing else. Vapor compares that tag with its own version to announce updates, and installs them with the attached `Vapor-Setup.exe`, so that name has to stay.

## Where what is

Back, `src-tauri/src/`:

| File | What |
|---|---|
| `lib.rs`, `store.rs` | Commands, starting games, play time; `games.json`, written only through `change_games` |
| `launchers.rs`, `steam.rs`, `folder.rs` | Import from launchers, Steam's local files, the watched folder |
| `accounts.rs`, `loader.rs` | Sign-in and library of Epic and GOG; download, update, start and delete |
| `art.rs`, `retro.rs`, `thumbs.rs` | Pictures from Steam and SteamGridDB, covers of console games, small copies |
| `info.rs`, `feeds.rs`, `market.rs` | Patch notes and achievements; news and deals; players and prices |
| `storage.rs`, `emulators.rs`, `discover.rs`, `library.rs` | Disk space, emulators, finding emulators and ports on the PC, genres and categories |
| `controllers.rs`, `bridge.rs`, `feel.rs` | Detection, translation to Xbox, light and triggers |
| `shots.rs`, `perf.rs`, `running.rs` | Screenshots, numbers over the game, running games and ending them |
| `web.rs`, `settings.rs`, `update.rs` | Shop pages inside Vapor, autostart and bug reports, update check |

Front, `frontend/`: the file names mostly say it. Otherwise `stage.js` is the fan of cards, `pick.js` and `wall.js` the picks, `pads.js` the controller panel, `pet.js` and `pixels.js` the ghost and the themes.

## Rules

- **Never change** the identifier `com.gamelauncher.app` or the name `game-launcher.exe`. Users would lose their library.
- **Text** is written in German in the code and is the key for its translation. Every text needs its English line in `frontend/i18n.js`, a test checks it.
- **Scripts share one namespace.** The same name twice breaks the page, a test checks that too.
- **Pictures** in the front go through `picture()` or `artImg()`, so a small copy is loaded and not the full one.
- **Look:** grey and green, 2px corners, one accent. No gradients on surfaces, no glow, nothing taken from Valve.
- **Safety:** nothing from the network or the page goes into a shell, a path or HTML unchecked. Paths to write to come from a dialog on the Rust side. Errors of the shops pass through `quiet()`, because their addresses can hold tokens.
- **Deleting:** only folders with Vapor's own `.vapor` file and the matching game in it. A folder directly in the user's game folder only goes to the recycle bin (`own_folder`).
- **Licenses:** new parts have to fit GPL-3.0.

## Traps

- The project is built with the GNU toolchain. MSVC has not been tried. `crate-type` stays `rlib`, a cdylib does not link with MinGW.
- Do not animate a CSS variable on `:root`. It restyles every element in every frame and cost 200 MB of memory.
- Animations stop while the window has no focus (`body.away`), so menus can look empty in a window in the background.
- `wanted` in `bridge.rs` and `translates` in `pads.js` have to hold the same rule.
- VIIPER has to listen on `::1`. On 127.0.0.1 plugging in often fails.
- `gogdl` never ends when GOG refuses the sign-in, so `accounts::check_gog` asks first. It is called with `update` and not `download`, because `download` makes a folder of its own.
- Refresh tokens of the shops work once, so only one renewal may run at a time (`TOKENS`).
- `confirm()` is a promise here, the dialog plugin replaces it. Without `await` every question counts as a yes.
- Moving a game leaves a junction in the old place. `*.gl-old` next to a game is the original of a move that was cut short, do not delete it unseen.
