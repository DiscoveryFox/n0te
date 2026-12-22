#!/usr/bin/env python3
"""Writes THIRD_PARTY_NOTICES.md: what n0te ships that others made, and under which licenses.

    scripts/third-party-notices.py > THIRD_PARTY_NOTICES.md

The Rust part comes from `cargo metadata`: every crate that ends up in a shipped program
(n0te Laptop and n0te Tablet = n0te-desktop, also as the iPad app; n0te-sync; the Android
library n0te-ffi) for the shipped targets, normal dependencies only (build tools and test crates are not shipped).
Fonts, pdfium and the Android libraries are listed by hand below; keep them current when a
dependency changes (android/build.gradle.kts, crates/desktop/fonts, scripts/fetch-pdfium.sh).
"""

import collections
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SHIPPED = ["n0te-desktop", "n0te-sync", "n0te-ffi"]
TARGETS = ["x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc", "x86_64-unknown-linux-gnu", "aarch64-linux-android", "aarch64-apple-ios"]

HEAD = """# Third-party notices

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

{crate_count} crates from [crates.io](https://crates.io) are compiled into n0te Laptop,
n0te Tablet, n0te-sync and the Android app's native library. Each crate's license file and
copyright notice are in its source package on crates.io (and in `~/.cargo/registry` after a
build). Licenses, by how many crates use them:

| License (SPDX) | Crates |
|---|---|
{license_counts}

<details>
<summary>All crates with version and license</summary>

| Crate | Version | License | Authors |
|---|---|---|---|
{crate_rows}

</details>

### License texts

The common license texts (MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, MPL-2.0, Unicode-3.0,
BSL-1.0, CC0-1.0) are at <https://spdx.org/licenses/>. MIT-licensed crates require their
copyright notice to be kept: it is in each crate's `LICENSE-MIT` / `LICENSE` file, under the
names in the Authors column. MPL-2.0 crates (e.g. UniFFI's runtime) are unchanged; their source
is on crates.io.
"""


def cargo_metadata():
    cargo = os.environ.get("CARGO") or os.path.expanduser("~/.cargo/bin/cargo")
    if not os.path.exists(cargo):
        cargo = "cargo"
    # The iPad build turns on typst-math (formulas set by Typst inside the app).
    args = [cargo, "metadata", "--format-version", "1", "--locked", "--manifest-path", os.path.join(ROOT, "Cargo.toml"), "--features", "n0te-desktop/typst-math"]
    for t in TARGETS:
        args += ["--filter-platform", t]
    return json.loads(subprocess.check_output(args, cwd=ROOT))


def shipped_crates(meta):
    pkgs = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    by_name = {p["name"]: p["id"] for p in meta["packages"] if p["source"] is None}
    todo = [by_name[n] for n in SHIPPED]
    seen = set()
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        for d in nodes[i]["deps"]:
            if any(k["kind"] is None for k in d["dep_kinds"]):
                todo.append(d["pkg"])
    # Crates from crates.io, and the ones kept patched under third_party/ (still theirs).
    def third(p):
        return p["source"] is not None or "/third_party/" in p["manifest_path"].replace(os.sep, "/")
    return sorted((pkgs[i] for i in seen if third(pkgs[i])), key=lambda p: (p["name"], p["version"]))


def spdx(expr):
    """One spelling per license expression: "A / B" and "B OR A" both become "A OR B"."""
    e = " ".join((expr or "see crate").replace("/", " OR ").split())
    if "(" not in e and " AND " not in e and " WITH " not in e:
        e = " OR ".join(sorted(e.split(" OR ")))
    return e


def cell(s):
    return (s or "").replace("|", "\\|").replace("\n", " ").strip()


def main():
    meta = cargo_metadata()
    crates = shipped_crates(meta)
    counts = collections.Counter(spdx(p.get("license")) for p in crates)
    rows = []
    for p in crates:
        authors = ", ".join(a.split("<")[0].strip() for a in p.get("authors") or [])
        rows.append(f"| {cell(p['name'])} | {p['version']} | {cell(spdx(p.get('license')))} | {cell(authors) or '–'} |")
    fonts = []
    fdir = os.path.join(ROOT, "crates/desktop/fonts")
    for f in sorted(os.listdir(fdir)):
        if f.endswith("-OFL.txt"):
            first = open(os.path.join(fdir, f), encoding="utf-8").readline().strip()
            fonts.append(f"| {f[: -len('-OFL.txt')]} | {cell(first)} |")
    version = "chromium/8165"
    vfile = os.path.join(ROOT, "scripts/fetch-pdfium.sh")
    for line in open(vfile, encoding="utf-8"):
        if line.startswith("PDFIUM_TAG="):
            version = line.split('"')[1]
    sys.stdout.write(
        HEAD.replace("{fonts}", "\n".join(fonts))
        .replace("{pdfium_version}", f"({version})")
        .replace("{crate_count}", str(len(crates)))
        .replace("{license_counts}", "\n".join(f"| {cell(k)} | {v} |" for k, v in counts.most_common()))
        .replace("{crate_rows}", "\n".join(rows))
    )


if __name__ == "__main__":
    main()
