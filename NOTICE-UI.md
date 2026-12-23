# NOTICE-UI

Third-party material used by the TelRus Drive interfaces in `app-android/` and `windows/`.
The engine has its own notice in `NOTICE-CORE.md`.

The interface code was written for this repository. No source code, text or artwork was copied
from the projects listed under "Studied, not copied".

## Bundled files

### Plus Jakarta Sans

Copyright 2020 The Plus Jakarta Sans Project Authors
(https://github.com/tokotype/PlusJakartaSans). SIL Open Font License 1.1,
https://openfontlicense.org.

- Android: static instances at weights 400, 500, 600 and 700, `res/font/plus_jakarta_*.ttf`.
- Windows: subset instances with tabular digits as the default digits. They are modified
  versions and are therefore named "TelRus Sans Tabular", `assets/fonts/TelRusSansTabular-*.ttf`.
  The derived files stay under the same license.

### Material Symbols Rounded

Copyright Google LLC. Apache License 2.0, https://www.apache.org/licenses/LICENSE-2.0.
Used as Android vector drawables, `res/drawable/ic_*.xml`. The paths were converted from SVG.

### Lucide

Copyright (c) for portions of Lucide are held by Cole Bemis 2013-2022 as part of Feather (MIT).
All other copyright (c) for Lucide are held by Lucide Contributors 2022. ISC License,
https://lucide.dev/license. Used as a font subset, `assets/fonts/lucide-subset.ttf`.

Permission to use, copy, modify, and/or distribute this software for any purpose with or without
fee is hereby granted, provided that the above copyright notice and this permission notice appear
in all copies. The software is provided "as is" and the author disclaims all warranties.

## Direct dependencies, Windows

| Crate | License |
|---|---|
| eframe, egui, egui_kittest | MIT OR Apache-2.0 |
| image | MIT OR Apache-2.0 |
| notify | CC0-1.0 |
| pollster | Apache-2.0 OR MIT |
| qrcodegen | MIT |
| rfd | MIT |
| serde | MIT OR Apache-2.0 |
| tokio | MIT |
| toml | MIT OR Apache-2.0 |
| tray-icon | MIT OR Apache-2.0 |
| webbrowser | MIT OR Apache-2.0 |
| windows-sys | MIT OR Apache-2.0 |
| winresource | MIT |
| zeroize | Apache-2.0 OR MIT |

Exact versions are in `windows/Cargo.lock`. eframe pulls in its default interface fonts only
when the `default_fonts` feature is on. It is off here.

## Direct dependencies, Android

| Library | License |
|---|---|
| AndroidX (Compose, Activity, Lifecycle, Navigation, Work, DataStore, Biometric, Media3) | Apache-2.0 |
| Kotlin, kotlinx.coroutines | Apache-2.0 |
| Java Native Access (JNA) | LGPL-2.1-or-later OR Apache-2.0, used under Apache-2.0 |
| ZXing core | Apache-2.0 |
| UniFFI generated bindings | MPL-2.0 generator, output belongs to this project |

Exact versions are in `app-android/gradle/libs.versions.toml`.

## Studied, not copied

- TeleDrive by Mahmud0808, Apache-2.0: list of screens and flows.
- Orion Store, GPL-3.0: general impression of a native Android catalogue. No code or assets.
- teldrive by tgdrive, no license file found at the repository root: bot pool concepts only.
- superpowers and agent-skills, MIT, and the public Anthropic skills repository: working method.

"Telegram" is a trademark of its owner. This project is not affiliated with Telegram.
