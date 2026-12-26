# Third-party software

These programs ship unchanged with Vapor, the first four in its folder `tools`. Vapor starts them as separate programs.

| File | Program | License | Source |
|---|---|---|---|
| `legendary.exe` | legendary 0.21.1 | GPL-3.0 | https://github.com/legendary-gl/legendary/tree/0.21.1 |
| `gogdl.exe` | heroic-gogdl 1.4.1 | GPL-3.0 | https://github.com/Heroic-Games-Launcher/heroic-gogdl/tree/v1.4.1 |
| `viiper.exe` | VIIPER 0.10.1 | GPL-3.0 | https://github.com/Alia5/VIIPER/tree/v0.10.1 |
| `presentmon.exe` | PresentMon 2.6.1 (console version) | MIT | https://github.com/GameTechDev/PresentMon/tree/v2.6.1 |
| `WebView2Loader.dll` | Microsoft Edge WebView2 SDK 1.0.3800.47 | BSD-style, but the source is not published | https://www.nuget.org/packages/Microsoft.Web.WebView2 |

SHA-256, the same as on GitHub:

- legendary 0.21.1: `6be77857dc0a6dd33ea7442ce8b5291944ec6da53757f81ca95b57ce794baf5b`
- gogdl 1.4.1: `ae91ff7fd5dab8d1231b374cfe6f4c8802cee26a20016f2f34b527df033f1861`
- VIIPER 0.10.1: `813509c17016934e0ed9349c4ff03ab1ad8ba23503aa8c3a9c1b4120f4abdd7f`
- PresentMon 2.6.1: `809c339627136cb618b1c702a330045614d90bed42a9a4c74f0d817d8142845a`

Not included, installed by the user if wanted: HidHide (MIT) and usbip-win2 (BSD-2-Clause) for the controller translation.

The Rust libraries are listed in `Cargo.lock`. All of them have free licenses (MIT, Apache-2.0, BSD, Zlib, Unicode, MPL-2.0), their texts are in the `licenses` folder of the installed Vapor.
