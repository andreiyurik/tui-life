# Work of others in Life

Life itself is under [AGPL-3.0-only](LICENSE). It uses the work below under the licences of its authors.

## In this repository

| What | Where | Licence |
| --- | --- | --- |
| Inter, Copyright 2020 The Inter Project Authors | `android/app/src/main/res/font/inter.ttf` | SIL Open Font License 1.1, [text](android/app/src/main/assets/licenses/inter.txt) |
| JetBrains Mono, Copyright 2020 The JetBrains Mono Project Authors | `android/app/src/main/res/font/jetbrains_mono.ttf` | SIL Open Font License 1.1, [text](android/app/src/main/assets/licenses/jetbrains_mono.txt) |
| Time zone tables from the tz database | `android/app/src/main/assets/zone1970.tab`, `old_zones.txt` | Public domain |
| Gradle wrapper | `android/gradlew`, `gradlew.bat`, `gradle/wrapper/` | Apache-2.0 |

## Downloaded when you build

**OpenTUI** draws the terminal. `scripts/fetch-opentui.sh` downloads its native library 0.9.19 into `vendor/opentui-native`. OpenTUI is MIT, Copyright (c) 2025 opentui. The library contains a decode-only build of FFmpeg 9.0.2 under LGPL-2.1-or-later, and other parts such as Yoga, zlib and libwebp. All their licence texts and the note about the FFmpeg source, `FFMPEG-SOURCE.md`, come with the download.

**Rust packages.** For all systems together Life uses 480; one build uses a part of them.

| Licence | Packages |
| --- | --- |
| MIT, Apache-2.0, BSD, ISC, Zlib, Unlicense or similar, often as a choice | Nearly all |
| Unicode-3.0 | 18, tables of characters |
| MPL-2.0 | 9, UniFFI, for the phone |
| CDLA-Permissive-2.0 | 2, lists of web certificates |
| MIT and LGPL-2.1-or-later | `opentui-sys`, because of the FFmpeg above |

Every package with its licence: `cargo metadata --locked --format-version 1`.

**Android packages.** The app uses AndroidX with Jetpack Compose, CameraX and WorkManager, Kotlin with its coroutines, and ZXing, all under Apache-2.0, and JNA under LGPL-2.1-or-later or Apache-2.0, of which Life takes Apache-2.0. JUnit, under EPL-1.0, is used only by the tests.

## Services

Claude, OpenAI, OpenRouter, Ollama, Garmin and the other names in the guides belong to their owners. Life is not made or approved by them.

