<img src="docs/overview.jpg" alt="Vapor: library, game page, picks, deals, player graph, controller, disk space and themes">

# Vapor

A lightweight game launcher for Windows. Steam, Epic, GOG, emulators and your own `.exe` games stand in one library, so you no longer search through five launchers. Free, open source, no Vapor account, no tracking.

> **This is a beta (0.5.7).** It is the first version meant for everyday use, but errors are still likely. If something goes wrong, please [tell us](https://github.com/bimonator/vapor/issues).

**[Download Vapor](https://github.com/bimonator/vapor/releases/latest)** · [Anleitung auf Deutsch](README.de.md)

## Get started

1. Open the [download page](https://github.com/bimonator/vapor/releases/latest) and click the file that ends in `windows-x64.zip`.
2. Right-click the file and choose **Extract All**. Vapor does not start from inside the zip.
3. Open the new folder and double-click **Vapor.exe**. Keep the other files next to it.
4. Windows shows a blue warning the first time. Click **More info**, then **Run anyway**.

That is all. Nothing gets installed, and games from Steam and other launchers show up by themselves.

**Why the warning?** Windows shows it for every program without a paid signature. The whole source code of Vapor is on this page, and each release names a checksum, so you can check that your file is the original. If Windows blocks Vapor without a **Run anyway**, Smart App Control is on. Leave it on, Vapor is not worth turning it off.

### Epic Games and GOG

1. Click the gear at the top right and go to **Accounts**.
2. Click **Sign in**. The page that opens is the shop's own, Vapor never sees your password.
3. Your games appear in the library. Pick one, click **Install** and choose a folder.

You do not need the Epic Games Launcher or GOG Galaxy for this. Click the button again while it loads to pause or cancel. To delete a game, open its **⋯** menu and choose **Uninstall**. Mods and saves inside the game folder go with it. Keep Vapor open while a game loads.

This part is new and has not seen many games yet. If one does not load, please [tell us](https://github.com/bimonator/vapor/issues). A few games, like VALORANT, only come through their maker's launcher. Vapor tells you when that is the case.

### Steam

Steam itself has to be installed. Vapor finds your games, starts them, and hands installs to Steam.

### Update or remove Vapor

When there is a new version, a button lights up at the top with its number, for example **Get 0.5.8**. One click, and Vapor loads the update, checks it and restarts. Library, keys, accounts and settings stay. This works from 0.5.7 on. Older versions need the new zip once: close Vapor and replace the old folder. To remove Vapor, turn off **Start with Windows** in the settings, then delete the Vapor folder and both folders named `com.gamelauncher.app`, in `%APPDATA%` and in `%LOCALAPPDATA%`. Installed games stay on your PC.

## Light on your PC

Vapor needs little, so your games get the rest. Measured with 141 games on one Windows 11 PC, all its processes together:

| | Memory |
|---|---|
| In use, scrolling through the library | about 160 MB |
| Open, but nobody touches it | about 100 MB, close to 0% CPU |

Behind a game all animations stop and Vapor gives memory back. Once you close it, nothing keeps running. Pictures are kept as small copies, and pages you have seen show their last state at once while Vapor looks for news.

## Removed something by accident?

- **Remove from library** only hides a game. Its files stay, and **Settings > Removed games** brings it back with its play time.
- **Uninstall** really deletes the game folder. Vapor offers it only for games it installed itself.
- Red buttons have to be held for a moment, so a slip does nothing.

## Is my data safe?

- **No password in Vapor.** You sign in on the page of Epic or GOG. Vapor only gets a key for your account, and signing out deletes it.
- **It stays on your PC.** The key is encrypted by Windows and works only for your Windows user. Vapor has no server and collects nothing.
- **One exception to know:** while a game downloads, or while an Epic game starts, the helper program needs the key in a readable file. Vapor deletes it right after.
- **Everyone can check.** All of it is in this repository. No program is perfectly safe, so if you find a hole, please report it [privately](https://github.com/bimonator/vapor/security/advisories/new).

Vapor asks other servers directly: Steam, Epic, GOG, CheapShark, GamerPower, SteamGridDB (only with your own key), cover collections and the news feeds. They see your IP address, as with any website. Vapor uses the shops' interfaces the way their own launchers do. They are not official and can stop working.

## What it does

- **One library.** Finds installed games from Steam, Epic, GOG, Ubisoft, Rockstar and EA, and watches a folder for games without a launcher. Own categories, filters by genre and feature.
- **Epic and GOG without their launchers.** Sign in on the shop's own page, then install, update, start and uninstall from Vapor. Downloads can be paused and continued.
- **Steam.** Shows owned games that are not installed, starts installs through Steam, shows achievements and play time.
- **Game page.** Patch notes, achievements, player count and price history, links to guides and wikis.
- **Disk space.** Compress a game with Windows' own compression, by hand or automatically, move it to another drive, or pack it away until you play it again.
- **Controllers.** Shows the right button symbols, sets light and triggers of a DualSense, and can show a PlayStation controller to a game as an Xbox one.
- **News and deals.** Free games, offers from shops and authorised resellers, articles from game magazines.
- **Emulators.** Set up an emulator and a folder once, the games then stand next to all others with their covers.
- **Picks** when you cannot decide, six pixel art themes, German and English.

## Build it yourself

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

## Join in

Vapor is free for everyone to use, read and change. Found a bug, have an idea, or tested something from the list below? [Open an issue](https://github.com/bimonator/vapor/issues), in English or German. You do not have to be able to code.

Rust with [Tauri](https://tauri.app) at the back, plain HTML, CSS and JavaScript at the front. No framework, no npm, no bundler: change a file, build, done. [CONTRIBUTING.md](CONTRIBUTING.md) shows where what is and which traps we already fell into.

## State

Vapor is in beta. So far it has run on one PC, with Steam games and an Epic account. Not yet tried for real:

- installing a Steam game from Vapor, and moving or packing away large games
- a full game download from Epic or GOG, and signing in to GOG
- a physical controller: light, triggers and the Xbox translation
- emulators, and importing installed games from Ubisoft, Rockstar and EA

If you try one of these, please tell us in an issue how it went.

## License and liability

Copyright (C) 2026 bimonator. [GPL-3.0](LICENSE): use it, change it, share it, and keep it open when you share it.

Vapor comes without any warranty, and you use it at your own risk (sections 15 and 16 of the license). It brings no games along. Which games you add and where they come from is your own responsibility.

Vapor has nothing to do with Valve, Epic Games, GOG or the other companies named here. Names and pictures of games belong to their owners. The picture above shows open source games, with sample numbers in the panels on the right.
