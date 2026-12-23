# Third-party notices

n0te itself is proprietary (see [LICENSE](LICENSE): all rights reserved). It is built on, and
ships, software by others. Those components remain under their own licenses, listed here.
Nothing in n0te's license restricts the rights these licenses grant you for the components.

The Windows installer and portable zip carry this file as `THIRD_PARTY_NOTICES.txt` and the
full license texts of pdfium, the fonts, the formula parts and the WebView2 loader in the
`licenses` folder. The iPad app carries
pdfium as `pdfium.framework`.

## Fonts

Bundled in n0te Laptop / n0te Tablet (`crates/desktop/fonts`) and, except Noto Serif, in the
Android app (`android/src/main/res/font`). All under the
[SIL Open Font License 1.1](https://openfontlicense.org); the license texts are next to the
fonts (`*-OFL.txt`, `android/src/main/assets/licenses`) and in `licenses/fonts` of the Windows
packages.

| Font | Copyright |
|---|---|
| CormorantGaramond | Copyright 2015 the Cormorant Project Authors (https://github.com/CatharsisFonts/Cormorant); the SemiBold face is an instance of the variable font |
| Doto | Copyright 2024 The Doto Project Authors (https://github.com/oliverlalan/Doto) |
| PatrickHand | Copyright (c) 2010-2012 Patrick Wagesreiter (mail@patrickwagesreiter.at) |
| PlayfairDisplay | Copyright 2017 The Playfair Display Project Authors (https://github.com/clauseggers/Playfair-Display), with Reserved Font Name "Playfair Display" |
| Silkscreen | Copyright 2001 The Silkscreen Project Authors (https://github.com/googlefonts/silkscreen) |
| UnifrakturCook | Copyright (c) 2010, j. 'mach' wust, with Reserved Font Name UnifrakturCook |
| VT323 | Copyright 2011, The VT323 Project Authors (peter.hull@oikoi.com) |
| NotoSerif | Copyright 2022 The Noto Project Authors (https://github.com/notofonts/latin-greek-cyrillic) |
| SpaceGrotesk | Copyright 2020 The Space Grotesk Project Authors (https://github.com/floriankarsten/space-grotesk) |
| SpaceMono | Copyright 2016 The Space Mono Project Authors (https://github.com/googlefonts/spacemono) |

## pdfium

PDF rendering, text and export on every platform: [PDFium](https://pdfium.googlesource.com/pdfium/)
(chromium/8165), prebuilt by [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries)
(`scripts/fetch-pdfium.sh`, SHA-256 pinned). PDFium is under the BSD 3-Clause License
(Copyright 2014 The PDFium Authors) with parts under Apache License 2.0; it includes code from
abseil (Apache-2.0), AGG 2.3, dragonbox (Apache-2.0 with LLVM exception / Boost), fast_float,
FreeType (FreeType License), HarfBuzz (MIT), Highway (Apache-2.0), ICU (Unicode License),
Little CMS (MIT), libjpeg-turbo (IJG / BSD), OpenJPEG (BSD-2-Clause), libpng (libpng License),
LLVM libc (Apache-2.0 with LLVM exception), simdutf and zlib (zlib License). The complete texts
ship with every build: `licenses/pdfium` in the Windows packages, `LICENSE` and `licenses/` in
each pdfium-binaries archive.

## Formulas

n0te Laptop, n0te Tablet and the iPad app set LaTeX formulas with [Typst](https://typst.app)
(Apache-2.0, listed with the crates below). It carries the Typst definitions of [MiTeX](https://github.com/mitex-rs/mitex)
0.2.4 (`crates/desktop/typst/mitex`, Apache-2.0, Copyright the MiTeX authors; the license text
is next to them; changed to work with Typst 0.15 and without the xarrow package) and the fonts
of typst-assets: New Computer Modern and New Computer Modern Math (GUST Font License),
Libertinus Serif (SIL Open Font License 1.1) and DejaVu Sans Mono (Bitstream Vera / DejaVu
license); their license texts are in `crates/desktop/typst/typst-assets-NOTICE.txt` and in
`licenses/formulas` of the Windows packages.

The formula reader (handwriting → LaTeX) is not shipped: on request, the apps download the
model [Pix2Text-MFR 1.5](https://huggingface.co/breezedeus/pix2text-mfr-1.5) (MIT License,
Copyright breezedeus) from Hugging Face, pinned to one revision and checked by SHA-256. It runs
with [tract](https://github.com/sonos/tract) (Apache-2.0 OR MIT, listed with the crates below).

## Web pages

n0te's browser pane draws web pages with the engine the system has; none is shipped. On Windows
that is Microsoft Edge WebView2 (part of Windows 10 and 11): n0te.exe links Microsoft's
WebView2 loader (`WebView2LoaderStatic.lib` of the WebView2 SDK, BSD-style license, Copyright
Microsoft Corporation; the text is in `licenses/web` of the Windows packages and in
`packaging/windows/licenses/WebView2-LICENSE.txt`) through the crates webview2-com (MIT, listed
below). On Linux it loads the system's WebKitGTK (webkit2gtk-4.1, LGPL-2.1-or-later) at run time
if it is installed; on the iPad it uses Apple's WebKit framework.

## Video downloads

"Video herunterladen" uses programs that are not part of n0te Laptop / n0te Tablet: on request
they are downloaded straight from their makers' GitHub releases into n0te's tools folder and
checked before use (core `ytdlp`, `crates/desktop/src/ytdlp/tools.rs`); they run as programs of
their own and can be removed in Einstellungen › Browser.

| Program | License | Where from |
|---|---|---|
| [yt-dlp](https://github.com/yt-dlp/yt-dlp) | The Unlicense (public domain) | its releases, checked against their `SHA2-256SUMS` (Android: the zipapp `yt-dlp`) |
| [QuickJS-ng](https://github.com/quickjs-ng/quickjs) `qjs` 0.18.0 (desktop) | MIT | its releases, version and SHA-256 pinned |
| [FFmpeg](https://ffmpeg.org) builds of [yt-dlp/FFmpeg-Builds](https://github.com/yt-dlp/FFmpeg-Builds) (only when the system has no FFmpeg) | GPL-3.0-or-later (a separate program, never linked) | their `latest` release, checked against its `checksums.sha256` |

The Android app ships two things for it (`scripts/build-qjs-android.sh`, `android/build.gradle.kts`):

- QuickJS-ng 0.18.0's `qjs` as `libqjs.so`, built from the pinned source tarball (MIT License,
  Copyright (c) 2017-2026 Fabrice Bellard, (c) 2017-2024 Charlie Gordon, (c) 2023-2026 Ben
  Noordhuis and the QuickJS-ng contributors).
- Python 3.13 through [Chaquopy](https://chaquo.com/chaquopy/) 17.2 (its runtime: MIT License,
  Copyright (c) Chaquo Ltd): CPython (Python Software Foundation License 2.0) with OpenSSL
  (Apache-2.0), SQLite (public domain), libffi (MIT), bzip2 (bzip2 license, BSD-style), xz /
  liblzma (0BSD / public domain) and zlib (zlib License). No Python packages are bundled.

## Blocker

The browser's blocker (Einstellungen › Browser: ads, trackers, cookie banners) matches with
[adblock-rust](https://github.com/brave/adblock-rust) (crate `adblock`, MPL-2.0, Copyright Brave
Software; used unmodified, its source is on crates.io, listed below; it carries the Public
Suffix List (MPL-2.0 data, unmodified) through the crate `psl`, MIT OR Apache-2.0). The filter
lists are not shipped: each device downloads them from their authors (EasyList, EasyList Germany
and EasyPrivacy from easylist.to, EasyList Cookie from secure.fanboy.co.nz; GPL-3.0 / CC BY-SA
3.0) while the blocker is on. n0te's own small built-in list of hosts and consent boxes is
n0te's.

## Reader view

The browser's reader view ("Leseansicht", on every device) runs Mozilla's
[Readability](https://github.com/mozilla/readability) 0.6.0 inside the web page: `Readability.js`
and `Readability-readerable.js` from the npm package `@mozilla/readability` 0.6.0 (its
integrity hash checked), unmodified, in `crates/core/assets/readability` and compiled into
n0te. Apache License 2.0, Copyright (c) 2010 Arc90 Inc; the license note is next to the files
(`LICENSE.md`, in `licenses/web` of the Windows packages), the full text at
https://www.apache.org/licenses/LICENSE-2.0.

"Nachschlagen" ships no dictionary: when tapped, the device asks Wikipedia and Wiktionary
directly; what they answer (CC BY-SA) is shown and put into notes with its source.

## Design sounds

The little tap, switch and "saved" sounds of the designs (off until "Töne" is switched on) are
n0te's own: computed from a few sine waves and noise in `crates/core/src/sounds.rs`. No recorded
or third-party sound is shipped.

## Android app libraries

| Library | License |
|---|---|
| AndroidX (core-ktx, activity-compose, graphics-core, input-motionprediction, webkit) and Jetpack Compose (ui, material3) | Apache License 2.0 |
| Kotlin standard library, kotlinx.coroutines | Apache License 2.0 |
| JNA 5.19.1 (`net.java.dev.jna:jna`) | Apache License 2.0 (dual-licensed with LGPL-2.1-or-later; used under Apache-2.0) |
| Google code scanner (`com.google.android.gms:play-services-code-scanner`), ML Kit digital ink recognition (`com.google.mlkit:digital-ink-recognition`), ML Kit text recognition (`com.google.android.gms:play-services-mlkit-text-recognition`) and ML Kit translation (`com.google.mlkit:translate`; its language packs are downloaded from Google when asked) | [ML Kit Terms of Service](https://developers.google.com/ml-kit/terms), [Android SDK License](https://developer.android.com/studio/terms) (Google Play services) |
| Chaquopy 17.2 runtime (`com.chaquo.python`, video downloads) | MIT License (Python and its libraries: see Video downloads) |
| JLaTeXMath for Android (`ru.noties:jlatexmath-android` 0.2.0) | GNU General Public License v2 (as its Maven POM states; upstream [JLaTeXMath](https://github.com/opencollab/jlatexmath) is GPL-2.0-or-later with a linking exception) |

## Rust crates

975 crates from [crates.io](https://crates.io) are compiled into n0te Laptop,
n0te Tablet, n0te-sync and the Android app's native library. Each crate's license file and
copyright notice are in its source package on crates.io (and in `~/.cargo/registry` after a
build). Licenses, by how many crates use them:

| License (SPDX) | Crates |
|---|---|
| Apache-2.0 OR MIT | 550 |
| MIT | 231 |
| Apache-2.0 OR MIT OR Zlib | 46 |
| Apache-2.0 | 39 |
| Unicode-3.0 | 27 |
| BSD-3-Clause | 11 |
| MIT OR Unlicense | 10 |
| MPL-2.0 | 9 |
| BSD-2-Clause | 7 |
| Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | 5 |
| Zlib | 4 |
| BSL-1.0 | 3 |
| Apache-2.0 OR ISC OR MIT | 3 |
| ISC | 3 |
| Apache-2.0 OR BSD-3-Clause | 3 |
| (MIT OR Apache-2.0) AND Unicode-3.0 | 3 |
| MPL-2.0+ | 2 |
| 0BSD | 2 |
| Apache-2.0 OR BSD-3-Clause OR MIT | 2 |
| Apache-2.0 OR BSD-2-Clause OR MIT | 2 |
| 0BSD OR Apache-2.0 OR MIT | 1 |
| Apache-2.0 OR BlueOak-1.0.0 OR MIT | 1 |
| CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception | 1 |
| Apache-2.0 OR CC0-1.0 OR MIT-0 | 1 |
| Apache-2.0 AND MIT | 1 |
| CC0-1.0 | 1 |
| Apache-2.0 OR CC0-1.0 | 1 |
| Apache-2.0 AND ISC | 1 |
| 0BSD OR CC0-1.0 | 1 |
| (MIT OR Apache-2.0) AND ISC | 1 |
| Apache-2.0 OR BSL-1.0 | 1 |
| Apache-2.0 OR GPL-2.0-only | 1 |
| CDLA-Permissive-2.0 | 1 |

<details>
<summary>All crates with version and license</summary>

| Crate | Version | License | Authors |
|---|---|---|---|
| ab_glyph | 0.2.32 | Apache-2.0 | Alex Butler |
| ab_glyph_rasterizer | 0.1.10 | Apache-2.0 | Alex Butler |
| adblock | 0.13.7 | MPL-2.0 | Anton Lazarev, Andrius Aucinas |
| addr | 0.15.6 | Apache-2.0 OR MIT | rushmorem |
| adler2 | 2.0.1 | 0BSD OR Apache-2.0 OR MIT | Jonas Schievink, oyvindln |
| aead | 0.5.2 | Apache-2.0 OR MIT | RustCrypto Developers |
| aes | 0.8.4 | Apache-2.0 OR MIT | RustCrypto Developers |
| aes-gcm | 0.10.3 | Apache-2.0 OR MIT | RustCrypto Developers |
| ahash | 0.7.9 | Apache-2.0 OR MIT | Tom Kaitchuck |
| ahash | 0.8.12 | Apache-2.0 OR MIT | Tom Kaitchuck |
| aho-corasick | 1.1.5 | MIT OR Unlicense | Andrew Gallant |
| aligned | 0.4.3 | Apache-2.0 OR MIT | – |
| aligned-vec | 0.6.4 | MIT | sarah |
| android-activity | 0.6.1 | Apache-2.0 OR MIT | – |
| android-properties | 0.2.2 | MIT | Mikhail Lappo |
| android_system_properties | 0.1.6 | Apache-2.0 OR MIT | Nicolas Silva |
| anstyle | 1.0.14 | Apache-2.0 OR MIT | – |
| anyhow | 1.0.104 | Apache-2.0 OR MIT | David Tolnay |
| anymap3 | 1.1.0 | Apache-2.0 OR BlueOak-1.0.0 OR MIT | Olivier 'reivilibre' (fork maintainer), Chris Morgan (original author) |
| append-only-bytes | 0.1.12 | MIT | zxch3n |
| approx | 0.5.1 | Apache-2.0 | Brendan Zabarauskas |
| arbitrary | 1.5.0 | Apache-2.0 OR MIT | The Rust-Fuzz Project Developers, Nick Fitzgerald, Manish Goregaokar, Simonas Kazlauskas, Brian L. Troutwine, Corey Farwell |
| arc-swap | 1.9.5 | Apache-2.0 OR MIT | Michal 'vorner' Vaner |
| archery | 1.2.3 | MIT | Diogo Sousa |
| arg_enum_proc_macro | 0.3.4 | MIT | Luca Barbato |
| arrayref | 0.3.9 | BSD-2-Clause | David Roundy |
| arrayvec | 0.7.8 | Apache-2.0 OR MIT | bluss |
| arref | 0.1.0 | MIT | zxch3n |
| as-raw-xcb-connection | 1.0.1 | Apache-2.0 OR MIT | – |
| as-slice | 0.2.1 | Apache-2.0 OR MIT | Jorge Aparicio, Emil Fresk |
| ash | 0.38.0+1.3.281 | Apache-2.0 OR MIT | Maik Klein, Benjamin Saunders, Marijn Suijten |
| ashpd | 0.13.13 | MIT | Bilal Elmoussaoui |
| askama | 0.16.1 | Apache-2.0 OR MIT | – |
| askama_derive | 0.16.1 | Apache-2.0 OR MIT | – |
| askama_macros | 0.16.1 | Apache-2.0 OR MIT | – |
| askama_parser | 0.16.1 | Apache-2.0 OR MIT | – |
| async-broadcast | 0.7.2 | Apache-2.0 OR MIT | Stjepan Glavina, Yoshua Wuyts, Zeeshan Ali Khan |
| async-recursion | 1.2.0 | Apache-2.0 OR MIT | Robert Usher |
| async-trait | 0.1.92 | Apache-2.0 OR MIT | David Tolnay |
| atomic-waker | 1.1.2 | Apache-2.0 OR MIT | Stjepan Glavina, Contributors to futures-rs |
| av-scenechange | 0.14.1 | MIT | Josh Holmer |
| av1-grain | 0.2.5 | BSD-2-Clause | – |
| avif-serialize | 0.8.9 | BSD-3-Clause | Kornel Lesiński |
| az | 1.3.0 | Apache-2.0 OR MIT | – |
| backon | 1.6.0 | Apache-2.0 | – |
| base16ct | 1.0.0 | Apache-2.0 OR MIT | RustCrypto Developers |
| base64 | 0.22.1 | Apache-2.0 OR MIT | Marshall Pierce |
| base64 | 0.23.1 | Apache-2.0 OR MIT | Marshall Pierce |
| base64ct | 1.8.3 | Apache-2.0 OR MIT | RustCrypto Developers |
| basic-toml | 0.1.10 | Apache-2.0 OR MIT | Alex Crichton, David Tolnay |
| beef | 0.5.2 | Apache-2.0 OR MIT | Maciej Hirsz |
| biblatex | 0.12.0 | Apache-2.0 OR MIT | Martin Haug |
| bincode | 1.3.3 | MIT | Ty Overby, Francesco Mazzoli, David Tolnay, Zoey Riordan |
| bit-set | 0.11.1 | Apache-2.0 OR MIT | Alexis Beingessner |
| bit-set | 0.8.0 | Apache-2.0 OR MIT | Alexis Beingessner |
| bit-vec | 0.10.2 | Apache-2.0 OR MIT | Alexis Beingessner |
| bit-vec | 0.8.0 | Apache-2.0 OR MIT | Alexis Beingessner |
| bit_field | 0.10.4 | Apache-2.0 OR MIT | Philipp Oppermann |
| bitflags | 1.3.2 | Apache-2.0 OR MIT | The Rust Project Developers |
| bitflags | 2.13.2 | Apache-2.0 OR MIT | The Rust Project Developers |
| bitstream-io | 4.10.0 | Apache-2.0 OR MIT | Brian Langenberger |
| bitvec | 1.1.1 | MIT | – |
| blake3 | 1.8.7 | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception | Jack O'Connor, Samuel Neves |
| block | 0.1.6 | MIT | Steven Sheldon |
| block-buffer | 0.10.4 | Apache-2.0 OR MIT | RustCrypto Developers |
| block-buffer | 0.12.1 | Apache-2.0 OR MIT | RustCrypto Developers |
| block2 | 0.5.1 | MIT | Steven Sheldon, Mads Marquart |
| block2 | 0.6.2 | MIT | Mads Marquart |
| borsh | 1.9.0 | Apache-2.0 OR MIT | Near Inc |
| borsh-derive | 1.9.0 | Apache-2.0 | Near Inc |
| bumpalo | 3.20.4 | Apache-2.0 OR MIT | Nick Fitzgerald |
| by_address | 1.2.1 | Apache-2.0 OR MIT | Matt Brubeck |
| bytecheck | 0.6.12 | MIT | David Koloski |
| bytecheck_derive | 0.6.12 | MIT | David Koloski |
| bytemuck | 1.25.2 | Apache-2.0 OR MIT OR Zlib | Lokathor |
| bytemuck_derive | 1.12.1 | Apache-2.0 OR MIT OR Zlib | Lokathor |
| byteorder | 1.5.0 | MIT OR Unlicense | Andrew Gallant |
| byteorder-lite | 0.1.0 | MIT OR Unlicense | – |
| bytes | 1.12.2 | MIT | Carl Lerche, Sean McArthur |
| calloop | 0.13.0 | MIT | Elinor Berger |
| calloop | 0.14.5 | MIT | Elinor Berger |
| calloop-wayland-source | 0.3.0 | MIT | Kirill Chibisov |
| calloop-wayland-source | 0.4.1 | MIT | Kirill Chibisov |
| camino | 1.2.6 | Apache-2.0 OR MIT | Without Boats, Ashley Williams, Steve Klabnik, Rain |
| cargo-platform | 0.3.3 | Apache-2.0 OR MIT | – |
| cargo_metadata | 0.23.1 | MIT | Oliver Schneider |
| cesu8 | 1.1.0 | Apache-2.0 OR MIT | Eric Kidd |
| cfg-if | 1.0.5 | Apache-2.0 OR MIT | Alex Crichton |
| chacha20 | 0.10.2 | Apache-2.0 OR MIT | RustCrypto Developers |
| chacha20 | 0.9.1 | Apache-2.0 OR MIT | RustCrypto Developers |
| chacha20poly1305 | 0.10.1 | Apache-2.0 OR MIT | RustCrypto Developers |
| chinese-number | 0.7.8 | MIT | Magic Len |
| chinese-variant | 1.1.6 | MIT | Magic Len |
| chrono | 0.4.45 | Apache-2.0 OR MIT | – |
| ciborium | 0.2.2 | Apache-2.0 | Nathaniel McCallum |
| ciborium-io | 0.2.2 | Apache-2.0 | Nathaniel McCallum |
| ciborium-ll | 0.2.2 | Apache-2.0 | Nathaniel McCallum |
| cipher | 0.4.4 | Apache-2.0 OR MIT | RustCrypto Developers |
| citationberg | 0.7.0 | Apache-2.0 OR MIT | Martin Haug |
| clap | 4.6.8 | Apache-2.0 OR MIT | – |
| clap_builder | 4.6.7 | Apache-2.0 OR MIT | – |
| clap_derive | 4.6.8 | Apache-2.0 OR MIT | – |
| clap_lex | 1.1.2 | Apache-2.0 OR MIT | – |
| clipboard-win | 5.4.3 | BSL-1.0 | Douman |
| clipboard_wayland | 0.2.2 | Apache-2.0 | Héctor Ramón Jiménez |
| clipboard_x11 | 0.4.3 | MIT | Héctor Ramón Jiménez |
| cmov | 0.5.4 | Apache-2.0 OR MIT | RustCrypto Developers |
| cobs | 0.3.0 | Apache-2.0 OR MIT | Allen Welkie, James Munns |
| codespan-reporting | 0.12.0 | Apache-2.0 | Brendan Zabarauskas |
| codex | 0.3.0 | Apache-2.0 | The Typst Project Developers |
| color | 0.3.3 | Apache-2.0 OR MIT | – |
| color_quant | 1.1.0 | MIT | nwin |
| combine | 4.6.9 | MIT | Markus Westerlind |
| comemo | 0.5.1 | Apache-2.0 OR MIT | Laurenz |
| comemo-macros | 0.5.1 | Apache-2.0 OR MIT | Laurenz |
| concurrent-queue | 2.5.0 | Apache-2.0 OR MIT | Stjepan Glavina, Taiki Endo, John Nunley |
| const-oid | 0.10.3 | Apache-2.0 OR MIT | RustCrypto Developers |
| constant_time_eq | 0.4.2 | Apache-2.0 OR CC0-1.0 OR MIT-0 | Cesar Eduardo Barros |
| convert_case | 0.10.0 | MIT | rutrum |
| cordyceps | 0.3.5 | MIT | Eliza Weisman |
| core-foundation | 0.10.1 | Apache-2.0 OR MIT | The Servo Project Developers |
| core-foundation | 0.9.4 | Apache-2.0 OR MIT | The Servo Project Developers |
| core-foundation-sys | 0.8.7 | Apache-2.0 OR MIT | The Servo Project Developers |
| core-graphics-types | 0.2.0 | Apache-2.0 OR MIT | The Servo Project Developers |
| core_maths | 0.1.1 | MIT | Robert Bastian |
| cosmic-text | 0.15.0 | Apache-2.0 OR MIT | Jeremy Soller |
| countme | 3.0.1 | Apache-2.0 OR MIT | Aleksey Kladov |
| cpubits | 0.1.1 | Apache-2.0 OR MIT | RustCrypto Developers |
| cpufeatures | 0.2.17 | Apache-2.0 OR MIT | RustCrypto Developers |
| cpufeatures | 0.3.1 | Apache-2.0 OR MIT | RustCrypto Developers |
| crc32fast | 1.5.5 | Apache-2.0 OR MIT | Sam Rijs, Alex Crichton |
| crossbeam-deque | 0.8.8 | Apache-2.0 OR MIT | – |
| crossbeam-epoch | 0.9.21 | Apache-2.0 OR MIT | – |
| crossbeam-utils | 0.8.23 | Apache-2.0 OR MIT | – |
| cryoglyph | 0.1.0 | Apache-2.0 OR MIT OR Zlib | Héctor Ramón Jiménez |
| crypto-bigint | 0.7.12 | Apache-2.0 OR MIT | RustCrypto Developers |
| crypto-common | 0.1.7 | Apache-2.0 OR MIT | RustCrypto Developers |
| crypto-common | 0.2.2 | Apache-2.0 OR MIT | RustCrypto Developers |
| csv | 1.4.0 | MIT OR Unlicense | Andrew Gallant |
| csv-core | 0.1.13 | MIT OR Unlicense | Andrew Gallant |
| ctor | 0.10.1 | Apache-2.0 OR MIT | Matt Mastracci |
| ctr | 0.9.2 | Apache-2.0 OR MIT | RustCrypto Developers |
| ctutils | 0.4.8 | Apache-2.0 OR MIT | RustCrypto Developers |
| cursor-icon | 1.2.0 | Apache-2.0 OR MIT OR Zlib | Kirill Chibisov |
| curve25519-dalek | 5.0.0 | BSD-3-Clause | Isis Lovecruft, Henry de Valence |
| curve25519-dalek-derive | 0.1.1 | Apache-2.0 OR MIT | – |
| darling | 0.20.11 | MIT | Ted Driggs |
| darling_core | 0.20.11 | MIT | Ted Driggs |
| darling_macro | 0.20.11 | MIT | Ted Driggs |
| data-encoding | 2.11.1 | MIT | – |
| data-encoding-macro | 0.1.21 | MIT | – |
| data-encoding-macro-internal | 0.1.19 | MIT | – |
| data-url | 0.3.2 | Apache-2.0 OR MIT | Simon Sapin |
| der | 0.8.3 | Apache-2.0 OR MIT | RustCrypto Developers |
| deranged | 0.5.9 | Apache-2.0 OR MIT | Jacob Pratt |
| derive-new | 0.7.0 | MIT | Nick Cameron |
| derive_arbitrary | 1.5.0 | Apache-2.0 OR MIT | The Rust-Fuzz Project Developers, Nick Fitzgerald, Manish Goregaokar, Andre Bogus, Corey Farwell |
| derive_more | 2.1.1 | MIT | Jelte Fennema |
| derive_more-impl | 2.1.1 | MIT | Jelte Fennema |
| diatomic-waker | 0.2.3 | Apache-2.0 OR MIT | Asynchronics and contributors |
| diff | 0.1.13 | Apache-2.0 OR MIT | Utkarsh Kukreti |
| digest | 0.10.7 | Apache-2.0 OR MIT | RustCrypto Developers |
| digest | 0.11.3 | Apache-2.0 OR MIT | RustCrypto Developers |
| dispatch | 0.2.0 | MIT | Steven Sheldon |
| dispatch2 | 0.3.1 | Apache-2.0 OR MIT OR Zlib | Mads Marquart, Mary |
| displaydoc | 0.2.7 | Apache-2.0 OR MIT | Jane Lusby |
| dlib | 0.5.3 | MIT | Elinor Berger |
| dlopen2 | 0.8.2 | MIT | Szymon Wieloch, Ahmed Masud, OpenByte |
| document-features | 0.2.12 | Apache-2.0 OR MIT | Slint Developers |
| downcast-rs | 1.2.1 | Apache-2.0 OR MIT | Ashish Myles, Runji Wang |
| downcast-rs | 2.0.2 | Apache-2.0 OR MIT | – |
| dpi | 0.1.2 | Apache-2.0 AND MIT | – |
| dtor | 0.8.1 | Apache-2.0 OR MIT | Matt Mastracci |
| dyn-clone | 1.0.20 | Apache-2.0 OR MIT | David Tolnay |
| dyn-hash | 1.0.0 | Apache-2.0 OR MIT | David Tolnay |
| ecdsa | 0.17.1 | Apache-2.0 OR MIT | RustCrypto Developers |
| ecow | 0.2.6 | Apache-2.0 OR MIT | Laurenz |
| ed25519 | 3.0.0 | Apache-2.0 OR MIT | RustCrypto Developers |
| ed25519-dalek | 3.0.0 | BSD-3-Clause | isis lovecruft, Tony Arcieri, Michael Rosenberg |
| either | 1.19.0 | Apache-2.0 OR MIT | – |
| elliptic-curve | 0.14.3 | Apache-2.0 OR MIT | RustCrypto Developers |
| embedded-io | 0.4.0 | Apache-2.0 OR MIT | – |
| embedded-io | 0.6.1 | Apache-2.0 OR MIT | – |
| ena | 0.14.4 | Apache-2.0 OR MIT | Niko Matsakis |
| endi | 1.1.1 | MIT | Zeeshan Ali Khan |
| ensure-cov | 0.1.0 | Apache-2.0 OR MIT | Zixuan Chen |
| enum-as-inner | 0.5.1 | Apache-2.0 OR MIT | Benjamin Fry |
| enum-as-inner | 0.6.1 | Apache-2.0 OR MIT | Benjamin Fry |
| enum-assoc | 1.4.2 | Apache-2.0 OR MIT | Griffin O'Neill |
| enum-ordinalize | 4.4.2 | MIT | – |
| enum-ordinalize-derive | 4.4.2 | MIT | – |
| enum_dispatch | 0.3.13 | Apache-2.0 OR MIT | Anton Lazarev |
| enumflags2 | 0.7.12 | Apache-2.0 OR MIT | maik klein, Maja Kądziołka |
| enumflags2_derive | 0.7.12 | Apache-2.0 OR MIT | maik klein, Maja Kądziołka |
| equator | 0.4.2 | MIT | sarah |
| equator-macro | 0.4.2 | MIT | sarah |
| equivalent | 1.0.3 | Apache-2.0 OR MIT | – |
| erased-serde | 0.4.11 | Apache-2.0 OR MIT | David Tolnay |
| errno | 0.3.15 | Apache-2.0 OR MIT | Chris Wong, Dan Gohman |
| error-code | 3.4.0 | BSL-1.0 | Douman |
| etagere | 0.2.15 | Apache-2.0 OR MIT | Nicolas Silva |
| euclid | 0.22.14 | Apache-2.0 OR MIT | The Servo Project Developers |
| event-listener | 5.4.2 | Apache-2.0 OR MIT | Stjepan Glavina, John Nunley |
| event-listener-strategy | 0.5.4 | Apache-2.0 OR MIT | John Nunley |
| exr | 1.74.3 | BSD-3-Clause | johannesvollmer |
| fancy-regex | 0.16.2 | MIT | Raph Levien, Robin Stocker, Keith Hall |
| fastrand | 2.5.0 | Apache-2.0 OR MIT | Stjepan Glavina |
| fax | 0.2.7 | MIT | Sebastian K |
| fdeflate | 0.3.7 | Apache-2.0 OR MIT | The image-rs Developers |
| fearless_simd | 0.4.1 | Apache-2.0 OR MIT | Raph Levien |
| fearless_simd | 1.3.0 | Apache-2.0 OR MIT | Raph Levien |
| ff | 0.14.0 | Apache-2.0 OR MIT | Sean Bowe, Jack Grigg |
| filetime | 0.2.30 | Apache-2.0 OR MIT | Alex Crichton |
| fixedbitset | 0.5.9 | Apache-2.0 OR MIT | bluss |
| flatbuffers | 25.12.19 | Apache-2.0 | Robert Winslow, FlatBuffers Maintainers |
| flate2 | 1.1.11 | Apache-2.0 OR MIT | Alex Crichton, Josh Triplett |
| float-cmp | 0.9.0 | MIT | Mike Dilger |
| float-ord | 0.3.2 | Apache-2.0 OR MIT | Michael Howell |
| float_next_after | 1.0.0 | MIT | Bronson Brown-deVost |
| fnv | 1.0.7 | Apache-2.0 OR MIT | Alex Crichton |
| foldhash | 0.1.5 | Zlib | Orson Peters |
| foldhash | 0.2.0 | Zlib | Orson Peters |
| font-types | 0.10.1 | Apache-2.0 OR MIT | – |
| font-types | 0.11.3 | Apache-2.0 OR MIT | – |
| font-types | 0.12.7 | Apache-2.0 OR MIT | – |
| fontconfig-parser | 0.5.8 | MIT | – |
| fontdb | 0.23.0 | MIT | Yevhenii Reizner |
| foreign-types | 0.5.0 | Apache-2.0 OR MIT | Steven Fackler |
| foreign-types-macros | 0.2.4 | Apache-2.0 OR MIT | Steven Fackler |
| foreign-types-shared | 0.3.1 | Apache-2.0 OR MIT | Steven Fackler |
| form_urlencoded | 1.2.2 | Apache-2.0 OR MIT | The rust-url developers |
| fs-err | 3.3.2 | Apache-2.0 OR MIT | Andrew Hickman |
| funty | 2.0.0 | MIT | myrrlyn |
| futures | 0.3.34 | Apache-2.0 OR MIT | – |
| futures-buffered | 0.2.14 | MIT | Conrad Ludgate |
| futures-channel | 0.3.34 | Apache-2.0 OR MIT | – |
| futures-core | 0.3.34 | Apache-2.0 OR MIT | – |
| futures-executor | 0.3.34 | Apache-2.0 OR MIT | – |
| futures-io | 0.3.34 | Apache-2.0 OR MIT | – |
| futures-lite | 2.6.1 | Apache-2.0 OR MIT | Stjepan Glavina, Contributors to futures-rs |
| futures-macro | 0.3.34 | Apache-2.0 OR MIT | – |
| futures-sink | 0.3.34 | Apache-2.0 OR MIT | – |
| futures-task | 0.3.34 | Apache-2.0 OR MIT | – |
| futures-util | 0.3.34 | Apache-2.0 OR MIT | – |
| fxhash | 0.2.1 | Apache-2.0 OR MIT | cbreeden |
| g2gen | 1.2.2 | Apache-2.0 OR MIT | WanzenBug |
| g2p | 1.2.2 | Apache-2.0 OR MIT | WanzenBug |
| g2poly | 1.2.2 | Apache-2.0 OR MIT | WanzenBug |
| generic-array | 0.14.7 | MIT | Bartłomiej Kamiński, Aaron Trent |
| generic-btree | 0.10.8 | MIT | zxch3n |
| gethostname | 1.1.0 | Apache-2.0 | Sebastian Wiesner |
| getrandom | 0.2.17 | Apache-2.0 OR MIT | The Rand Project Developers |
| getrandom | 0.3.4 | Apache-2.0 OR MIT | The Rand Project Developers |
| getrandom | 0.4.3 | Apache-2.0 OR MIT | The Rand Project Developers |
| ghash | 0.5.1 | Apache-2.0 OR MIT | RustCrypto Developers |
| gif | 0.13.3 | Apache-2.0 OR MIT | The image-rs Developers |
| gif | 0.14.2 | Apache-2.0 OR MIT | The image-rs Developers |
| glam | 0.25.0 | Apache-2.0 OR MIT | Cameron Hart |
| glidesort | 0.1.2 | Apache-2.0 OR MIT | Orson Peters |
| glifo | 0.1.1 | Apache-2.0 OR MIT | – |
| glob | 0.3.4 | Apache-2.0 OR MIT | The Rust Project Developers |
| glow | 0.16.0 | Apache-2.0 OR MIT OR Zlib | Joshua Groves, Dzmitry Malyshau |
| glutin_wgl_sys | 0.6.1 | Apache-2.0 | Kirill Chibisov |
| goblin | 0.8.2 | MIT | m4b, seu, Will Glynn, Philip Craig, Lzu Tao |
| gpu-alloc | 0.6.2 | Apache-2.0 OR MIT | Zakarum |
| gpu-alloc-types | 0.3.1 | Apache-2.0 OR MIT | Zakarum |
| gpu-allocator | 0.27.0 | Apache-2.0 OR MIT | Traverse Research |
| gpu-descriptor | 0.3.2 | Apache-2.0 OR MIT | Zakarum |
| gpu-descriptor-types | 0.2.0 | Apache-2.0 OR MIT | Zakarum |
| group | 0.14.0 | Apache-2.0 OR MIT | Sean Bowe, Jack Grigg |
| guillotiere | 0.6.2 | Apache-2.0 OR MIT | Nicolas Silva |
| guillotiere | 0.7.0 | Apache-2.0 OR MIT | Nicolas Silva |
| h2 | 0.4.20 | MIT | Carl Lerche, Sean McArthur |
| half | 2.7.1 | Apache-2.0 OR MIT | Kathryn Long |
| harfrust | 0.3.2 | MIT | – |
| hash32 | 0.2.1 | Apache-2.0 OR MIT | Jorge Aparicio |
| hash32 | 0.3.1 | Apache-2.0 OR MIT | Jorge Aparicio |
| hashbrown | 0.12.3 | Apache-2.0 OR MIT | Amanieu d'Antras |
| hashbrown | 0.14.5 | Apache-2.0 OR MIT | Amanieu d'Antras |
| hashbrown | 0.15.5 | Apache-2.0 OR MIT | Amanieu d'Antras |
| hashbrown | 0.16.1 | Apache-2.0 OR MIT | Amanieu d'Antras |
| hashbrown | 0.17.1 | Apache-2.0 OR MIT | – |
| hayagriva | 0.10.1 | Apache-2.0 OR MIT | Martin Haug |
| hayro | 0.7.1 | Apache-2.0 OR MIT | Laurenz Stampfl |
| hayro-ccitt | 0.3.0 | Apache-2.0 OR MIT | Laurenz Stampfl |
| hayro-ccitt | 0.4.0 | Apache-2.0 OR MIT | Laurenz Stampfl |
| hayro-cmap | 0.1.1 | Apache-2.0 OR MIT | Laurenz Stampfl |
| hayro-interpret | 0.7.0 | Apache-2.0 OR MIT | Laurenz Stampfl |
| hayro-jbig2 | 0.3.1 | Apache-2.0 OR MIT | Laurenz Stampfl |
| hayro-jpeg2000 | 0.3.5 | Apache-2.0 OR MIT | Laurenz Stampfl |
| hayro-postscript | 0.2.0 | Apache-2.0 OR MIT | Laurenz Stampfl |
| hayro-svg | 0.7.0 | Apache-2.0 OR MIT | Laurenz Stampfl |
| hayro-syntax | 0.7.2 | Apache-2.0 OR MIT | Laurenz Stampfl |
| heapless | 0.7.17 | Apache-2.0 OR MIT | Jorge Aparicio, Per Lindgren, Emil Fresk |
| heapless | 0.8.0 | Apache-2.0 OR MIT | Jorge Aparicio, Per Lindgren, Emil Fresk |
| heapless | 0.9.4 | Apache-2.0 OR MIT | Jorge Aparicio, Per Lindgren, Emil Fresk |
| heck | 0.4.1 | Apache-2.0 OR MIT | Without Boats |
| heck | 0.5.0 | Apache-2.0 OR MIT | – |
| hex | 0.4.3 | Apache-2.0 OR MIT | KokaKiwi |
| hexf-parse | 0.2.1 | CC0-1.0 | Kang Seonghoon |
| http | 1.5.0 | Apache-2.0 OR MIT | Alex Crichton, Carl Lerche, Sean McArthur |
| http-body | 1.1.0 | MIT | Carl Lerche, Lucio Franco, Sean McArthur |
| http-body-util | 0.1.5 | MIT | Carl Lerche, Lucio Franco, Sean McArthur |
| httparse | 1.10.1 | Apache-2.0 OR MIT | Sean McArthur |
| httpdate | 1.0.3 | Apache-2.0 OR MIT | Pyfisch |
| hybrid-array | 0.4.15 | Apache-2.0 OR MIT | RustCrypto Developers |
| hyper | 1.12.0 | MIT | Sean McArthur |
| hyper-rustls | 0.27.10 | Apache-2.0 OR ISC OR MIT | – |
| hyper-util | 0.1.21 | MIT | Sean McArthur |
| hypher | 0.1.8 | Apache-2.0 OR MIT | Laurenz |
| iana-time-zone | 0.1.65 | Apache-2.0 OR MIT | Andrew Straw, René Kijewski, Ryan Lopopolo |
| iced | 0.14.0 | MIT | Héctor Ramón Jiménez |
| iced_core | 0.14.0 | MIT | Héctor Ramón Jiménez |
| iced_debug | 0.14.0 | MIT | Héctor Ramón Jiménez |
| iced_futures | 0.14.0 | MIT | Héctor Ramón Jiménez |
| iced_graphics | 0.14.0 | MIT | Héctor Ramón Jiménez |
| iced_highlighter | 0.14.0 | MIT | Héctor Ramón Jiménez |
| iced_program | 0.14.0 | MIT | Héctor Ramón Jiménez |
| iced_renderer | 0.14.0 | MIT | Héctor Ramón Jiménez |
| iced_runtime | 0.14.0 | MIT | Héctor Ramón Jiménez |
| iced_tiny_skia | 0.14.1 | MIT | Héctor Ramón Jiménez |
| iced_wgpu | 0.14.0 | MIT | Héctor Ramón Jiménez |
| iced_widget | 0.14.2 | MIT | Héctor Ramón Jiménez |
| iced_winit | 0.14.1 | MIT | Héctor Ramón Jiménez |
| icu_collator | 2.4.0 | Unicode-3.0 | The ICU4X Project Developers |
| icu_collator_data | 2.4.0 | Unicode-3.0 | The ICU4X Project Developers |
| icu_collections | 2.4.0 | Unicode-3.0 | The ICU4X Project Developers |
| icu_locale | 2.4.0 | Unicode-3.0 | The ICU4X Project Developers |
| icu_locale_core | 2.4.0 | Unicode-3.0 | The ICU4X Project Developers |
| icu_locale_data | 2.4.0 | Unicode-3.0 | The ICU4X Project Developers |
| icu_locale_fallback | 2.4.0 | Unicode-3.0 | The ICU4X Project Developers |
| icu_locale_fallback_data | 2.4.0 | Unicode-3.0 | The ICU4X Project Developers |
| icu_normalizer | 2.4.0 | Unicode-3.0 | The ICU4X Project Developers |
| icu_normalizer_data | 2.4.0 | Unicode-3.0 | The ICU4X Project Developers |
| icu_properties | 2.4.0 | Unicode-3.0 | The ICU4X Project Developers |
| icu_properties_data | 2.4.0 | Unicode-3.0 | The ICU4X Project Developers |
| icu_provider | 2.4.0 | Unicode-3.0 | The ICU4X Project Developers |
| icu_provider_blob | 2.4.0 | Unicode-3.0 | The ICU4X Project Developers |
| icu_segmenter | 2.4.0 | Unicode-3.0 | The ICU4X Project Developers |
| icu_segmenter_data | 2.4.0 | Unicode-3.0 | The ICU4X Project Developers |
| ident_case | 1.0.1 | Apache-2.0 OR MIT | Ted Driggs |
| identity-hash | 0.1.0 | Apache-2.0 OR MIT | – |
| idna | 1.1.0 | Apache-2.0 OR MIT | The rust-url developers |
| idna_adapter | 1.2.2 | Apache-2.0 OR MIT | The rust-url developers |
| igd-next | 0.18.0 | MIT | Darius C, Simon Bernier St-Pierre |
| image | 0.25.10 | Apache-2.0 OR MIT | The image-rs Developers |
| image-webp | 0.2.4 | Apache-2.0 OR MIT | – |
| imagesize | 0.13.0 | MIT | Maid Dog |
| imagesize | 0.14.0 | MIT | Maid Dog |
| imbl | 7.0.2 | MPL-2.0+ | Bodil Stokke, Joe Neeman, Arthur Silva |
| imbl-sized-chunks | 0.2.0 | MPL-2.0+ | Bodil Stokke, Joe Neeman, Arthur Silva |
| imgref | 1.12.3 | Apache-2.0 OR CC0-1.0 | Kornel Lesiński |
| indexmap | 2.14.2 | Apache-2.0 OR MIT | – |
| inout | 0.1.4 | Apache-2.0 OR MIT | RustCrypto Developers |
| inventory | 0.3.25 | Apache-2.0 OR MIT | David Tolnay |
| ipconfig | 0.3.4 | Apache-2.0 OR MIT | Liran Ringel |
| ipnet | 2.12.2 | Apache-2.0 OR MIT | Kris Price |
| iroh | 1.4.2 | Apache-2.0 OR MIT | dignifiedquire, n0 team |
| iroh-base | 1.4.2 | Apache-2.0 OR MIT | n0 team |
| iroh-dns | 1.4.2 | Apache-2.0 OR MIT | n0 team |
| iroh-metrics | 1.0.3 | Apache-2.0 OR MIT | arqu, n0 team |
| iroh-metrics-derive | 1.0.1 | Apache-2.0 OR MIT | Frando, n0 team |
| iroh-relay | 1.4.2 | Apache-2.0 OR MIT | n0 team |
| itertools | 0.11.0 | Apache-2.0 OR MIT | bluss |
| itertools | 0.12.1 | Apache-2.0 OR MIT | bluss |
| itertools | 0.14.0 | Apache-2.0 OR MIT | bluss |
| itertools | 0.15.0 | Apache-2.0 OR MIT | bluss |
| itoa | 1.0.19 | Apache-2.0 OR MIT | David Tolnay |
| jni | 0.21.1 | Apache-2.0 OR MIT | Josh Chase |
| jni | 0.22.4 | Apache-2.0 OR MIT | jni team |
| jni-macros | 0.22.4 | Apache-2.0 OR MIT | – |
| jni-sys | 0.3.1 | Apache-2.0 OR MIT | Steven Fackler |
| jni-sys | 0.4.1 | Apache-2.0 OR MIT | Steven Fackler, Robert Bragg |
| jni-sys-macros | 0.4.1 | Apache-2.0 OR MIT | Robert Bragg |
| k256 | 0.14.0 | Apache-2.0 OR MIT | RustCrypto Developers |
| kamadak-exif | 0.6.2 | BSD-2-Clause | KAMADA Ken'ichi |
| khronos-egl | 6.0.0 | Apache-2.0 OR MIT | Timothée Haudebourg, Sean Kerr |
| kurbo | 0.10.4 | Apache-2.0 OR MIT | Raph Levien |
| kurbo | 0.11.3 | Apache-2.0 OR MIT | Raph Levien |
| kurbo | 0.13.1 | Apache-2.0 OR MIT | – |
| lazy_static | 1.5.1 | Apache-2.0 OR MIT | Marvin Löbel |
| leb128 | 0.2.7 | Apache-2.0 OR MIT | Nick Fitzgerald, Philip Craig |
| lebe | 0.5.3 | BSD-3-Clause | johannesvollmer |
| libc | 0.2.191 | Apache-2.0 OR MIT | – |
| libloading | 0.8.9 | ISC | Simonas Kazlauskas |
| libm | 0.2.16 | MIT | Alex Crichton, Amanieu d'Antras, Jorge Aparicio, Trevor Gross |
| lilt | 0.8.2 | MIT | cyypherus |
| linebender_resource_handle | 0.1.1 | Apache-2.0 OR MIT | – |
| linked-hash-map | 0.5.6 | Apache-2.0 OR MIT | Stepan Koltsov, Andrew Paseltiner |
| linux-raw-sys | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Dan Gohman |
| linux-raw-sys | 0.4.15 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Dan Gohman |
| linuxvideo | 0.3.5 | 0BSD | – |
| lipsum | 0.9.1 | MIT | Martin Geisler |
| litemap | 0.8.3 | Unicode-3.0 | The ICU4X Project Developers |
| litrs | 1.0.1 | Apache-2.0 OR MIT | Lukas Kalbertodt |
| lock_api | 0.4.14 | Apache-2.0 OR MIT | Amanieu d'Antras |
| log | 0.4.35 | Apache-2.0 OR MIT | The Rust Project Developers |
| logos | 0.13.0 | Apache-2.0 OR MIT | Maciej Hirsz |
| logos-codegen | 0.13.0 | Apache-2.0 OR MIT | Maciej Hirsz |
| logos-derive | 0.13.0 | Apache-2.0 OR MIT | Maciej Hirsz |
| loop9 | 0.1.5 | MIT | Kornel |
| loro | 1.18.0 | MIT | Zixuan Chen, Liang Zhao |
| loro-common | 1.18.0 | MIT | Zixuan Chen, Liang Zhao |
| loro-delta | 1.18.0 | MIT | Zixuan Chen, Liang Zhao |
| loro-internal | 1.18.0 | MIT | Zixuan Chen, Liang Zhao |
| loro-kv-store | 1.18.0 | MIT | Liang Zhao, Zixuan Chen |
| loro-rle | 1.6.0 | MIT | Zixuan Chen, Liang Zhao |
| loro-thunderdome | 0.6.2 | Apache-2.0 OR MIT | Lucien Greathouse |
| loro_fractional_index | 1.18.0 | MIT | Liang Zhao, Zixuan Chen |
| lru | 0.16.4 | MIT | Jerome Froelich |
| lru | 0.18.5 | MIT | Jerome Froelich |
| lru-slab | 0.1.3 | Apache-2.0 OR MIT OR Zlib | Benjamin Saunders |
| lyon | 1.0.19 | Apache-2.0 OR MIT | Nicolas Silva |
| lyon_algorithms | 1.0.22 | Apache-2.0 OR MIT | Nicolas Silva |
| lyon_geom | 1.0.20 | Apache-2.0 OR MIT | Nicolas Silva |
| lyon_path | 1.0.19 | Apache-2.0 OR MIT | Nicolas Silva |
| lyon_tessellation | 1.0.23 | Apache-2.0 OR MIT | Nicolas Silva |
| lz4_flex | 0.11.7 | MIT | Pascal Seitz, Arthur Silva, ticki |
| mac-addr | 0.3.0 | MIT | shellrow |
| malloc_buf | 0.0.6 | MIT | Steven Sheldon |
| maplit | 1.0.2 | Apache-2.0 OR MIT | bluss |
| matrixmultiply | 0.3.11 | Apache-2.0 OR MIT | bluss, R. Janis Goldschmidt |
| maybe-owned | 0.3.4 | Apache-2.0 OR MIT | Philipp korber, darkstalker, daboross, Zac Burns (That3Percent) |
| maybe-rayon | 0.1.1 | MIT | – |
| md5 | 0.7.0 | Apache-2.0 OR MIT | Ivan Ukhov, Kamal Ahmad, Konstantin Stepanov, Lukas Kalbertodt, Nathan Musoke, Scott Mabin, Tony Arcieri, Wim de With, Yosef Dinerstein |
| memchr | 2.8.3 | MIT OR Unlicense | Andrew Gallant, bluss |
| memmap2 | 0.9.12 | Apache-2.0 OR MIT | Dan Burkert, Yevhenii Reizner, The Contributors |
| memoffset | 0.9.1 | MIT | Gilad Naaman |
| metal | 0.32.0 | Apache-2.0 OR MIT | gfx-rs developers |
| metrics | 0.24.6 | MIT | Toby Lawrence |
| minimal-lexical | 0.2.1 | Apache-2.0 OR MIT | Alex Huszagh |
| miniz_oxide | 0.8.9 | Apache-2.0 OR MIT OR Zlib | Frommi, oyvindln, Rich Geldreich richgel99@gmail.com |
| miniz_oxide | 0.9.1 | Apache-2.0 OR MIT OR Zlib | Frommi, oyvindln, Rich Geldreich richgel99@gmail.com |
| mio | 1.2.5 | MIT | Carl Lerche, Thomas de Zeeuw, Tokio Contributors |
| mitex | 0.2.4 | Apache-2.0 | Myriad-Dreamin, OrangeX4, mgt |
| mitex-glob | 0.2.4 | Apache-2.0 | Myriad-Dreamin, OrangeX4, mgt |
| mitex-lexer | 0.2.4 | Apache-2.0 | Myriad-Dreamin, OrangeX4, mgt |
| mitex-parser | 0.2.4 | Apache-2.0 | Myriad-Dreamin, OrangeX4, mgt |
| mitex-spec | 0.2.4 | Apache-2.0 | Myriad-Dreamin, OrangeX4, mgt |
| mitex-spec-gen | 0.2.4 | Apache-2.0 | Myriad-Dreamin, OrangeX4, mgt |
| moxcms | 0.8.1 | Apache-2.0 OR BSD-3-Clause | Radzivon Bartoshyk |
| multiversion | 0.8.1 | Apache-2.0 OR MIT | Caleb Zulawski |
| multiversion-macros | 0.8.1 | Apache-2.0 OR MIT | Caleb Zulawski |
| mutate_once | 0.1.2 | BSD-2-Clause | KAMADA Ken'ichi |
| n0-dns-resolver | 0.1.1 | Apache-2.0 OR MIT | n0 team |
| n0-error | 1.0.3 | Apache-2.0 OR MIT | Frando, n0 team |
| n0-error-macros | 1.0.3 | Apache-2.0 OR MIT | Frando, n0 team |
| n0-future | 0.3.2 | Apache-2.0 OR MIT | Philipp Krüger, n0 team |
| n0-watcher | 1.0.1 | Apache-2.0 OR MIT | dignifiedquire, n0 team |
| naga | 27.0.3 | Apache-2.0 OR MIT | gfx-rs developers |
| ndarray | 0.17.2 | Apache-2.0 OR MIT | Ulrik Sverdrup "bluss", Jim Turner |
| ndk | 0.9.0 | Apache-2.0 OR MIT | The Rust Mobile contributors |
| ndk-context | 0.1.1 | Apache-2.0 OR MIT | The Rust Windowing contributors |
| ndk-sys | 0.6.0+11769913 | Apache-2.0 OR MIT | The Rust Windowing contributors |
| netdev | 0.47.0 | MIT | shellrow |
| netlink-packet-core | 0.9.0 | MIT | Corentin Henry |
| netlink-packet-route | 0.33.0 | MIT | Corentin Henry |
| netlink-proto | 0.13.0 | MIT | Corentin Henry |
| netlink-sys | 0.9.0 | MIT | Corentin Henry |
| netwatch | 0.20.2 | Apache-2.0 OR MIT | n0 team |
| new_debug_unreachable | 1.0.6 | MIT | Matt Brubeck, Jonathan Reem |
| no_std_io2 | 0.9.4 | Apache-2.0 OR MIT | – |
| nom | 7.1.3 | MIT | contact@geoffroycouprie.com |
| nom | 8.0.0 | MIT | contact@geoffroycouprie.com |
| nom-language | 0.1.0 | MIT | contact@geoffroycouprie.com |
| nonmax | 0.5.5 | Apache-2.0 OR MIT | Lucien Greathouse |
| noop_proc_macro | 0.3.0 | MIT | Luca Barbato |
| noq | 1.4.0 | Apache-2.0 OR MIT | – |
| noq-proto | 1.4.0 | Apache-2.0 OR MIT | – |
| noq-udp | 1.4.1 | Apache-2.0 OR MIT | – |
| num | 0.4.3 | Apache-2.0 OR MIT | The Rust Project Developers |
| num-bigint | 0.4.8 | Apache-2.0 OR MIT | The Rust Project Developers |
| num-complex | 0.4.6 | Apache-2.0 OR MIT | The Rust Project Developers |
| num-conv | 0.2.2 | Apache-2.0 OR MIT | Jacob Pratt |
| num-derive | 0.4.2 | Apache-2.0 OR MIT | The Rust Project Developers |
| num-integer | 0.1.47 | Apache-2.0 OR MIT | The Rust Project Developers |
| num-iter | 0.1.46 | Apache-2.0 OR MIT | The Rust Project Developers |
| num-rational | 0.4.2 | Apache-2.0 OR MIT | The Rust Project Developers |
| num-traits | 0.2.19 | Apache-2.0 OR MIT | The Rust Project Developers |
| num_enum | 0.7.6 | Apache-2.0 OR BSD-3-Clause OR MIT | Daniel Wagner-Hall, Daniel Henry-Mantilla, Vincent Esche |
| num_enum_derive | 0.7.6 | Apache-2.0 OR BSD-3-Clause OR MIT | Daniel Wagner-Hall, Daniel Henry-Mantilla, Vincent Esche |
| objc | 0.2.7 | MIT | Steven Sheldon |
| objc-sys | 0.3.5 | MIT | Mads Marquart |
| objc2 | 0.5.3 | MIT | Steven Sheldon, Mads Marquart |
| objc2 | 0.6.5 | MIT | Mads Marquart |
| objc2-authentication-services | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-av-foundation | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-avf-audio | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-cloud-kit | 0.2.2 | MIT | – |
| objc2-cloud-kit | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-contacts | 0.2.2 | MIT | – |
| objc2-core-audio | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-core-audio-types | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-core-data | 0.2.2 | MIT | – |
| objc2-core-data | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-core-foundation | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-core-graphics | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-core-image | 0.2.2 | MIT | – |
| objc2-core-image | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-core-location | 0.2.2 | MIT | – |
| objc2-core-location | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-core-media | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-core-ml | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-core-text | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-core-video | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-encode | 4.1.0 | MIT | Mads Marquart |
| objc2-foundation | 0.2.2 | MIT | – |
| objc2-foundation | 0.3.2 | MIT | – |
| objc2-image-io | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-io-surface | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-link-presentation | 0.2.2 | MIT | – |
| objc2-media-toolbox | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-metal | 0.2.2 | MIT | – |
| objc2-metal | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-quartz-core | 0.2.2 | MIT | – |
| objc2-quartz-core | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-security | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-symbols | 0.2.2 | MIT | – |
| objc2-system-configuration | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-ui-kit | 0.2.2 | MIT | – |
| objc2-ui-kit | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-uniform-type-identifiers | 0.2.2 | MIT | – |
| objc2-uniform-type-identifiers | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-user-notifications | 0.2.2 | MIT | – |
| objc2-user-notifications | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| objc2-vision | 0.3.2 | Apache-2.0 OR MIT OR Zlib | – |
| once_cell | 1.21.4 | Apache-2.0 OR MIT | Aleksey Kladov |
| opaque-debug | 0.3.1 | Apache-2.0 OR MIT | RustCrypto Developers |
| openssl-probe | 0.2.2 | Apache-2.0 OR MIT | Alex Crichton |
| ordered-float | 5.5.1 | MIT | Jonathan Reem, Matt Brubeck |
| ordered-stream | 0.2.0 | Apache-2.0 OR MIT | Daniel De Graaf, Zeeshan Ali Khan |
| owned_ttf_parser | 0.25.1 | Apache-2.0 | Alex Butler |
| palette | 0.7.7 | Apache-2.0 OR MIT | Erik Hedvall |
| palette_derive | 0.7.7 | Apache-2.0 OR MIT | Erik Hedvall |
| palette_math | 0.7.7 | Apache-2.0 OR MIT | Erik Hedvall |
| papaya | 0.2.5 | MIT | Ibraheem Ahmed |
| parking | 2.2.1 | Apache-2.0 OR MIT | Stjepan Glavina, The Rust Project Developers |
| parking_lot | 0.12.5 | Apache-2.0 OR MIT | Amanieu d'Antras |
| parking_lot_core | 0.9.12 | Apache-2.0 OR MIT | Amanieu d'Antras |
| paste | 1.0.15 | Apache-2.0 OR MIT | David Tolnay |
| pastey | 0.1.1 | Apache-2.0 OR MIT | Aditya Kumar, David Tolnay |
| pastey | 0.2.3 | Apache-2.0 OR MIT | Aditya Kumar, David Tolnay |
| pdfium-render | 0.9.5 | Apache-2.0 OR MIT | Alastair Carey |
| pem-rfc7468 | 1.0.0 | Apache-2.0 OR MIT | RustCrypto Developers |
| peniko | 0.6.1 | Apache-2.0 OR MIT | – |
| percent-encoding | 2.3.2 | Apache-2.0 OR MIT | The rust-url developers |
| phf | 0.13.1 | MIT | Steven Fackler |
| phf_generator | 0.13.1 | MIT | Steven Fackler |
| phf_macros | 0.13.1 | MIT | Steven Fackler |
| phf_shared | 0.13.1 | MIT | Steven Fackler |
| pic-scale | 0.7.14 | Apache-2.0 OR BSD-3-Clause | Radzivon Bartoshyk |
| pico-args | 0.5.0 | MIT | Yevhenii Reizner |
| pin-project | 1.1.13 | Apache-2.0 OR MIT | – |
| pin-project-internal | 1.1.13 | Apache-2.0 OR MIT | – |
| pin-project-lite | 0.2.17 | Apache-2.0 OR MIT | – |
| piston-float | 1.0.1 | MIT | bvssvni |
| pkcs8 | 0.11.0 | Apache-2.0 OR MIT | RustCrypto Developers |
| plain | 0.2.3 | Apache-2.0 OR MIT | jzr |
| plist | 1.10.4 | MIT | Ed Barnard |
| png | 0.17.16 | Apache-2.0 OR MIT | The image-rs Developers |
| png | 0.18.1 | Apache-2.0 OR MIT | The image-rs Developers |
| polling | 3.11.0 | Apache-2.0 OR MIT | Stjepan Glavina, John Nunley |
| poly1305 | 0.8.0 | Apache-2.0 OR MIT | RustCrypto Developers |
| polycool | 0.4.0 | Apache-2.0 OR MIT | – |
| polyval | 0.6.2 | Apache-2.0 OR MIT | RustCrypto Developers |
| portable-atomic | 1.15.0 | Apache-2.0 OR MIT | – |
| portmapper | 0.20.2 | Apache-2.0 OR MIT | n0 team |
| postcard | 1.1.3 | Apache-2.0 OR MIT | James Munns |
| postcard-derive | 0.2.2 | Apache-2.0 OR MIT | Lachlan Sneff, James Munns |
| potential_utf | 0.1.6 | Unicode-3.0 | The ICU4X Project Developers |
| powerfmt | 0.2.1 | Apache-2.0 OR MIT | Jacob Pratt |
| ppv-lite86 | 0.2.21 | Apache-2.0 OR MIT | The CryptoCorrosion Contributors |
| presser | 0.3.1 | Apache-2.0 OR MIT | Embark, Gray Olson |
| pretty_assertions | 1.4.1 | Apache-2.0 OR MIT | Colin Kiegel, Florent Fayolle, Tom Milligan |
| primal-check | 0.3.4 | Apache-2.0 OR MIT | Huon Wilson |
| primefield | 0.14.0 | Apache-2.0 OR MIT | RustCrypto Developers |
| primeorder | 0.14.0 | Apache-2.0 OR MIT | RustCrypto Developers |
| proc-macro-crate | 3.5.0 | Apache-2.0 OR MIT | Bastian Köcher |
| proc-macro-hack | 0.5.20+deprecated | Apache-2.0 OR MIT | David Tolnay |
| proc-macro2 | 1.0.107 | Apache-2.0 OR MIT | David Tolnay, Alex Crichton |
| profiling | 1.0.18 | Apache-2.0 OR MIT | Philip Degarmo |
| profiling-procmacros | 1.0.18 | Apache-2.0 OR MIT | Philip Degarmo |
| prost | 0.14.6 | Apache-2.0 | Dan Burkert, Lucio Franco, Casper Meijn, Tokio Contributors |
| prost-derive | 0.14.6 | Apache-2.0 | Dan Burkert, Lucio Franco, Casper Meijn, Tokio Contributors |
| psl | 2.1.279 | Apache-2.0 OR MIT | rushmorem |
| psl-types | 2.0.11 | Apache-2.0 OR MIT | rushmorem |
| psm | 0.1.32 | Apache-2.0 OR MIT | Simonas Kazlauskas |
| ptr_meta | 0.1.4 | MIT | David Koloski |
| ptr_meta_derive | 0.1.4 | MIT | David Koloski |
| pxfm | 0.1.30 | Apache-2.0 OR BSD-3-Clause | Radzivon Bartoshyk |
| qoi | 0.4.1 | Apache-2.0 OR MIT | Ivan Smirnov |
| qrcode | 0.13.0 | Apache-2.0 OR MIT | kennytm |
| quick-error | 2.0.1 | Apache-2.0 OR MIT | Paul Colomiets, Colin Kiegel |
| quick-xml | 0.38.4 | MIT | – |
| quick-xml | 0.41.0 | MIT | – |
| quick-xml | 0.42.0 | MIT | – |
| quick_cache | 0.6.24 | MIT | Arthur Silva |
| quote | 1.0.47 | Apache-2.0 OR MIT | David Tolnay |
| radium | 0.7.0 | MIT | Nika Layzell, myrrlyn |
| rand | 0.10.4 | Apache-2.0 OR MIT | The Rand Project Developers, The Rust Project Developers |
| rand | 0.8.8 | Apache-2.0 OR MIT | The Rand Project Developers, The Rust Project Developers |
| rand | 0.9.5 | Apache-2.0 OR MIT | The Rand Project Developers, The Rust Project Developers |
| rand_chacha | 0.3.1 | Apache-2.0 OR MIT | The Rand Project Developers, The Rust Project Developers, The CryptoCorrosion Contributors |
| rand_chacha | 0.9.0 | Apache-2.0 OR MIT | The Rand Project Developers, The Rust Project Developers, The CryptoCorrosion Contributors |
| rand_core | 0.10.1 | Apache-2.0 OR MIT | The Rand Project Developers |
| rand_core | 0.6.4 | Apache-2.0 OR MIT | The Rand Project Developers, The Rust Project Developers |
| rand_core | 0.9.5 | Apache-2.0 OR MIT | The Rand Project Developers, The Rust Project Developers |
| rand_distr | 0.6.0 | Apache-2.0 OR MIT | The Rand Project Developers |
| rand_pcg | 0.10.3 | Apache-2.0 OR MIT | The Rand Project Developers |
| rand_xoshiro | 0.7.0 | Apache-2.0 OR MIT | The Rand Project Developers |
| range-alloc | 0.1.5 | Apache-2.0 OR MIT | the gfx-rs Developers |
| rangemap | 1.8.0 | Apache-2.0 OR MIT | Jeff Parsons |
| rapidhash | 4.5.1 | Apache-2.0 OR MIT | Liam Gray |
| rav1e | 0.8.1 | BSD-2-Clause | Thomas Daede |
| ravif | 0.13.0 | BSD-3-Clause | Kornel Lesiński |
| raw-window-handle | 0.6.2 | Apache-2.0 OR MIT OR Zlib | Osspial |
| rawpointer | 0.2.1 | Apache-2.0 OR MIT | bluss |
| rayon | 1.12.0 | Apache-2.0 OR MIT | – |
| rayon-core | 1.13.0 | Apache-2.0 OR MIT | – |
| read-fonts | 0.35.0 | Apache-2.0 OR MIT | – |
| read-fonts | 0.39.2 | Apache-2.0 OR MIT | – |
| read-fonts | 0.41.0 | Apache-2.0 OR MIT | – |
| regex | 1.13.2 | Apache-2.0 OR MIT | The Rust Project Developers, Andrew Gallant |
| regex-automata | 0.4.19 | Apache-2.0 OR MIT | The Rust Project Developers, Andrew Gallant |
| regex-syntax | 0.6.29 | Apache-2.0 OR MIT | The Rust Project Developers |
| regex-syntax | 0.8.12 | Apache-2.0 OR MIT | The Rust Project Developers, Andrew Gallant |
| rend | 0.4.2 | MIT | David Koloski |
| renderdoc-sys | 1.1.0 | Apache-2.0 OR MIT | Eyal Kalderon |
| reqwest | 0.13.5 | Apache-2.0 OR MIT | Sean McArthur |
| resvg | 0.45.1 | Apache-2.0 OR MIT | – |
| rgb | 0.8.53 | MIT | Kornel Lesiński, James Forster |
| ring | 0.17.14 | Apache-2.0 AND ISC | – |
| rkyv | 0.7.46 | MIT | David Koloski |
| rkyv_derive | 0.7.46 | MIT | David Koloski |
| roman-numerals-rs | 3.1.0 | 0BSD OR CC0-1.0 | Adam Turner |
| rowan | 0.15.19 | Apache-2.0 OR MIT | Aleksey Kladov |
| roxmltree | 0.20.0 | Apache-2.0 OR MIT | Yevhenii Reizner |
| roxmltree | 0.21.2 | Apache-2.0 OR MIT | Yevhenii Reizner |
| rqrr | 0.11.0 | (MIT OR Apache-2.0) AND ISC | WanzenBug |
| rust_decimal | 1.43.0 | MIT | Paul Mason |
| rustc-hash | 1.1.0 | Apache-2.0 OR MIT | The Rust Project Developers |
| rustc-hash | 2.1.3 | Apache-2.0 OR MIT | The Rust Project Developers |
| rustfft | 6.4.1 | Apache-2.0 OR MIT | Allen Welkie, Elliott Mahler |
| rustix | 0.38.44 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Dan Gohman, Jakub Konka |
| rustix | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Dan Gohman, Jakub Konka |
| rustls | 0.23.46 | Apache-2.0 OR ISC OR MIT | – |
| rustls-native-certs | 0.8.5 | Apache-2.0 OR ISC OR MIT | – |
| rustls-pki-types | 1.16.0 | Apache-2.0 OR MIT | – |
| rustls-platform-verifier | 0.7.1 | Apache-2.0 OR MIT | – |
| rustls-platform-verifier-android | 0.2.0 | Apache-2.0 OR MIT | – |
| rustls-webpki | 0.103.17 | ISC | – |
| rustversion | 1.0.23 | Apache-2.0 OR MIT | David Tolnay |
| rustybuzz | 0.20.1 | MIT | Caleb Maclennan, Laurenz Stampfl, Yevhenii Reizner, خالد حسني (Khaled Hosny) |
| ryu | 1.0.23 | Apache-2.0 OR BSL-1.0 | David Tolnay |
| safe_arch | 0.7.4 | Apache-2.0 OR MIT OR Zlib | Lokathor |
| same-file | 1.0.6 | MIT OR Unlicense | Andrew Gallant |
| schannel | 0.1.30 | MIT | Steven Fackler, Steffen Butzer |
| scoped-tls | 1.0.1 | Apache-2.0 OR MIT | Alex Crichton |
| scopeguard | 1.2.0 | Apache-2.0 OR MIT | bluss |
| scroll | 0.12.0 | MIT | m4b, Ted Mielczarek |
| scroll_derive | 0.12.1 | MIT | m4b, Ted Mielczarek, Systemcluster |
| sctk-adwaita | 0.10.1 | MIT | Poly |
| seahash | 4.1.0 | MIT | ticki, Tom Almeida |
| sec1 | 0.8.1 | Apache-2.0 OR MIT | RustCrypto Developers |
| security-framework | 3.7.0 | Apache-2.0 OR MIT | Steven Fackler, Kornel |
| security-framework-sys | 2.17.0 | Apache-2.0 OR MIT | Steven Fackler, Kornel |
| seize | 0.5.1 | MIT | Ibraheem Ahmed |
| self_cell | 1.3.0 | Apache-2.0 OR GPL-2.0-only | Lukas Bergdoll |
| semver | 1.0.28 | Apache-2.0 OR MIT | David Tolnay |
| serde | 1.0.229 | Apache-2.0 OR MIT | Erick Tryzelaar, David Tolnay |
| serde_bytes | 0.11.19 | Apache-2.0 OR MIT | David Tolnay |
| serde_columnar | 0.3.14 | Apache-2.0 OR MIT | leonzhao, zxch3n |
| serde_columnar_derive | 0.3.7 | Apache-2.0 OR MIT | leonzhao, zxch3n |
| serde_core | 1.0.229 | Apache-2.0 OR MIT | Erick Tryzelaar, David Tolnay |
| serde_derive | 1.0.229 | Apache-2.0 OR MIT | Erick Tryzelaar, David Tolnay |
| serde_json | 1.0.154 | Apache-2.0 OR MIT | – |
| serde_path_to_error | 0.1.20 | Apache-2.0 OR MIT | David Tolnay |
| serde_repr | 0.1.21 | Apache-2.0 OR MIT | David Tolnay |
| serde_spanned | 0.6.9 | Apache-2.0 OR MIT | – |
| serde_spanned | 1.1.3 | Apache-2.0 OR MIT | – |
| serde_yaml | 0.9.34+deprecated | Apache-2.0 OR MIT | David Tolnay |
| serdect | 0.4.3 | Apache-2.0 OR MIT | RustCrypto Developers |
| sha1_smol | 1.0.1 | BSD-3-Clause | Armin Ronacher |
| sha2 | 0.10.9 | Apache-2.0 OR MIT | RustCrypto Developers |
| sha2 | 0.11.1 | Apache-2.0 OR MIT | RustCrypto Developers |
| signal-hook-registry | 1.4.8 | Apache-2.0 OR MIT | Michal 'vorner' Vaner, Masaki Hara |
| signature | 3.0.0 | Apache-2.0 OR MIT | RustCrypto Developers |
| simd-adler32 | 0.3.10 | MIT | Marvin Countryman |
| simd_cesu8 | 1.2.0 | Apache-2.0 OR MIT | Sean C. Roach |
| simd_helpers | 0.1.0 | MIT | Luca Barbato |
| simdutf8 | 0.1.5 | Apache-2.0 OR MIT | Hans Kratz |
| simple-dns | 0.12.0 | MIT | Ilson Roberto Balliego Junior |
| simple-dns | 0.13.1 | MIT | Ilson Roberto Balliego Junior |
| simplecss | 0.2.2 | Apache-2.0 OR MIT | – |
| siphasher | 1.0.4 | Apache-2.0 OR MIT | Frank Denis |
| skrifa | 0.37.0 | Apache-2.0 OR MIT | – |
| skrifa | 0.42.1 | Apache-2.0 OR MIT | – |
| skrifa | 0.44.0 | Apache-2.0 OR MIT | – |
| slab | 0.4.12 | MIT | Carl Lerche |
| slotmap | 1.1.1 | Zlib | Orson Peters |
| smallvec | 1.16.6 | Apache-2.0 OR MIT | The Servo Project Developers |
| smawk | 0.3.3 | MIT | Martin Geisler |
| smithay-client-toolkit | 0.19.2 | MIT | Elinor Berger, i509VCB, Ashley Wulber |
| smithay-client-toolkit | 0.20.0 | MIT | Elinor Berger, i509VCB, Ashley Wulber |
| smithay-clipboard | 0.7.3 | MIT | Kirill Chibisov, Elinor Berger |
| smol_str | 0.2.2 | Apache-2.0 OR MIT | Aleksey Kladov |
| socket2 | 0.6.5 | Apache-2.0 OR MIT | Alex Crichton, Thomas de Zeeuw |
| softbuffer | 0.4.8 | Apache-2.0 OR MIT | – |
| sorted-index-buffer | 0.2.1 | Apache-2.0 OR MIT | rklaehn, n0 team |
| spez | 0.1.2 | BSD-2-Clause | Mara Bos |
| spin | 0.10.1 | MIT | Mathijs van de Nes, John Ericson, Joshua Barretto |
| spin | 0.9.9 | MIT | Mathijs van de Nes, John Ericson, Joshua Barretto |
| spirv | 0.3.0+sdk-1.3.268.0 | Apache-2.0 | Lei Zhang |
| spki | 0.8.1 | Apache-2.0 OR MIT | RustCrypto Developers |
| stable_deref_trait | 1.2.1 | Apache-2.0 OR MIT | Robert Grosse |
| stacker | 0.1.25 | Apache-2.0 OR MIT | Alex Crichton, Simonas Kazlauskas |
| static_assertions | 1.1.0 | Apache-2.0 OR MIT | Nikolai Vazquez |
| strength_reduce | 0.2.4 | Apache-2.0 OR MIT | Elliott Mahler |
| strict-num | 0.1.1 | MIT | Yevhenii Reizner |
| string-interner | 0.20.0 | Apache-2.0 OR MIT | Robbepop |
| strsim | 0.11.1 | MIT | Danny Guo, maxbachmann |
| strum | 0.27.2 | MIT | Peter Glotfelty |
| strum | 0.28.0 | MIT | Peter Glotfelty |
| strum_macros | 0.27.2 | MIT | Peter Glotfelty |
| strum_macros | 0.28.0 | MIT | Peter Glotfelty |
| subtle | 2.6.1 | BSD-3-Clause | Isis Lovecruft, Henry de Valence |
| svg_fmt | 0.4.5 | Apache-2.0 OR MIT | Nicolas Silva |
| svgtypes | 0.15.3 | Apache-2.0 OR MIT | – |
| svgtypes | 0.16.2 | Apache-2.0 OR MIT | – |
| swash | 0.2.10 | Apache-2.0 OR MIT | Chad Brokaw |
| syn | 1.0.109 | Apache-2.0 OR MIT | David Tolnay |
| syn | 2.0.119 | Apache-2.0 OR MIT | David Tolnay |
| syn | 3.0.10 | Apache-2.0 OR MIT | David Tolnay |
| sync_wrapper | 1.0.2 | Apache-2.0 | Actyx AG |
| synstructure | 0.14.0 | MIT | Nika Layzell |
| syntect | 5.3.0 | MIT | Tristan Hume |
| sys-locale | 0.3.2 | Apache-2.0 OR MIT | 1Password |
| system-configuration | 0.8.0 | Apache-2.0 OR MIT | Mullvad VPN |
| system-configuration-sys | 0.6.0 | Apache-2.0 OR MIT | Mullvad VPN |
| tap | 1.0.1 | MIT | Elliott Linder, myrrlyn |
| tar | 0.4.46 | Apache-2.0 OR MIT | Alex Crichton |
| target-features | 0.1.6 | Apache-2.0 OR MIT | Caleb Zulawski |
| tempfile | 3.27.0 | Apache-2.0 OR MIT | Steven Allen, The Rust Project Developers, Ashley Mannix, Jason White |
| termcolor | 1.4.1 | MIT OR Unlicense | Andrew Gallant |
| text-size | 1.1.1 | Apache-2.0 OR MIT | Aleksey Kladov, Christopher Durham (CAD97) |
| textwrap | 0.16.4 | MIT | – |
| thin-vec | 0.2.21 | Apache-2.0 OR MIT | Aria Beingessner |
| thiserror | 1.0.69 | Apache-2.0 OR MIT | David Tolnay |
| thiserror | 2.0.21 | Apache-2.0 OR MIT | David Tolnay |
| thiserror-impl | 1.0.69 | Apache-2.0 OR MIT | David Tolnay |
| thiserror-impl | 2.0.21 | Apache-2.0 OR MIT | David Tolnay |
| thread_local | 1.1.10 | Apache-2.0 OR MIT | Amanieu d'Antras |
| tiff | 0.11.3 | MIT | The image-rs Developers |
| time | 0.3.55 | Apache-2.0 OR MIT | Jacob Pratt, Time contributors |
| time-core | 0.1.9 | Apache-2.0 OR MIT | Jacob Pratt, Time contributors |
| time-macros | 0.2.32 | Apache-2.0 OR MIT | Jacob Pratt, Time contributors |
| tiny-skia | 0.11.4 | BSD-3-Clause | Yevhenii Reizner |
| tiny-skia-path | 0.11.4 | BSD-3-Clause | Yevhenii Reizner |
| tiny-skia-path | 0.12.0 | BSD-3-Clause | Yevhenii Reizner |
| tiny-xlib | 0.2.5 | Apache-2.0 OR MIT OR Zlib | John Nunley |
| tinystr | 0.8.5 | Unicode-3.0 | The ICU4X Project Developers |
| tinyvec | 1.13.3 | Apache-2.0 OR MIT OR Zlib | Lokathor |
| tokio | 1.54.1 | MIT | Tokio Contributors |
| tokio-macros | 2.7.2 | MIT | Tokio Contributors |
| tokio-rustls | 0.26.6 | Apache-2.0 OR MIT | – |
| tokio-stream | 0.1.19 | MIT | Tokio Contributors |
| tokio-util | 0.7.20 | MIT | Tokio Contributors |
| tokio-websockets | 0.13.3 | MIT | – |
| toml | 0.8.23 | Apache-2.0 OR MIT | – |
| toml | 1.2.1+spec-1.1.0 | Apache-2.0 OR MIT | – |
| toml_datetime | 0.6.11 | Apache-2.0 OR MIT | – |
| toml_datetime | 1.1.3+spec-1.1.0 | Apache-2.0 OR MIT | – |
| toml_edit | 0.22.27 | Apache-2.0 OR MIT | – |
| toml_edit | 0.25.19+spec-1.1.0 | Apache-2.0 OR MIT | – |
| toml_parser | 1.1.5+spec-1.1.0 | Apache-2.0 OR MIT | – |
| toml_write | 0.1.2 | Apache-2.0 OR MIT | – |
| toml_writer | 1.2.0+spec-1.1.0 | Apache-2.0 OR MIT | – |
| tower | 0.5.3 | MIT | Tower Maintainers |
| tower-http | 0.6.11 | MIT | Tower Maintainers |
| tower-layer | 0.3.3 | MIT | Tower Maintainers |
| tower-service | 0.3.3 | MIT | Tower Maintainers |
| tracing | 0.1.44 | MIT | Eliza Weisman, Tokio Contributors |
| tracing-attributes | 0.1.31 | MIT | Tokio Contributors, Eliza Weisman, David Barsky |
| tracing-core | 0.1.36 | MIT | Tokio Contributors |
| tract-core | 0.23.11 | Apache-2.0 OR MIT | Mathieu Poumeyrol |
| tract-data | 0.23.11 | Apache-2.0 OR MIT | Mathieu Poumeyrol |
| tract-extra | 0.23.11 | Apache-2.0 OR MIT | Mathieu Poumeyrol |
| tract-hir | 0.23.11 | Apache-2.0 OR MIT | Mathieu Poumeyrol |
| tract-linalg | 0.23.11 | Apache-2.0 OR MIT | Mathieu Poumeyrol |
| tract-nnef | 0.23.11 | Apache-2.0 OR MIT | Mathieu Poumeyrol |
| tract-onnx | 0.23.11 | Apache-2.0 OR MIT | Mathieu Poumeyrol |
| tract-onnx-opl | 0.23.11 | Apache-2.0 OR MIT | Mathieu Poumeyrol |
| tract-transformers | 0.23.11 | Apache-2.0 OR MIT | Mathieu Poumeyrol, Louis Chouraki |
| transpose | 0.2.3 | Apache-2.0 OR MIT | Elliott Mahler |
| try-lock | 0.2.5 | MIT | Sean McArthur |
| ttf-parser | 0.25.1 | Apache-2.0 OR MIT | Caleb Maclennan, Laurenz Stampfl, Yevhenii Reizner, خالد حسني (Khaled Hosny) |
| two-face | 0.4.5 | Apache-2.0 OR MIT | – |
| twox-hash | 2.1.5 | MIT | Jake Goulding |
| typed-arena | 2.0.2 | MIT | The typed-arena developers |
| typeid | 1.0.3 | Apache-2.0 OR MIT | David Tolnay |
| typenum | 1.20.1 | Apache-2.0 OR MIT | – |
| typst | 0.15.1 | Apache-2.0 | The Typst Project Developers |
| typst-assets | 0.15.1 | Apache-2.0 | The Typst Project Developers |
| typst-eval | 0.15.1 | Apache-2.0 | The Typst Project Developers |
| typst-html | 0.15.1 | Apache-2.0 | The Typst Project Developers |
| typst-layout | 0.15.1 | Apache-2.0 | The Typst Project Developers |
| typst-library | 0.15.1 | Apache-2.0 | The Typst Project Developers |
| typst-macros | 0.15.1 | Apache-2.0 | The Typst Project Developers |
| typst-realize | 0.15.1 | Apache-2.0 | The Typst Project Developers |
| typst-svg | 0.15.1 | Apache-2.0 | The Typst Project Developers |
| typst-syntax | 0.15.1 | Apache-2.0 | The Typst Project Developers |
| typst-timing | 0.15.1 | Apache-2.0 | The Typst Project Developers |
| typst-utils | 0.15.1 | Apache-2.0 | The Typst Project Developers |
| uds_windows | 1.2.1 | MIT | Azure IoT Edge Devs, Harald Hoyer |
| unic-langid | 0.9.6 | Apache-2.0 OR MIT | Zibi Braniecki |
| unic-langid-impl | 0.9.6 | Apache-2.0 OR MIT | Zibi Braniecki |
| unic-langid-macros | 0.9.6 | Apache-2.0 OR MIT | Zibi Braniecki |
| unic-langid-macros-impl | 0.9.6 | Apache-2.0 OR MIT | Zibi Braniecki |
| unicode-bidi | 0.3.18 | Apache-2.0 OR MIT | The Servo Project Developers |
| unicode-bidi-mirroring | 0.4.0 | Apache-2.0 OR MIT | Yevhenii Reizner |
| unicode-ccc | 0.4.0 | Apache-2.0 OR MIT | Yevhenii Reizner |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | David Tolnay |
| unicode-linebreak | 0.1.5 | Apache-2.0 | Axel Forsman |
| unicode-math-class | 0.1.0 | Apache-2.0 OR MIT | Laurenz |
| unicode-normalization | 0.1.26 | (MIT OR Apache-2.0) AND Unicode-3.0 | kwantam, Manish Goregaokar |
| unicode-properties | 0.1.5 | (MIT OR Apache-2.0) AND Unicode-3.0 | Charles Lew, Manish Goregaokar |
| unicode-script | 0.5.9 | Apache-2.0 OR MIT | Manish Goregaokar |
| unicode-segmentation | 1.13.3 | Apache-2.0 OR MIT | kwantam, Manish Goregaokar |
| unicode-vo | 0.1.0 | Apache-2.0 OR MIT | Evgeniy Reizner |
| unicode-width | 0.2.3 | Apache-2.0 OR MIT | kwantam, Manish Goregaokar |
| unicode-xid | 0.2.6 | Apache-2.0 OR MIT | erick.tryzelaar, kwantam, Manish Goregaokar |
| uniffi | 0.32.2 | MPL-2.0 | – |
| uniffi_bindgen | 0.32.2 | MPL-2.0 | – |
| uniffi_core | 0.32.2 | MPL-2.0 | – |
| uniffi_internal_macros | 0.32.2 | MPL-2.0 | – |
| uniffi_macros | 0.32.2 | MPL-2.0 | – |
| uniffi_meta | 0.32.2 | MPL-2.0 | – |
| uniffi_pipeline | 0.32.2 | MPL-2.0 | – |
| uniffi_udl | 0.32.2 | MPL-2.0 | – |
| universal-hash | 0.5.1 | Apache-2.0 OR MIT | RustCrypto Developers |
| unsafe-libyaml | 0.2.11 | MIT | David Tolnay |
| unscanny | 0.1.0 | Apache-2.0 OR MIT | Laurenz |
| untrusted | 0.9.0 | ISC | Brian Smith |
| uoctl | 1.0.1 | 0BSD | – |
| url | 2.5.8 | Apache-2.0 OR MIT | The rust-url developers |
| usvg | 0.45.1 | Apache-2.0 OR MIT | – |
| usvg | 0.47.0 | Apache-2.0 OR MIT | – |
| utf16_iter | 1.1.0 | Apache-2.0 OR MIT | Henri Sivonen |
| utf16string | 0.2.0 | Apache-2.0 OR MIT | Floris Bruynooghe, Sentry |
| utf8_iter | 1.1.0 | Apache-2.0 OR MIT | Henri Sivonen |
| utf_types | 1.0.0 | Apache-2.0 OR MIT | Henri Sivonen |
| uuid | 1.29.3 | Apache-2.0 OR MIT | – |
| v_frame | 0.3.9 | BSD-2-Clause | Luca Barbato |
| vecmath | 1.0.0 | MIT | bvssvni |
| vello_common | 0.0.8 | Apache-2.0 OR MIT | – |
| vello_common | 0.0.9 | Apache-2.0 OR MIT | – |
| vello_cpu | 0.0.8 | Apache-2.0 OR MIT | – |
| walkdir | 2.5.0 | MIT OR Unlicense | Andrew Gallant |
| want | 0.3.2 | MIT | Sean McArthur |
| wasm-bindgen | 0.2.130 | Apache-2.0 OR MIT | The wasm-bindgen Developers |
| wasm-bindgen-macro | 0.2.130 | Apache-2.0 OR MIT | The wasm-bindgen Developers |
| wasm-bindgen-macro-support | 0.2.130 | Apache-2.0 OR MIT | The wasm-bindgen Developers |
| wasm-bindgen-shared | 0.2.130 | Apache-2.0 OR MIT | The wasm-bindgen Developers |
| wasmi | 1.1.0 | Apache-2.0 OR MIT | Robin Freyler |
| wasmi_collections | 1.1.0 | Apache-2.0 OR MIT | Robin Freyler |
| wasmi_core | 1.1.0 | Apache-2.0 OR MIT | Robin Freyler |
| wasmi_ir | 1.1.0 | Apache-2.0 OR MIT | Robin Freyler |
| wasmparser | 0.239.0 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Yury Delendik |
| wayland-backend | 0.3.17 | MIT | Elinor Berger |
| wayland-client | 0.31.15 | MIT | Elinor Berger |
| wayland-csd-frame | 0.3.0 | MIT | Kirill Chibisov |
| wayland-cursor | 0.31.14 | MIT | Elinor Berger |
| wayland-protocols | 0.32.13 | MIT | Elinor Berger |
| wayland-protocols-experimental | 20250721.0.1 | MIT | Elinor Berger |
| wayland-protocols-misc | 0.3.12 | MIT | Elinor Berger |
| wayland-protocols-plasma | 0.3.12 | MIT | Elinor Berger |
| wayland-protocols-wlr | 0.3.12 | MIT | Elinor Berger |
| wayland-scanner | 0.31.11 | MIT | Elinor Berger |
| wayland-sys | 0.31.11 | MIT | Elinor Berger |
| web-time | 1.1.0 | Apache-2.0 OR MIT | – |
| webpki-roots | 1.0.12 | CDLA-Permissive-2.0 | – |
| webview2-com | 0.39.1 | MIT | – |
| webview2-com-macros | 0.8.1 | MIT | – |
| webview2-com-sys | 0.39.1 | MIT | – |
| weedle2 | 5.0.0 | MIT | Sharad Chand, Jan-Erik Rediger |
| weezl | 0.1.12 | Apache-2.0 OR MIT | The image-rs Developers |
| wgpu | 27.0.1 | Apache-2.0 OR MIT | gfx-rs developers |
| wgpu-core | 27.0.3 | Apache-2.0 OR MIT | gfx-rs developers |
| wgpu-core-deps-apple | 27.0.0 | Apache-2.0 OR MIT | gfx-rs developers |
| wgpu-core-deps-windows-linux-android | 27.0.0 | Apache-2.0 OR MIT | gfx-rs developers |
| wgpu-hal | 27.0.4 | Apache-2.0 OR MIT | gfx-rs developers |
| wgpu-types | 27.0.1 | Apache-2.0 OR MIT | gfx-rs developers |
| wide | 0.7.33 | Apache-2.0 OR MIT OR Zlib | Lokathor |
| widestring | 1.2.1 | Apache-2.0 OR MIT | – |
| winapi | 0.3.9 | Apache-2.0 OR MIT | Peter Atashian |
| winapi-util | 0.1.11 | MIT OR Unlicense | Andrew Gallant |
| window_clipboard | 0.5.1 | MIT | Héctor Ramón Jiménez |
| windows | 0.58.0 | Apache-2.0 OR MIT | Microsoft |
| windows | 0.62.2 | Apache-2.0 OR MIT | – |
| windows-collections | 0.3.2 | Apache-2.0 OR MIT | – |
| windows-core | 0.58.0 | Apache-2.0 OR MIT | Microsoft |
| windows-core | 0.62.2 | Apache-2.0 OR MIT | – |
| windows-future | 0.3.2 | Apache-2.0 OR MIT | – |
| windows-implement | 0.58.0 | Apache-2.0 OR MIT | Microsoft |
| windows-implement | 0.60.2 | Apache-2.0 OR MIT | – |
| windows-interface | 0.58.0 | Apache-2.0 OR MIT | Microsoft |
| windows-interface | 0.59.3 | Apache-2.0 OR MIT | – |
| windows-link | 0.2.1 | Apache-2.0 OR MIT | – |
| windows-numerics | 0.3.1 | Apache-2.0 OR MIT | – |
| windows-registry | 0.6.1 | Apache-2.0 OR MIT | – |
| windows-result | 0.2.0 | Apache-2.0 OR MIT | Microsoft |
| windows-result | 0.4.1 | Apache-2.0 OR MIT | – |
| windows-strings | 0.1.0 | Apache-2.0 OR MIT | Microsoft |
| windows-strings | 0.5.1 | Apache-2.0 OR MIT | – |
| windows-sys | 0.45.0 | Apache-2.0 OR MIT | Microsoft |
| windows-sys | 0.52.0 | Apache-2.0 OR MIT | Microsoft |
| windows-sys | 0.59.0 | Apache-2.0 OR MIT | Microsoft |
| windows-sys | 0.61.2 | Apache-2.0 OR MIT | – |
| windows-targets | 0.42.2 | Apache-2.0 OR MIT | Microsoft |
| windows-targets | 0.52.6 | Apache-2.0 OR MIT | Microsoft |
| windows-threading | 0.2.1 | Apache-2.0 OR MIT | – |
| windows_aarch64_msvc | 0.42.2 | Apache-2.0 OR MIT | Microsoft |
| windows_aarch64_msvc | 0.52.6 | Apache-2.0 OR MIT | Microsoft |
| windows_x86_64_gnu | 0.52.6 | Apache-2.0 OR MIT | Microsoft |
| windows_x86_64_msvc | 0.42.2 | Apache-2.0 OR MIT | Microsoft |
| windows_x86_64_msvc | 0.52.6 | Apache-2.0 OR MIT | Microsoft |
| winit | 0.30.13 | Apache-2.0 | The winit contributors, Pierre Krieger |
| winnow | 0.7.15 | MIT | – |
| winnow | 1.0.5 | MIT | – |
| wmi | 0.18.4 | Apache-2.0 OR MIT | Ohad Ravid |
| wnaf | 0.14.1 | Apache-2.0 OR MIT | RustCrypto Developers |
| write16 | 1.0.0 | Apache-2.0 OR MIT | – |
| writeable | 0.6.4 | Unicode-3.0 | The ICU4X Project Developers |
| wyz | 0.5.1 | MIT | myrrlyn |
| x11-dl | 2.21.0 | MIT | daggerbot, Erle Pereira, AltF02 |
| x11rb | 0.13.2 | Apache-2.0 OR MIT | Uli Schlachter, Eduardo Sánchez Muñoz, notgull |
| x11rb-protocol | 0.13.2 | Apache-2.0 OR MIT | Uli Schlachter, Eduardo Sánchez Muñoz, notgull |
| xattr | 1.7.0 | Apache-2.0 OR MIT | Steven Allen |
| xcursor | 0.3.11 | MIT | Samuele Esposito |
| xkbcommon-dl | 0.4.2 | MIT | Francesca Frangipane |
| xkeysym | 0.2.1 | Apache-2.0 OR MIT OR Zlib | John Nunley |
| xml-rs | 0.8.29 | MIT | Vladimir Matveev |
| xmltree | 0.10.3 | MIT | Andrew Chin |
| xmlwriter | 0.1.0 | MIT | Evgeniy Reizner |
| xxhash-rust | 0.8.21 | BSL-1.0 | Douman |
| y4m | 0.8.0 | MIT | Kagami Hiiragi |
| yaml-rust | 0.4.5 | Apache-2.0 OR MIT | Yuheng Chen |
| yansi | 1.0.1 | Apache-2.0 OR MIT | Sergio Benitez |
| yazi | 0.2.2 | Apache-2.0 OR MIT | Chad Brokaw |
| yoke | 0.8.4 | Unicode-3.0 | Manish Goregaokar |
| yoke-derive | 0.8.4 | Unicode-3.0 | Manish Goregaokar |
| zbus | 5.19.0 | MIT | Zeeshan Ali Khan |
| zbus_macros | 5.19.0 | MIT | Marc-André Lureau, Zeeshan Ali Khan |
| zbus_names | 4.3.5 | MIT | Zeeshan Ali Khan |
| zcheapstr | 1.4.0 | MIT | Zeeshan Ali Khan |
| zeno | 0.3.3 | Apache-2.0 OR MIT | Chad Brokaw |
| zerocopy | 0.8.63 | Apache-2.0 OR BSD-2-Clause OR MIT | – |
| zerocopy-derive | 0.8.63 | Apache-2.0 OR BSD-2-Clause OR MIT | – |
| zerofrom | 0.1.8 | Unicode-3.0 | The ICU4X Project Developers |
| zerofrom-derive | 0.1.8 | Unicode-3.0 | Manish Goregaokar |
| zeroize | 1.9.2 | Apache-2.0 OR MIT | The RustCrypto Project Developers |
| zeroize_derive | 1.5.0 | Apache-2.0 OR MIT | The RustCrypto Project Developers |
| zerotrie | 0.2.5 | Unicode-3.0 | The ICU4X Project Developers |
| zerovec | 0.11.9 | Unicode-3.0 | The ICU4X Project Developers |
| zerovec-derive | 0.11.7 | Unicode-3.0 | Manish Goregaokar |
| zlib-rs | 0.6.8 | Zlib | – |
| zmij | 1.0.23 | MIT | David Tolnay |
| zune-core | 0.4.12 | Apache-2.0 OR MIT OR Zlib | – |
| zune-core | 0.5.3 | Apache-2.0 OR MIT OR Zlib | – |
| zune-inflate | 0.2.54 | Apache-2.0 OR MIT OR Zlib | – |
| zune-jpeg | 0.4.21 | Apache-2.0 OR MIT OR Zlib | caleb |
| zune-jpeg | 0.5.15 | Apache-2.0 OR MIT OR Zlib | caleb |
| zvariant | 5.15.1 | MIT | Zeeshan Ali Khan |
| zvariant_derive | 5.15.1 | MIT | Zeeshan Ali Khan |
| zvariant_utils | 4.2.0 | MIT | Zeeshan Ali Khan, turbocooler |

</details>

### License texts

The common license texts (MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, MPL-2.0, Unicode-3.0,
BSL-1.0, CC0-1.0) are at <https://spdx.org/licenses/>. MIT-licensed crates require their
copyright notice to be kept: it is in each crate's `LICENSE-MIT` / `LICENSE` file, under the
names in the Authors column. MPL-2.0 crates (e.g. UniFFI's runtime) are unchanged; their source
is on crates.io.
