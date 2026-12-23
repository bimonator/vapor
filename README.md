<img src="docs/overview.jpg" alt="Vapor: library, game page, picks, deals, player graph, controller, disk space and themes">

# Vapor

A game launcher for Windows that keeps Steam, Epic, GOG, emulators and your own `.exe` games in one library. Free, open source, no Vapor account, no tracking.

> Vapor is young. There is no installer or download yet, you build it yourself. What has not been tried on real hardware or accounts is listed under [State](#state).

## What it does

- **One library.** Finds installed games from Steam, Epic, GOG, Ubisoft, Rockstar and EA, and watches a folder for games without a launcher. Own categories, filters by genre and feature.
- **Epic and GOG without their launchers.** Sign in on the shop's own page, then install, update, start and uninstall from Vapor. Downloads can be paused and continued.
- **Steam.** Shows owned games that are not installed, starts installs through Steam, shows achievements and play time.
- **Game page.** Patch notes, achievements, player count and price history, links to guides and wikis.
- **Disk space.** Compress a game with Windows' own compression, move it to another drive, or pack it away until you play it again.
- **Controllers.** Shows the right button symbols, sets light and triggers of a DualSense, and can show a PlayStation controller to a game as an Xbox one.
- **News and deals.** Free games, offers from shops and authorised resellers, articles from game magazines.
- **Emulators.** Set up an emulator and a folder once, the games then stand next to all others with their covers.
- **Picks** when you cannot decide, six pixel art themes, German and English.

## Build it

You need Windows 10 or 11 with WebView2 (part of Windows 11), [Rust](https://rustup.rs) and a GCC for Windows:

```powershell
winget install BrechtSanders.WinLibs.POSIX.UCRT
```

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
```

Then, in the project folder:

```powershell
cargo +stable-x86_64-pc-windows-gnu build --release --features tauri/custom-protocol
```

This takes a few minutes. Start `target\release\game-launcher.exe`, and keep `WebView2Loader.dll` from the same folder next to it.

Some features use separate programs. Put them next to the exe if you want them, everything else works without:

| Feature | File |
|---|---|
| Install from Epic | [`legendary.exe`](https://github.com/legendary-gl/legendary/releases) |
| Install from GOG | [`gogdl.exe`](https://github.com/Heroic-Games-Launcher/heroic-gogdl/releases) |
| PlayStation controller as Xbox | [`viiper.exe`](https://github.com/Alia5/VIIPER/releases), and [HidHide](https://github.com/nefarius/HidHide) and [usbip-win2](https://github.com/vadimgrn/usbip-win2) installed |

The downloads have longer names, rename them to the ones above. Versions and checksums are in [THIRD_PARTY.md](THIRD_PARTY.md).

## Change it

Rust with [Tauri](https://tauri.app) at the back, plain HTML, CSS and JavaScript at the front. No framework, no npm, no bundler: change a file, build, done. [CONTRIBUTING.md](CONTRIBUTING.md) shows where what is and which traps we already fell into.

## State

So far Vapor has run on one PC, with Steam games and an Epic account. Not yet tried for real:

- installing a Steam game from Vapor, and moving or packing away large games
- a full game download from Epic or GOG, and signing in to GOG
- a physical controller: light, triggers and the Xbox translation
- emulators, and importing installed games from Ubisoft, Rockstar and EA

If you try one of these, please tell us in an issue how it went.

## Your data

- Everything stays in `%APPDATA%\com.gamelauncher.app` on your PC. Sign-ins for Epic and GOG are encrypted by Windows. While a download runs or an Epic game starts, the program that does it reads the sign-in from a plain file, which Vapor deletes afterwards.
- Vapor asks other servers directly: Steam, Epic, GOG, CheapShark, GamerPower, SteamGridDB (only with your own key), cover collections and the news feeds. They see your IP address, as with any website.
- Vapor uses the shops' interfaces the way their own launchers do. They are not official and can stop working.

## License

Copyright (C) 2026 bimonator. [GPL-3.0](LICENSE): use it, change it, share it, and keep it open when you share it.

Vapor has nothing to do with Valve, Epic Games, GOG or the other companies named here. Names and pictures of games belong to their owners. The picture above shows open source games, with sample numbers in the panels on the right.
