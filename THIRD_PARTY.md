# Third-party software

These programs ship unchanged next to `Vapor.exe`. Vapor starts them as separate programs.

| File | Program | License | Source |
|---|---|---|---|
| `legendary.exe` | legendary 0.21.1 | GPL-3.0 | https://github.com/legendary-gl/legendary/tree/0.21.1 |
| `gogdl.exe` | heroic-gogdl 1.4.1 | GPL-3.0 | https://github.com/Heroic-Games-Launcher/heroic-gogdl/tree/v1.4.1 |
| `viiper.exe` | VIIPER | GPL-3.0 | https://github.com/Alia5/VIIPER |
| `WebView2Loader.dll` | Microsoft Edge WebView2 SDK | Microsoft's own, not open source | https://www.nuget.org/packages/Microsoft.Web.WebView2 |

SHA-256, the same as on GitHub:

- legendary 0.21.1: `6be77857dc0a6dd33ea7442ce8b5291944ec6da53757f81ca95b57ce794baf5b`
- gogdl 1.4.1: `ae91ff7fd5dab8d1231b374cfe6f4c8802cee26a20016f2f34b527df033f1861`

Not included, installed by the user if wanted: HidHide (MIT) and usbip-win2 (BSD-2-Clause) for the controller translation.

The Rust libraries are listed in `Cargo.lock`. All of them have free licenses (MIT, Apache-2.0, BSD, Zlib, Unicode, MPL-2.0).
