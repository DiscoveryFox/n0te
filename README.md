<p align="center">
  <img src="packaging/n0te.svg" width="88" alt="n0te logo">
</p>

<h1 align="center">n0te</h1>

<p align="center">
  Handwritten notes on the tablet, the same notebooks on the laptop.<br>
  In sync, offline, peer to peer. No account, no server.
</p>

<p align="center">
  <a href="https://github.com/DiscoveryFox/n0te/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/DiscoveryFox/n0te?sort=semver&label=release&color=D71921"></a>
  <a href="https://github.com/DiscoveryFox/n0te/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/DiscoveryFox/n0te/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="Android, iPad, Windows, Linux" src="https://img.shields.io/badge/Android%20%C2%B7%20iPad%20%C2%B7%20Windows%20%C2%B7%20Linux-111114">
</p>

> **Deutsch:** n0te ist eine Notiz-App: mit dem Stift auf dem Android-Tablet oder dem iPad schreiben, dieselben
> Notizbücher am Laptop (Windows, Linux) lesen, tippen, durchsuchen und exportieren, direkt
> synchronisiert, ohne Konto und ohne Server. n0te Laptop und n0te Tablet gibt es auf Deutsch
> und Englisch (folgt der Sprache von Windows), die Android-App ist auf Deutsch. Diese Seite ist auf Englisch; Downloads unter
> [Releases](https://github.com/DiscoveryFox/n0te/releases), Änderungen im [CHANGELOG](CHANGELOG.md).

![n0te Laptop: a lecture notebook with the outline as page pictures, a page with its side page](docs/screenshots/notebook.png)

n0te is built around one notebook per course. On an Android tablet you write by hand: lecture
notes, exercise sheets, lecture slides imported as PDF, graphs and formulas. On the laptop you
open the very same notebooks to type, search, export and present, and you can watch the tablet
live while it writes. Every device keeps a full copy and edits made offline merge when the
devices meet again (CRDTs). Devices talk directly to each other, end-to-end encrypted over
[iroh](https://iroh.computer); classmates join a single notebook through an invite link.

## Which app do I want?

| App | For | Status | Get it |
|---|---|---|---|
| **n0te for Android** | Android tablets with a pen (S Pen and similar): the writing app | In daily use | `n0te-<version>-android.apk` from [Releases](https://github.com/DiscoveryFox/n0te/releases) |
| **n0te Laptop** | Windows and Linux, keyboard and mouse: read, organise, type, PDFs, graphs, live with the tablet | Linux: in daily use · Windows: new (x64 and ARM64), sync still being ported | Windows: installer or zip, Linux: .deb, .rpm, AppImage or archive, from [Releases](https://github.com/DiscoveryFox/n0te/releases) |
| **n0te Tablet** | Windows pen and touch devices (Surface, Snapdragon laptops …): the Android app's tools on Windows | Preview: today it shows the n0te Laptop interface; pen input and the tablet tools are being built | Same Windows installer, tick "n0te Tablet" |
| **n0te for iPad** | iPads with an Apple Pencil (iPadOS 17 or newer): the writing app | New: n0te Tablet built for iPadOS; built and run in the simulator by CI, not yet tried on a real iPad | `n0te-<version>-ipad.ipa` from [Releases](https://github.com/DiscoveryFox/n0te/releases), see [Install › iPad](#ipad) |

## Features

Legend: ● available · ◐ partly / built but not yet tried on real hardware (see note) · ○ planned · – not available

| Area | Android | n0te Laptop · Linux | n0te Laptop · Windows | n0te Tablet · Windows (preview) | iPad (new) |
|---|:---:|:---:|:---:|:---:|:---:|
| [Ink and pens](#ink-and-pens) | ● | ◐ shows ink | ◐ shows ink | ◐ pens, marker, eraser, pressure, tilt, eraser end, palm, finger mode, ruler, Geodreieck, protractor, compass, filling areas by dragging a colour, writing magnifier, scribble to delete | ◐ the same tools with the Apple Pencil: pressure, tilt, 240 Hz, hover, palm rejection, double tap / squeeze switch to the eraser |
| [Shapes, arrows, lasso](#shapes-arrows-lasso) | ● | ◐ shows them | ◐ shows them | ◐ shapes, arrowheads, lasso and rectangle (move, scale, turn, copy), cut-outs, insert space | ◐ |
| [Pages and notebooks](#pages-and-notebooks) | ● | ● | ● | ● | ◐ |
| [PDF](#pdf) | ● | ● | ● | ● | ◐ import from Files, "Open in n0te", export to the share sheet |
| [Text and LaTeX](#text-and-latex) | ● handwriting → LaTeX on the device | ● | ◐ formulas built in (Typst) | ◐ formulas built in; handwriting → LaTeX on the device | ◐ text with the on-screen or a hardware keyboard; formulas set by Typst inside the app (no TeX needed) |
| [Graphs](#graphs) | ● | ● | ● | ● | ◐ |
| [Search](#search) | ● | ● | ● | ◐ reads handwriting with Windows' recognizer | ◐ reads handwriting with Apple's Vision, on the iPad |
| [Library](#library) | ● | ● | ● | ● | ◐ |
| [Designs](#designs) | ● | ● | ● | ● | ◐ |
| [Two notebooks side by side](#two-notebooks-side-by-side) | ● web pages beside, shared with guests | ● web pages beside (WebKitGTK) | ◐ web pages beside (WebView2) | ◐ web pages beside (WebView2) | ◐ web pages beside (WebKit) |
| [Sync and pairing](#sync-and-pairing) | ● | ● | ◐ | ◐ | ◐ sync runs inside the app (while it is open); pairing by QR code with the camera |
| [Live sessions](#live-sessions) | ● | ● | ◐ | ◐ | ◐ |
| [Guests](#guests) | ● | ● | ◐ | ◐ | ◐ invite links open n0te |
| [Version history](#version-history) | – (the laptop keeps it) | ● | ◐ | ◐ | ◐ |
| [Cloud and backups](#cloud-and-backups) | ◐ Google Drive, OneDrive | ◐ Google Drive, OneDrive, a folder | ◐ Google Drive, OneDrive, a folder (iCloud for Windows) | ◐ | ◐ Google Drive, OneDrive, iCloud Drive |
| [Test mode](#test-mode) | ● | ● | ● | ● | ◐ |

n0te looks the same everywhere: n0te Laptop and n0te Tablet use the Android app's controls,
icons, menus and dialogs (one floating bar of tools, the page chips at the bottom right, the
outline as a panel). n0te Laptop draws no ink by design: handwriting is the tablet's job. n0te
Tablet (for tablets and for laptops with a pen or touch screen) is n0te Laptop plus the
tablet's tools: the Windows pen (pressure, tilt, eraser end,
barrel button, hover, palm rejection), the tablet's pen types and palettes, eraser, lasso, shapes
and arrowheads (the same recognizers as the Android app, ported to the shared core), insert space,
ruler, Geodreieck, protractor, compass, filling areas by dragging a colour, writing magnifier, scribble to delete, the "+" at the page edges, boards on their own,
laser, text tool, finger mode and handwriting search. The Windows builds are new: they are built on GitHub
Actions and have not been tried on real Windows pen devices yet, so expect rough edges and
please report what you find.

**n0te for iPad** is n0te Tablet built for iPadOS (the same Rust app, drawn with Metal): the
Apple Pencil goes straight to the ink (force, tilt, every 240 Hz sample, hover on iPads that
have it, palm rejection), its double tap or squeeze switches tools as set in the iPad's Apple
Pencil settings, fingers tap, hold (the menus Android opens on a long press), pan and pinch.
The sync service runs inside the app, as iPadOS lets no app run a service of its own, so the
iPad syncs while n0te is open. PDFs and notebooks come from Files ("Aus Dateien …", or "Open
in n0te" anywhere), exports go to the share sheet and to "n0te" in Files, invite links open
n0te, the camera scans pairing and invite codes, handwriting search reads with Apple's Vision
on the device, and LaTeX formulas are set by [Typst](https://typst.app) inside the app (via
MiTeX), with no TeX installation. It is built and run in the iPad simulator by CI on every push, but has
not been tried on a real iPad yet.

The pictures below are n0te Laptop on Linux, taken headless from demo notebooks
(`scripts/screenshots.sh`); the handwriting in them is generated, so it is not meant to be read.

### Ink and pens

![Pens of the tablet as n0te Laptop shows them: fountain pen, ballpoint in two colours, marker, a pencil sketch with hatching, the pen colours](docs/screenshots/ink.png)

Fountain pen, ballpoint, pencil (with grain), brush and marker, in your colours and widths; ink
appears under the pen with low latency, and the hand can rest on the screen while writing.
*Example:* hold the width button and a slider appears; hold a colour for a picker with
pipette and palettes; the pen's buttons and eraser end erase, mark, select or point, as you set
them; scribbling over a word deletes it (colouring in and hatching stay ink). Favourites of every
tool (pens, eraser, lasso, laser, fill …) sit in the tool bar, six at a time, swiped through; lines
can be solid, dashed, dotted or dash-dot. The bar is yours ("Leiste anpassen"): hide any button,
drag them into any order, choose how many colours and widths show, one bar or two. The laser
pointer leaves a glowing trail for presenting, in the colour, size and trail you pick (on n0te
Laptop hold L and the mouse points). Next to the ruler there are a Geodreieck, a
protractor and a compass, true to size (tap one to type its angle): they move with one finger, turn with two and grow or
shrink with a pinch or their grip, and the pen follows their edges; the compass draws arcs and circles round its needle. Drag a colour out of the
tool bar into a closed area and it fills it (see-through, or hatched). The writing magnifier (Schreiblupe) lets you write large in a
strip at the bottom while its frame moves along the page. *(Picture: n0te Laptop showing what the tablet wrote.)*

### Shapes, arrows, lasso

*Example:* draw a rough rectangle and hold the pen still at the end: it snaps into a clean
rectangle (or a straight line in 15° steps, a triangle, a circle, an arc); keep holding and drag
to resize it. Draw a line and then a small V at its end: it becomes a clean arrowhead, still in
your hand's style. Circle strokes with the lasso to move, scale, recolour, dash, give lines
arrowheads, put slanted handwriting level, turn handwriting into text (tablet), copy them into
another notebook or send them to the laptop's clipboard. Pen down and drag down or sideways to
insert space.

![n0te Tablet on a page: a rough rectangle and circle held still became clean shapes, a wobbly line became straight with an arrowhead drawn as a V, and the lasso holds a word](docs/screenshots/tablet.png)

*(Picture: n0te Tablet, headless with the mouse as the pen; the same recognizers as on the
Android tablet.)*

### Pages and notebooks

![The whole notebook from afar in n0te Laptop: groups of pages in the outline, side pages next to their page](docs/screenshots/overview.png)

A notebook is a column of pages with nested, foldable groups ("Lectures › Week 3") and side pages
left and right of any page, plus infinite boards. Paper: blank, lines, squares (any size), dots,
Cornell; formats A3 to A6, Letter, square, 16:9 slide or your own size up to 5 m a side, portrait
or landscape. Even a 2 × 2 m page full of ink stays smooth: only what is in view is drawn.
*Example:* hold the `+` at the right edge of a page to add a side page there (or below it for the
next page); fold a group by its title; the outline shows page pictures and bookmarks and picks
several pages to turn, move or delete together; on the laptop Page Down pages through and Ctrl+R
turns a page with everything on it (PDF pages too, also in the export). A board turns into
ordinary pages, in a grid or as one large page. **Slide mode** (zoom menu) shows one page at a
time with next/back, and "Präsentieren" goes full screen with pen and laser: the slide fits,
fills the width or height, fills the screen or stretches to it, and the controls never cover it.

### PDF

![Lecture slides imported as PDF: ink from the tablet on the slide, a text box and the notes column typed on the laptop](docs/screenshots/pdf.png)

Import lecture slides, write on them on the tablet, add blank pages between or beside slides and
export everything, the current page or picked pages (any page or side page on its own). Links in
a PDF work (to its other pages or the web), and its table of contents becomes groups. The ink is exported as vectors in its own
PDF layer ("n0te ink"), so it can be hidden in a PDF viewer. *Example:* drop a PDF into the laptop
window (or Ctrl+O) and say where it goes ("Wohin?": a new notebook in a folder, or after the
page in view); circle a term on the tablet; type a note next to the slide with Ctrl+M (the
notes column); Ctrl+E exports.

### Text and LaTeX

![A text page in n0te Laptop: headings, a Rust code block, lists, a checkbox and LaTeX formulas](docs/screenshots/textpage.png)

Text boxes anywhere on a page and whole text pages: headings, lists, checkboxes, quotes, code
blocks with highlighting, and LaTeX. *Example:* type `$\frac{f(b)-f(a)}{b-a}$` for a formula in the
line, `$$` on its own line for a centred one; `#`, `-`, `1.`, `[ ]` and ` ``` ` start headings,
lists, checkboxes and code; web addresses and `[text](https://…)` become links (a tap opens them). On the laptop a double click on a page makes a text box, Ctrl+N a text
page. Every app sets formulas itself: the tablet and the iPad on the device, n0te Laptop and n0te
Tablet with a built-in engine (Typst; Settings › Text & Formeln › "Installiertes LaTeX" uses TeX
Live or MiKTeX instead). Handwritten formulas become LaTeX on the device: the formula reader
(Pix2Text-MFR, loaded once with one tap in Settings › Text & Formeln, about 120 MB, then offline
and without an account) reads what the lasso holds; the result can be edited, put below or in
place of the handwriting, or copied. A tablet without the reader asks the paired laptop.

### Graphs

![A construction on squared paper below a handwritten task: a parabola, a line with a slider for its slope, the intersections A and B](docs/screenshots/graph-page.png)

Coordinate systems on the page that stay editable, built like in GeoGebra: functions, points,
lines, circles, polygons, sliders, intersections, roots, extrema, tangents, integrals, with the
GeoGebra commands in German or English. On squared paper they snap to the squares, and they stay
ink: the same on every device and in the PDF. *Example:* type `f(x) = 0.5x^2 - 2` and
`g(x) = m x + 1`: `m` becomes a slider; `Schneide(f, g)` (or `Intersect(f, g)`) marks both
intersections as A and B, which follow when you move the slider. On the tablet an interactive
graph also works right on the page: drag its points and sliders, pull an axis along itself to
stretch it or across to move it, or grab where the axes cross to move the whole picture.

<details>
<summary>Its editor: algebra view, slider, input line with the commands</summary>

![The graph editor in n0te Laptop: algebra view with the slider m and the intersection points, input line, graph settings](docs/screenshots/graph.png)

</details>

### Search

![Ctrl+F in n0te Laptop: hits in handwriting, headings and typed text, the hit on the page lit up](docs/screenshots/search.png)

The tablet reads your handwriting on the device (Google ML Kit, offline after a one-time download
of about 20 MB), so search finds handwriting, typed text, headings and the text of PDFs, also with
small reading mistakes and without caring about case or umlauts. *Example:* Ctrl+F `Grenzwert`
lists the handwritten heading "Folgen und Grenzwerte" and the handwritten lines that mention it
("Eine Folge konvergiert gegen ihren Grenzwert a"), page by page; a click jumps there and lights
the spot up. Lasso a handwritten line and mark it as a heading: it shows up in the outline. The
library's search field searches the content of every notebook too (handwriting, text, PDF text);
scanned PDF pages without a text layer are read once with text recognition on the device.

### Library

![The library's start page: recently opened notebooks with covers, pinned notebooks, folders and tags in the sidebar](docs/screenshots/library.png)

Folders inside folders, coloured tags, pinned notebooks, covers, search and sorting, a start page
with what you opened last. *Example:* drag a notebook onto "Uni › WS26" in the sidebar to file it;
select several to tag or move them at once; "+ Ordner" makes a folder at once and lets you type
its name in place.

### Designs

![The library in the Christmas design: fairy lights along the top, snow behind the notebooks](docs/screenshots/christmas.png)

Fourteen designs, each with its own colours, shapes and fonts, the same on the tablet and on the
laptop:

- **Classic:** Nothing, Light, OLED, Ocean, Forest and Sepia.
- **Special:** Christmas (snowfall and fairy lights), Blueprint (a drafting grid), Chalkboard,
  Starry night (twinkling stars), Cherry blossom (falling petals), Autumn (falling leaves),
  Terminal (scanlines) and High contrast.

You can also **make your own design with an AI:**

1. Copy n0te's instructions (Settings › Design).
2. Paste them into ChatGPT, Claude or Gemini together with your idea.
3. Paste the answer back into n0te.

![The design picker: classic and special designs, and an AI-written "Tea house" design waiting to be applied](docs/screenshots/designs.png)

n0te checks the design and shows a preview. If something doesn't fit, it lists what the AI should
fix. A design file imports the same way on Android, Windows and Linux. The format and the rules
are in [docs/styles.md](docs/styles.md). Decorations only move behind the library, never while you
write, and can be switched off.

### Two notebooks side by side

![n0te Laptop with the lecture notebook on the left and the slides with notes on the right](docs/screenshots/split.png)

*Example:* `⧉` opens another notebook beside the current one, or the same notebook a second time
at another page (edits show in both at once, with one undo); drag a page out of the outline to the
edge to open it beside; the divider rests wherever you let it go, ⇄ swaps the sides. Links in a
PDF open beside; a web link opens the page in n0te's own browser beside the notebook, on the
tablet, n0te Laptop and n0te Tablet alike (back, forward, open in your browser), and a
screenshot, a cut-out or the link of the page goes straight into your notes. "Mit Gästen teilen"
shows the page live to the notebook's guests; those who may write can tap, scroll and type in it.

### Sync and pairing

![The devices in n0te Laptop's settings: the paired tablet and a QR code to pair another device](docs/screenshots/pairing.png)

Pair once with a QR code, then notebooks, PDFs and images sync whenever both devices are online,
directly in the same network or through encrypted relays, and merge if both were edited offline.
On the laptop the small `n0te-sync` service keeps the library current even while the app is
closed. A device with a camera scans the QR code itself ("Mit der Kamera scannen", also on a
laptop's webcam). See [Pairing quickstart](#pairing-quickstart).

### Live sessions

![A live session in n0te Laptop: the tablet's view as a red frame, its laser pointer and a stroke being written](docs/screenshots/live.png)

*Example:* on the laptop, click the tablet chip at the bottom right of a notebook and **Live
starten**: the tablet opens the same notebook; the laptop shows where
the tablet looks, its laser pointer and every stroke while it is being written. Either side can
follow the other, so the laptop on a projector shows what you write on the tablet. Guests see the
laser pointer too and can point themselves, each in their own colour.

### Guests

![Sharing in n0te Laptop: who is here, a guest waiting at the door, a read-only invite with PIN and QR code](docs/screenshots/share.png)

Share one notebook, read-only or read and write, without any server: an invite link (a web link
that opens n0te, clickable in any chat; the invite itself stays behind the `#`, which no server
sees) or its QR code. *Example:* send a classmate a read-only link with a PIN; let them in when they
knock; see where they look, bring them to your page, follow one of them, make them follow you
("Folgt mir": they can't end it, a guest can never lead you), switch them to read and write, or
remove a single guest. Links can expire after a day, a week, a month or never.

### Cloud and backups

![Cloud & Backup in n0te Laptop's settings: a connected cloud with sync, daily backups kept a year, the recovery code to save](docs/screenshots/cloud.png)

Optional, next to the direct sync: your own Google Drive, OneDrive or iCloud Drive (on the iPad;
on a computer any folder another program syncs, such as iCloud for Windows, Nextcloud or a USB
stick) as a mailbox between your devices and a place for backups; n0te runs no server. With
end-to-end protection switched on (off by default; switching it on asks first and makes a
recovery code), everything is encrypted before it leaves the device and the provider sees only
random data. Sign in once on one device; paired devices get the account over the direct, encrypted
connection. Per account: sync through it or not, back up hourly, every 6 hours, daily or weekly,
keep backups 4 weeks, a year, 3 years or all, upload PDFs and pictures too, a backup before every
update. *Example:* the tablet is lost: on the new one, connect the same cloud (with protection
on, type the recovery code shown when you switched it on), and "Alles wiederherstellen" brings every notebook back. A freshly installed Android app offers it at its first start and also brings back settings, paired devices, shares, friends, trash and videos. Or an
update broke a notebook: open Backups, pick yesterday and "Auf diesen Stand setzen": the notebook
goes back on every device. Google Drive and OneDrive need n0te's app registration in the build
(maintainers: [docs/cloud.md](docs/cloud.md)); folders and iCloud Drive work without.

### Test mode

For a problem that only happens on one person's device: Settings › Diagnose › **Testmodus**
(for 15 minutes to 2 hours, or until switched off; a chip shows it on every screen). While it is on, n0te records every tap and pen contact, every button, sync and cloud events and
about one picture of the screen per second; "Protokoll teilen" packs it into one zip (open
`index.html` in it: the pictures and the events on one timeline, like a screen recording) and
opens the share sheet for WhatsApp or mail (on a computer: a zip in Downloads). It contains
pictures of your notes, so send it only to someone you want to show them to.

### Version history

![The version history of a notebook in n0te Laptop: checkpoints thinned out over time, each with "restore as copy"](docs/screenshots/history.png)

The laptop's sync service keeps checkpoints of every notebook: everything from the last hour,
hourly for a day, daily for a month, weekly after that, each one verified. *Example:* Ctrl+H in a
notebook lists them; "restore as copy" brings back an old state as a new notebook next to the
current one.

## Install

### Windows

1. From the [latest release](https://github.com/DiscoveryFox/n0te/releases/latest) download
   `n0te-<version>-windows-x64-setup.exe` (Intel and AMD PCs) or
   `n0te-<version>-windows-arm64-setup.exe` (Snapdragon and other ARM PCs).
2. Run it. It needs no administrator rights and installs for your user into
   `%LOCALAPPDATA%\Programs\n0te`. Pick n0te Laptop, n0te Tablet or both.
3. The programs are not code-signed yet, so SmartScreen may say "Windows protected your PC"
   (unknown publisher): click **More info → Run anyway**. Compare the file with `SHA256SUMS.txt`
   from the release if you like (`Get-FileHash <file>` in PowerShell).

The installer adds Start menu entries, opens `.n0te` files with n0te Laptop, registers `n0te://`
invite links for n0te Tablet (or n0te Laptop; a click on a link opens the join dialog with it)
and starts n0te-sync at sign-in, which keeps your notebooks in sync even with the apps closed.
Uninstall it under Settings → Apps; your notebooks in
`%APPDATA%\n0te` stay.

**Portable:** `n0te-<version>-windows-<arch>-portable.zip` has the same programs. Unpack and run
`n0te-laptop.exe` or `n0te-tablet.exe`; nothing is registered and nothing starts by itself.

### Android

1. Download `n0te-<version>-android.apk` from a release that has one (releases carry the APK
   once release signing is set up).
2. Open it on the tablet and allow your browser or file manager to install apps.

Needs Android 10 or newer on an arm64 device. For updates enter `DiscoveryFox/n0te` under
Einstellungen → Updates: n0te then finds new releases, downloads them in the background and asks
before installing.

### iPad

n0te isn't in the App Store. A release's `n0te-<version>-ipad.ipa` installs with a free Apple
ID through one of these (each signs the app for your iPad while installing):

- [AltStore](https://altstore.io) or [SideStore](https://sidestore.io): add the .ipa in the app
  (My Apps → +). With a free Apple ID the app has to be refreshed every 7 days, which they do in
  the background.
- [Sideloadly](https://sideloadly.io) on a Mac or Windows PC with the iPad on a cable.

With a paid Apple developer account sign it yourself (or let the release workflow do it, see
`.github/workflows/release.yml`) and install it with Apple Configurator or
`xcrun devicectl device install app`. Needs iPadOS 17 or newer and an iPad (it is laid out for
tablets). n0te looks for new releases (Einstellungen → Updates) and shows a button to the
release page; install the new .ipa the same way (AltStore and SideStore keep your notebooks).

The notebooks live inside the app; exports and PDFs to import are in Files under **On My iPad →
n0te**. iPadOS asks once for the camera (scanning codes) and for the local network (direct
connections to your other devices).

### Linux

From [Releases](https://github.com/DiscoveryFox/n0te/releases), whichever suits the system (all
x86-64, built on Ubuntu 22.04: glibc 2.35 or newer, e.g. Ubuntu 22.04+, Debian 12+, Fedora 36+,
openSUSE Tumbleweed / Leap 16):

```sh
sudo apt install ./n0te-<version>-linux-amd64.deb        # Ubuntu, Debian, Mint …
sudo zypper install ./n0te-<version>-linux-x86_64.rpm    # openSUSE (Fedora: sudo dnf install …)
systemctl --user enable --now n0te-sync                  # then: sync with the tablet, at every login
```

Without installing: `n0te-<version>-linux-x86_64.AppImage` (make it executable and start it;
`./n0te-….AppImage sync` runs n0te-sync). Or the archive `n0te-<version>-linux-x64.tar.gz`,
which installs into `~/.local` without root:

```sh
tar xzf n0te-<version>-linux-x64.tar.gz && cd n0te-<version>-linux-x64
./install.sh --enable    # n0te and n0te-sync into ~/.local, n0te-sync started now and at login
```

Updating the archive install is the same with `./install.sh` (it restarts n0te-sync if it runs).
The browser pane uses the system's WebKitGTK (`webkit2gtk-4.1`, recommended by the packages) if
it is installed. To build it yourself instead: [Build from source](#build-from-source).

The library lives in `~/.local/share/n0te`.

## Pairing quickstart

1. On the laptop, make sure n0te-sync runs (Linux: `systemctl --user enable --now n0te-sync`).
2. In n0te Laptop open Einstellungen (the gear, or Ctrl+,) → Tablet → **Tablet koppeln**:
   a QR code and a text code appear, valid for 15 minutes and for one device.
3. On the tablet: n0te → Einstellungen → Laptop → **QR scannen** (or paste the code).
4. Done. Notebooks now flow both ways whenever both devices are online. In a notebook on the
   laptop, the tablet chip (bottom right) → **Live starten** opens it on the tablet; the share
   button in the bar → **Gäste …** creates guest links.

Sync on Windows follows once n0te-sync is ported (in progress).

## Releases

[![Latest release](https://img.shields.io/github/v/release/DiscoveryFox/n0te?sort=semver&label=latest%20release&color=D71921)](https://github.com/DiscoveryFox/n0te/releases/latest)

All downloads are on the [releases page](https://github.com/DiscoveryFox/n0te/releases). One
version number covers the Android app, n0te Laptop, n0te Tablet and n0te-sync; every release lists
its changes (from [CHANGELOG.md](CHANGELOG.md)) and has these files:

| File | What |
|---|---|
| `n0te-<version>-windows-x64-setup.exe` | Windows installer, Intel/AMD |
| `n0te-<version>-windows-arm64-setup.exe` | Windows installer, ARM (Snapdragon) |
| `n0te-<version>-windows-<arch>-portable.zip` | The same programs without installing |
| `n0te-<version>-linux-amd64.deb` | n0te and n0te-sync for Ubuntu, Debian … (see [Install › Linux](#linux)) |
| `n0te-<version>-linux-x86_64.rpm` | The same for openSUSE, Fedora … |
| `n0te-<version>-linux-x86_64.AppImage` | n0te for any Linux, without installing |
| `n0te-<version>-linux-x64.tar.gz` | n0te and n0te-sync with `install.sh` (into `~/.local`, no root) |
| `n0te-<version>-android.apk` | The Android app (when release signing is set up) |
| `n0te-<version>-ipad.ipa` | The iPad app (see [Install › iPad](#ipad)) |
| `SHA256SUMS.txt` | Checksums of all files |

| Version | Date | Highlights |
|---|---|---|
| [1.0.0-alpha.4](https://github.com/DiscoveryFox/n0te/releases/tag/v1.0.0-alpha.4) | 2026-12-30 | Fourth preview of 1.0 (pre-release): friends inside the notebook (small messages, answers on notes, signs), a tidy library in portrait, older states of a device in the cloud |
| [1.0.0-alpha.3](https://github.com/DiscoveryFox/n0te/releases/tag/v1.0.0-alpha.3) | 2026-12-29 | Third preview of 1.0 (pre-release): cloud backups hold everything of the Android app (settings, paired devices, shares, friends, trash, videos), a fresh install offers to load it all |
| [1.0.0-alpha.2](https://github.com/DiscoveryFox/n0te/releases/tag/v1.0.0-alpha.2) | 2026-12-23 | Second preview of 1.0 (pre-release): a new notebook's folder is chosen in columns |
| [1.0.0-alpha.1](https://github.com/DiscoveryFox/n0te/releases/tag/v1.0.0-alpha.1) | 2026-12-23 | A preview of 1.0 (pre-release): your own bars, designs for the whole app, new settings, your devices working together, friends |
| [0.53.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.53.0) | 2026-12-17 | A "Daneben öffnen" window for the split screen; every menu small and calm (one width, short rows, smaller menus in place, switches); Präsentieren has its own button |
| [0.50.1](https://github.com/DiscoveryFox/n0te/releases/tag/v0.50.1) | 2026-12-15 | Typing an address, the field grows over the whole browser bar |
| [0.52.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.52.0) | 2026-12-16 | Video downloads in the background (small menu, download ring, notifications), sound in the mini player, a choice of the videos on pages with several |
| [0.51.1](https://github.com/DiscoveryFox/n0te/releases/tag/v0.51.1) | 2026-12-16 | Small menus in the browser and the video player: icons on top, short rows, "Diese Seite ›"; the mini player closes with ✕ in its corner; Einstellungen › Browser in groups |
| [0.51.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.51.0) | 2026-12-16 | Video notes and downloads, sources and quotes, reader view, read aloud, look up, blocker, quick access, notebook tabs, uploads from n0te, rename the laptop |
| [0.50.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.50.0) | 2026-12-15 | Browser from "+" with an address bar, bookmarks, history, find and zoom; live web pages in the notebook; the whole page or a PDF into the notebook; marking web pages with the pen (guests too); Einstellungen › Browser |
| [0.49.1](https://github.com/DiscoveryFox/n0te/releases/tag/v0.49.1) | 2026-12-15 | Picking pages to export shows them as pictures, with a preview of the PDF |
| [0.49.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.49.0) | 2026-12-15 | Guests counted only with the notebook open, "Geteilt mit mir" and invites for one person, a shared browser that keeps up (guests type, tabs), own pen and highlighter inks with a new colour menu, turned pictures in one piece, PDF import anywhere, export preview, up to four panes, "Senden" to any device's clipboard |
| [0.48.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.48.0) | 2026-12-08 | A bar you arrange yourself, presenting as large as the screen allows (fit, width, height, fill, stretch), the laser your way, following in the guests menu, the Geodreieck at a typed angle, web pages beside the notebook on every device and shared live with guests |
| [0.47.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.47.0) | 2026-12-08 | Pages and selections turn, slide mode, the library searches every page, handwriting → LaTeX on the device, built-in formulas on Windows, pictures, undo for page edits, n0te Tablet at home on Windows 2-in-1s |
| [0.46.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.46.0) | 2026-12-03 | Your own cloud: sync and backups in Google Drive, OneDrive or iCloud Drive; a test mode to share |
| [0.45.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.45.0) | 2026-12-03 | n0te for iPad: the tablet app on iPadOS with the Apple Pencil, sync, Files and Typst formulas; fingers tap and hold everything on touch screens |
| [0.44.1](https://github.com/DiscoveryFox/n0te/releases/tag/v0.44.1) | 2026-12-01 | Fewer hitches on weak graphics: new ink spread over frames, typed text smooth while zooming; the first formula on the tablet no longer freezes the page |
| [0.44.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.44.0) | 2026-12-01 | Smoother everywhere, also on slow machines: page pictures drawn once, pages read ahead, fewer graphics passes, no redraws while the pen hovers or rests |
| [0.43.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.43.0) | 2026-12-01 | Invite links clickable in every chat; links in notes; handwriting → text; arrowheads and levelling for a selection; arcs |
| [0.42.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.42.0) | 2026-12-01 | The web page beside a notebook is a small browser: it slides in, its own bar, screenshots and cut-outs straight into the notes, sharing |
| [0.41.0](CHANGELOG.md#0410---2026-12-01) (released with 0.42.0) | 2026-12-01 | Web links in PDFs open the page in n0te's split screen beside the notebook; the line menu ticks at once |
| [0.40.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.40.0) | 2026-12-01 | Links in PDFs open beside in the split; the pen's side button is yours to set; a page map when exporting; live sharing with Windows guests shows writing as it happens; invite links open the running n0te |
| [0.39.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.39.0) | 2026-11-30 | A calmer tool bar: drag a colour into an area to fill it (no bucket tool), nothing moves in the bar |
| [0.38.0](CHANGELOG.md#0380---2026-11-30) (released with 0.39.0) | 2026-11-30 | n0te Laptop and n0te Tablet look like the Android app (library, settings, the notebook's bar, chips, menus and dialogs); the Windows installer explains n0te Tablet for pen laptops |
| [0.37.1](CHANGELOG.md#0371---2026-11-30) (released with 0.39.0) | 2026-11-30 | Pasted cut-outs reach guests connected through the laptop; pasting onto writing works; move a graph on the page by its axes |
| [0.37.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.37.0) | 2026-11-27 | Geodreieck, protractor and compass, true to size; a paint bucket that fills or hatches a closed area |
| [0.36.0](CHANGELOG.md#0360---2026-11-26) (released with 0.37.0) | 2026-11-26 | Scribbling out that looks at what is underneath (colouring in stays ink); a new laser pointer guests see and use too; links in PDFs work and their table of contents becomes groups; favourite pens; dashed and dotted lines |
| [0.35.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.35.0) | 2026-11-26 | Your own designs written with an AI; eight new designs incl. Christmas with snowfall; crash reports; a big bug hunt (data safety, crashes, Windows) with a real test suite; much faster library and long notebooks |
| [0.34.1](https://github.com/DiscoveryFox/n0te/releases/tag/v0.34.1) | 2026-11-26 | Guests of several notebooks stay connected; dialogs with long notes scroll |
| [0.34.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.34.0) | 2026-11-25 | Export single pages and side pages; huge pages stay smooth; n0te Tablet gets the ruler, insert space, writing magnifier, scribble to delete, "+" and boards; pairing with the webcam |
| [0.33.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.33.0) | 2026-11-25 | Graphs with domains, axes stretched separately, implicit/parametric/polar curves, fractions; open PDFs with n0te; fast big selections |
| [0.32.1](https://github.com/DiscoveryFox/n0te/releases/tag/v0.32.1) | 2026-11-24 | Automatic updates from this repo (Windows and Android) |
| [0.32.0](https://github.com/DiscoveryFox/n0te/releases/tag/v0.32.0) | 2026-11-24 | First public release: the Android app, n0te Laptop for Windows and Linux, n0te Tablet for Windows as a preview; insert space sideways on the tablet |

Versions before 0.32.0 were private builds of the Android app; their history is in the
[CHANGELOG](CHANGELOG.md#history-before-the-public-release).

## Build from source

```sh
git clone https://github.com/DiscoveryFox/n0te && cd n0te
scripts/fetch-pdfium.sh linux-x64          # pinned, hash-checked pdfium
cargo build --release -p n0te-desktop -p n0te-sync
cargo test --workspace
```

Needs Rust (rustup, stable) and on Linux the Wayland and xkbcommon headers; the browser pane
uses the system's WebKitGTK at run time (`webkit2gtk-4.1`, Debian `libwebkit2gtk-4.1-0`; without
it the pane offers "Im Browser öffnen"). The Android app
builds with `cd android && gradle assembleRelease` (Android SDK 35, NDK 27.2, Gradle 9.9, the
`aarch64-linux-android` Rust target). The iPad app builds on a Mac with Xcode:
`scripts/build-ios.sh` (an .ipa in `dist/`) or `scripts/build-ios.sh sim` for the simulator
(`rustup target add aarch64-apple-ios aarch64-apple-ios-sim`); on Linux
`scripts/ioscheck.sh` type-checks the iPad build. Windows builds, the installer, screenshots and
releases: [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

## License

Copyright © 2026 DiscoveryFox. **All rights reserved.** n0te is not open source: the code is
public to read, and the official release builds may be installed and used; see [LICENSE](LICENSE).
Third-party components keep their own licenses, listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
