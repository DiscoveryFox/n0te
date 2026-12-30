# Changelog

What changed in n0te. One version number covers the whole suite: the Android tablet app,
n0te Laptop, n0te Tablet and n0te-sync. Each `## [version]` section below becomes the notes of
that GitHub release, so it lists only what changed in that version (what n0te can do overall:
[README](README.md)). The Android app shows its changes in German too (Einstellungen →
Neuigkeiten).

## [1.0.0-alpha.4] - 2026-12-30

The fourth preview of n0te 1.0. It is a pre-release and may have faults, so make a backup before
you try it.

### Friends inside the notebook

- A small button in the notebook shows who wrote. A new message appears as a small card that can be
  answered on the spot, with a few quick answers; nothing appears while you present.
- Notes friends stick on your pages show how many answers they have, and can be answered there.
  Android also shows a question a friend asks about a page as a card.
- Short signs under a message (thumb, heart, tick, question mark, smile). An older n0te doesn't show
  them.
- The chat: a line above what is new, the day, a tap on a quoted message leads to it, a button to the
  end with the number of new messages.
- Fixed (Android): the names of group members who are not your friends were invisible.

### Library

- Upright and in narrow windows nothing is squeezed or cut off any more: the folders are behind the
  menu button (with the number of unread messages), the buttons and the search have lines of their own.
- Android: "back" undoes one step at a time (selection, search, folder) before it leaves the app.

### Cloud and backup

- Beside the newest state of a device a few older ones stay in the cloud (at most 500 MB more). When
  you set up a device again you can choose one. In a full cloud the older ones make room.
- Notebooks from the cloud keep the date they were changed.
- Corrected: n0te called cloud data end-to-end encrypted. That is true only with a recovery code;
  without one, whoever has access to your cloud account can read it, the provider too. n0te now says
  so and offers the code once after you connect a cloud.
- A long file that was interrupted while loading goes on where it stopped.

## [1.0.0-alpha.3] - 2026-12-29

The third preview of n0te 1.0. It is a pre-release and may have faults. Before you reset a tablet,
install this version on it first and let it save: older versions keep no settings in the cloud.

### Backup and first start (Android)

- Cloud backups now hold the app's settings too: pens and favourites, bars, your own designs,
  bookmarks and everything in the settings.
- And everything else of the device: paired devices, invitations, notebooks others share with you,
  friends and messages, the trash, videos, marks on web pages, the browser's history and downloads.
  It is saved about once an hour and with "Jetzt sichern".
- A freshly installed n0te asks first whether to sign in to Google Drive or OneDrive, and loads
  your notebooks, your settings and the rest. The tablet then goes on as the old one: nothing has to
  be paired or shared again. Use that only for a device you reset or no longer use. Interrupted,
  it goes on at the next start.
- Einstellungen › Cloud & Backup shows whether settings and everything else are saved, and a backup's settings can
  be taken over there.
- Whoever can open your cloud could now pose as you to your devices and friends. Switch on the
  recovery code (Einstellungen › Cloud & Backup) so that the account alone is not enough, or switch
  "Geräte, Freunde und alles andere mitsichern" off.
- Never in the cloud: sign-in tokens (the cloud itself, GitHub for updates). Sign in again for those.

## [1.0.0-alpha.2] - 2026-12-23

The second preview of n0te 1.0. It is a pre-release and may have faults, so make a backup before
you try it. With "Vorabversionen anbieten" on (Einstellungen › Über n0te), n0te offers it by
itself.

### New notebook

- The folder is chosen in columns, one per level: a tap on a folder shows what lies in it beside
  it, so subfolders are found without opening menus. The same on the laptop, Windows, iPad and
  Android, on the desk and in the opened notebook.
- A new folder is made in the column where it belongs ("Neuer Ordner"), at any level.
- On the desk, a search finds folders by any part of their path, and the folders used last are one
  tap away.
- In narrow windows and on phones two columns always fit.

## [1.0.0-alpha.1] - 2026-12-23

A preview of n0te 1.0: your own bars, designs for the whole app, new settings, and your devices
working together. It is a pre-release and may have faults, so make a backup before you try it.
n0te offers pre-releases only to people who turn on "Vorabversionen anbieten" (Einstellungen ›
Über n0te); coming from 0.53.0, which has no such switch, you install this one by hand.

### Friends

- "Freunde" in the library: add someone by QR code or link and compare four words. No account and
  no n0te server; until you start, nothing goes out.
- Write to each other with text or handwriting, send pages, cuttings, files, a pen, a bar or a
  design, stick notes onto pages (never part of the PDF) and share a notebook with a tap.
- Groups of up to eight, each with a "Lerngruppe": who is on which page, a shared timer and tasks.
- Messages are encrypted and arrive even if you are never online at the same time: directly,
  through free relays, your own Google Drive or a mutual friend. Each message says where it is;
  you choose what each friend sees and may do, and can block or remove them.
- Limits: on an iPad messages arrive only while n0te is open; on the laptop you are notified only
  while its window is open; Android looks about every 15 minutes (less often in deep sleep) unless
  "Sofort" is on. Relays can't read messages but see your internet address and when something
  comes. There is no copy in the cloud: if all your own devices are lost, your conversations are
  gone and you have to add your friends anew.
- Still a preview: nobody from outside has checked the encryption yet, and messages lie
  unencrypted on your own devices, so don't send anything that must stay secret. If you lose a
  device, remove it at once: until then it can read along, write in your name and delete
  conversations on all your devices. Change your cloud login and recovery code as well.

### Added

- Your own bars: several of them, at the top, bottom, sides or floating, with drawers ("Fach"),
  sequences of steps ("Ablauf") and "Regeln" that switch bars by folder, while presenting, in
  split screen or while typing. Two and three fingers and the pen's double tap do what you choose;
  the bar can be mirrored for left-handed people and shared as a file.
- Designs change the whole app: shapes, icons, typefaces, words, backdrop, motion and sounds.
  Seven worlds (Skizzenbuch, Werkbank, Morgenzeitung, Arcade, Aquarell, Terminal, Glas), a
  "Werkstatt" for your own, a design per folder, another one at night, and "Lesbarkeit zuerst".
- Your devices work together: "Weitermachen" opens where another one was, what you copy can be
  pasted on all of them, one can be the other's pen or follow it, and you choose what is the same
  everywhere.
- Holding a finger on the page opens big tiles, a bar or a ring — your choice, with the tiles you
  want in your order.
- "Vorabversionen anbieten" for the updates, off unless you turn it on.

### Changed

- Settings are rebuilt: a start page with "Oft gebraucht" and "Zuletzt geändert" (each change can
  be undone), a search that knows other words for things, an explanation beside each setting, a
  picture of what your pen is doing and a page for your devices.
- A new notebook lies on a desk: title on the label, cover in any colour, and on its first page you
  drag the squares and the format.
- "Seiten teilen" is a map of the notebook: tap or frame pages, side pages, boards and groups and
  see the order in the PDF.
- "Verschieben", "Tags" and "Cover" are small menus, also for several notebooks; dragging works
  onto folder tiles and the path above, with "Rückgängig" afterwards.
- The guest, invitation, joining, colour and pen menus are small menus too, like the rest.
- Leaving a presentation returns to the page and zoom you came from.

### Fixed

- Windows: web pages could stop reacting altogether after a lot of input, show an old or half-drawn
  picture, or lose the keyboard; live pictures (browser, videos, webcam) flickered.
- Windows: n0te could close by itself while reading handwriting, or crash while ending; on PCs
  without a graphics card it now draws without Windows' software graphics, which crashed now and
  then.
- A page that couldn't be saved on a receiving device is asked for again.
- Android: no screen-high bar while presenting, and "Strecken" stays after turning a slide.
- Windows: syncing through a folder shows the free space; videos added at once keep their order.

## [0.53.0] - 2026-12-17

A new "Daneben öffnen" window for the split screen, and every menu of the notebook and the
library made small and calm: at their button, one width, short rows, no explanations.

### Added

- "Daneben öffnen" (⧉) is a window in the middle of the screen: on top where it goes (Links /
  Rechts, upright Oben / Unten; with two notebooks open, which one it replaces), tabs
  Notizbücher (Zuletzt, Angeheftet, Alle, your folders, Geteilt mit mir, with covers and one
  search through the whole library; "Diese Seite nochmal" first), Seiten von hier (page
  pictures, search by title or number) and Webseite (address, browser, bookmarks and history).
  One tap opens; the side used last is remembered.
- Präsentieren has its own button in the bar (after ⧉): Präsentieren, Folienmodus, Folie
  anpassen ›, Übergang ›, Mit Seitenblättern, Knöpfe ausblenden. Before, presenting was only
  reachable from the zoom menu — and not at all when the zoom number was hidden.
- n0te Laptop / Tablet: Einstellungen › Seiten & Ansicht › Zoom beim Öffnen.
- Holding a folder or a tag in the library opens a menu (Umbenennen, Neuer Ordner, Auflösen,
  Löschen, Neues Notizbuch hier) instead of jumping into a dialog.

### Changed

- Every menu is at most a little over half the screen high and scrolls; none runs off the
  window any more (split screen, small windows).
- Teilen & Exportieren is a small menu at its button instead of a large window: Ganzes PDF,
  Diese Seite, Auswählen (and An Laptop) on top, then Gäste einladen, Präsentieren,
  .n0te-Datei ›, PDF-Optionen ›, Quellen.
- Page menu: the page number, the outline (hold / right click) and "Seite" open the same menu —
  Umbenennen, Merken, Daneben, Am Laptop, Löschen on top, and Papier & Format, Drehen (right /
  left) and Verschieben as smaller menus in its place. Umbenennen asks only for the title.
- New group menu (Neue Seite, Untergruppe, Zuklappen, Verschieben); picking several pages says
  "Drehen", "Verschieben", "Löschen" in words.
- Zoom menu: Zoom − 100 % +, Frei / Zoom fest / Seite fest, Ganze Seite, Seitenbreite.
- Instruments as a row of icons with one compact angle row, Deckkraft in a smaller menu; their
  hints show once, the first time.
- Live menu: Aus / Ich folge / Folgt mir as one choice, the laptop's frame as a switch.
- Gäste: people waiting with ✓ / ✕, one line per guest, and each guest has a menu of their own
  (jump there, bring here, follow).
- Selection bar after the lasso: Kopieren, Ausschneiden, Löschen, Als Bild and "Mehr" (Senden
  an, In Text, Als Formel, Als Überschrift, Begradigen, Linie, Pfeil, Graph — only what fits),
  each with its own icon; the bar no longer scrolls sideways.
- "+" is a small menu: Seite, Bild, PDF, Graph on top, "Neue Seite ›" with the paper for new
  pages, then Ausschnitt, Einfügen, Link, Webseite, Video, Browser.
- Radierer, Abdeckband, Laser, Auswahl and Strichstärke as slim menus without explanations;
  switches instead of "AN" / "AUS"; icons instead of typed ⋯ ✕ ▸ ↻ characters.
- The library's notebook menu: Umbenennen, Anheften / Lösen, Teilen, Löschen on top, then
  Verschieben, Tags, Cover, An den Laptop, .n0te-Datei ›.

### Fixed

- Invites show again which validity was picked (1, 7 or 30 days).

## [0.52.0] - 2026-12-16

Video downloads run in the background, the mini player has sound, and pages with several videos
let you pick.

### Added

- "Video herunterladen" opens a small menu at its button instead of a window that waited for the
  search: the page's videos to tick when it has several, the quality (the last one chosen comes
  first), "Laden". Everything else runs in the background — fetching yt-dlp the first time,
  finding the video, downloading, joining picture and sound — one download per video.
- A download ring in the top bar while videos download (in the browser's bar, else the
  notebook's): how far everything is, a dot when something finished; tap it for the list —
  progress, speed and time left, ✕ to stop, "In dieses Notizbuch", "Als Video-Seite",
  "Im Mini-Player", "Nochmal" after a failure, "Erledigte entfernen". It replaces the cards at the
  bottom right.
- Notifications: while videos download (the tablet's status bar shows the progress; the laptop's
  desktop notification too) and when each one is done, failed or found several videos.
- When yt-dlp finds several videos for an address (a page with more than one, a playlist), they
  are offered to tick instead of "Das ist eine Playlist" (at most 50).
- "Video im Mini-Player" and "Video als Seite" on a page with several videos ask which one.
- A sound button in the mini player (and "Ton an" on the picture while it is muted).

### Fixed

- No sound in the mini player on YouTube: YouTube starts videos muted when they play on their
  own; n0te now turns the sound on unless you muted it (the laptop's player may also start
  videos with sound now).
- Videos on Wikipedia pages download one by one (from Wikimedia Commons, as WebM — not the Ogg
  Theora original, which no browser plays any more, nor a DASH manifest saved as a file).
- On the tablet, tapping a suggestion under the address field could open the field again (the
  keyboard sent the word it was still composing).

## [0.51.1] - 2026-12-16

Smaller menus in the browser and the video player: they stay at their button and never cover the
whole page.

### Changed

- ⋮ in the browser: the most used things as icons on top (bookmarks, history, find, share — on
  n0te Laptop/Tablet: copy the link), then a few short rows (zoom, downloads, private tab, read
  aloud, translate, settings). What concerns only this page — quick access, the tab into the
  notebook, the blocker, the desktop version, open in the system's browser, swap the panes — is
  under "Diese Seite ›". What can't work here isn't shown (translating on n0te Laptop/Tablet and
  the iPad, the private tab on older Android WebViews), and "Video herunterladen" only shows with
  a video on the page.
- "In die Notizen" (the camera menu): short items without descriptions; the video items only
  with a video on the page. The menu of a held link is as small.
- The mini player: ✕ and the size grip sit in the picture's corners (on a narrow player ✕ fell
  off the bar before); the bar keeps play, ±10, the time, the timestamp and the still, and ⋯
  holds speed, the important mark, transcript & chapters, the video's page, undocking and close.
- The video panel isn't as tall as the window any more: at most 60 % (on the tablet only as tall
  as what it shows).
- Einstellungen › Browser in groups, one at a time: Allgemein, Notizen & Lesen, Datenschutz,
  Videos, Geräte.
- Menus are small popups (264 px wide, short rows) that scroll past half the screen's height.

## [0.51.0] - 2026-12-16

The browser for studying and teaching: take things from the web into the notebook with their
source, read articles calmly, have them read aloud, look words up, keep tabs per notebook, and
take notes on videos — a video keeps playing beside your notes, and what you write remembers
the moment.

### Added

- Video notes: a video keeps playing in a mini player beside your notes (from the browser, as a
  video page via "+ → Video", or a video file of your own). Timestamps (▶ 12:34) and stills lead
  back to the moment. What you write while watching remembers the video time ("Zur Videostelle",
  "Mit Video abspielen"). Transcript, chapters, important marks, repeat a part (A–B), collect
  slides, watch together ("Gemeinsam schauen": play, pause and position for everyone; guests
  steer only when you let them). Search finds what was said. Keys on the laptop: Alt+K, Alt+J/L,
  Alt+, / Alt+., Alt+T, Alt+S, Alt+W. PDF export: stills with links to the moment, the video
  attached, or playable in Adobe Acrobat. Einstellungen › Browser › Videos (e.g. pause while
  writing).
- "Video herunterladen" in the browser's ⋮ (laptop, Windows, Android tablet): keep videos
  offline, pick a quality (360p to best, sound only), subtitles and chapters included. The tools
  (yt-dlp, QuickJS, FFmpeg where needed) come straight from their makers on GitHub when asked,
  are checked and kept up to date; nothing goes through a n0te server. Einstellungen › Browser:
  the tools, the starting quality and "Videos abgleichen und sichern" (all, none, only chosen
  videos — for your devices and the cloud; the cloud takes video files up to 256 MB). A
  finished download goes "In dieses Notizbuch" to its page's video (with chapters and
  transcript), then as a video page or in the mini player; "Video herunterladen …" is also in
  the video panel's tools. A notice before the first download says what may be downloaded.
  (Not on the iPad: videos come there through syncing.)
- From the browser into the notebook with its source: select text → "Ins Notizbuch" makes a
  quote (on a text page at the end of its text, the source under it); hold or right-click a
  picture → "Bild ins Notizbuch" in full size; links become cards with title, description and
  picture (switch); drag pictures, links and text from the page onto a notebook page. A small source line (title, address, date) sits under what came from the web
  (switch; the source is always kept, also in the PDF). "Quellen …" in Exportieren & teilen
  lists a notebook's sources, to copy or insert as a page. The text of inserted web pages is
  found by the notebook search.
- Reader view (the book in the address bar, Ctrl+Alt+R): articles calm and clean in n0te's fonts
  and colours; "Aa" for size, font, width and colours; "Ganze Seite als Seiten" makes clean
  pages of it.
- Read aloud ("Vorlesen" in ⋮ or the selection): the article, the page or the selection,
  sentence by sentence highlighted, with speed and voice.
- Look up ("Nachschlagen"): a card with Wiktionary and Wikipedia, asked directly from the device.
  Translate on the Android tablet (ML Kit on the device, after a one-time language pack): a
  selection, or the whole page with "Original" to go back.
- Ad, tracker and cookie-banner blocker (Einstellungen › Browser): the filter lists come straight
  from their authors (easylist.to, secure.fanboy.co.nz), refreshed weekly; switch it off per site
  in ⋮ ("12 blockiert" where the engine can count).
- Marking grows up (both switches in Einstellungen › Browser): the marker snaps to the words it
  crosses, and marks come back when a page is opened again (kept per notebook on the device).
- Schnellzugriff: pinned sites as tiles in a new tab and first in the suggestions — everywhere,
  only in a folder (with its subfolders) or only in one notebook.
- A notebook's own tabs: ⋮ → "Tab ins Notizbuch"; they come back with the notebook, also on the
  other device, beside the general tabs.
- Tab overview (the tab count, Ctrl+Shift+A) with pictures and "Zuletzt geschlossen"; reopen a
  closed tab with Ctrl+Shift+T.
- Private tabs (⋮, Ctrl+Shift+N): no history, nothing kept after closing.
- Downloads: files from web pages go to the Downloads folder; ⋮ → Downloads lists them. A PDF
  link also offers "Speichern".
- "Aus n0te" in upload fields: when a web page (e.g. Moodle) asks for a file, hand it pages of a
  notebook as a PDF (picked with the preview) or the page in view as a picture.
- Bookmarks, history, Schnellzugriff and notebook tabs sync between your own devices (never to
  guests); two switches in Einstellungen › Browser.
- Tablet: swipe from the page's edge for back and forward; pull down at the top to reload.
- Rename the laptop: Einstellungen › Geräte › "Name dieses Geräts" (the tablet and the iPad see
  the new name at once).

### Changed

- The browser bar keeps room for the address: "Teilen", "Im Browser öffnen" and "Seiten
  tauschen" are in ⋮ now.
- n0te-sync sends big files (videos) piece by piece from disk instead of whole in memory.

### Fixed

- "Zuletzt bearbeitet" in the library shows pictures, whole web pages and live pages instead of
  blank cards.
- n0te Tablet on Linux: the pen marks web pages (it arrives as a finger there; two fingers
  scroll).
- iPad: PDFs and downloads from the browser keep the page's sign-in.

### Known issues

- Translating works on the Android tablet only (n0te Laptop/Tablet and the iPad show it greyed
  out).
- Linux: playing videos needs the system's GStreamer codecs (e.g. `gst-plugins-good`,
  `gst-libav`); without them the player stays empty.
- Passwords: n0te Laptop/Tablet and the iPad can't fill them in from a password manager (copy
  and paste); the Android tablet's autofill works.
- Windows: the mini player updates its picture only a few times a second.
- Windows: new tabs from links (Ctrl+click, the middle button, links that open a new window)
  are still not reliable, and Ctrl+Plus may not zoom right after searching on a page — ⋮ › Zoom
  works.

## [0.50.1] - 2026-12-15

Room for the address.

### Changed

- Typing an address in the browser, the field grows over the whole web bar while the other
  controls slide away to both sides, and they come back when it closes (tablet: animated both
  ways; n0te Laptop/Tablet: the field grows, the controls are back at once). The placeholder and
  long addresses can be read whole.

## [0.50.0] - 2026-12-15

The browser grows up: open it from "+", type addresses and searches, keep web pages in the
notebook (live or as pictures), mark them with the pen while you study together, and set it up
under Einstellungen › Browser.

### Added

- "+" → Browser (tablet, n0te Laptop and n0te Tablet): a web page beside the notebook at the
  start page, the address bar ready for typing; with a page already open, a new tab.
- The address bar takes a web address, a host ("wikipedia.org", "localhost:8080") or anything
  else as a search with the search engine you chose. Only web pages ever open there ("file:",
  "javascript:" … are searched for, not opened). Under the bar: your bookmarks and the pages you
  visited that fit what you type.
- Web pages as pages of a notebook: "+" → Webseite, or "Als Live-Seite einfügen" in the browser's
  camera menu, puts a live web page of a fixed format (A4 portrait/landscape, tablet, laptop,
  square) into the notebook. Use it with a finger or the mouse, write on it with the pen, open it
  full screen like a board, change its address, keep it as a picture. A picture of it goes into
  PDF exports, the outline and onto other devices (0.49 shows that picture on a plain page).
- "Ganze Seite als Seiten" (camera menu): the whole web page, not only what shows, as new pages
  (A4 portrait/landscape, tablet, or one long page) with the paper you pick, cut between lines,
  the page's title and address on the first one.
- PDFs from the browser: a PDF link asks "Ins Notizbuch einfügen" — n0te downloads it (with the
  page's sign-in where the browser allows) and you choose where its pages go.
- Marking web pages ("Markieren" in the browser bar): with the pen (the mouse on the laptop) as
  marker, pen or laser (fades), five colours, "Alle löschen". Marks belong to the page: they
  scroll with it and show in screenshots and to the guests of a shared page; another address
  clears them. Guests with write rights mark shared pages too ("Meine löschen").
- Einstellungen › Browser: search engine (Google, DuckDuckGo, Ecosia, Bing, Startpage), start
  page, where links from notes and PDFs open, desktop version (tablet, iPad), dark pages in dark
  designs, restore tabs, guests may type, clear history and clear cookies & sign-ins.
- A "⋮" menu in the browser bar: bookmarks, history, find on page, zoom, desktop version,
  browser settings. ★ in the address bar keeps a bookmark; the history shows titles and when,
  and can be searched; find on page shows "n von m" with ↑ ↓; zoom is kept per site.
- n0te Laptop/Tablet: Ctrl+L, Ctrl+T, Ctrl+W, Ctrl+Tab, Ctrl+R/F5, Alt+←/→, Ctrl+F, Ctrl+D,
  Ctrl+Plus/Minus/0 and Ctrl+wheel in the browser; Ctrl+click or the middle button opens a link in
  a new tab. Tablet: holding a link offers "In neuem Tab öffnen", "Link kopieren", "Link teilen".

### Changed

- "+" in the browser opens a new tab at the start page, ready for typing, instead of the page once
  more. A tap on the address opens it for typing; "Link kopieren" is in the camera menu.
- "Links aus Notizen und PDFs" moved from Seiten & Ansicht to Einstellungen › Browser.

### Fixed

- A text page being written showed blank in the outline and the export's preview (tablet).
- The export preview names a page "3" instead of "3. 3".
- In a board the page counter showed the page from the column, not the open page (tablet).
- A page's picture drawn while one of its images was still loading stayed without that image in
  the outline (tablet).

### Known issues

- Windows and the iPad were only type-checked for the new browser features; the Linux desktop and
  the Android emulator were tried. The iPad sends no cookies when downloading a PDF.
- On Linux in n0te Tablet mode the pen arrives as a finger, so it scrolls instead of marking.
- Windows (WebView2): Ctrl+click, the middle button and links that open a new window don't always
  become a new tab (as before for new-window links); the address bar's "+" always works.

## [0.49.1] - 2026-12-15

Picking pages to export shows them.

### Changed

- Tablet (Android): "Seiten wählen …" in the export shows every page and side page as a picture
  (its number in the corner, picked ones framed) instead of a numbered box, and below the pages
  a preview of the PDF: the picked pages in the PDF's order as pictures, how many and which
  formats, updated with every tap. The export dialog's preview of the whole notebook or this
  page shows pictures too.
- n0te Laptop / Tablet: the export dialog's page map shows each page's picture as well (the
  preview strip below it already did).

## [0.49.0] - 2026-12-15

The list of 14 December: guests who only count once they open the notebook, a shared browser that
keeps up (and lets guests type), separate pen and highlighter inks with a new colour menu, turned
pictures that stay whole, a tidier library and import, more panes, and sending a selection to any
of your devices' clipboards.

### Added

- "Senden" on a selection puts it as a picture on another of your devices' clipboards — the laptop,
  a Windows 2-in-1 or the tablet (one online: straight there; several: you pick). It goes through
  n0te-sync, so it works on Windows too and when n0te isn't open there. n0te Tablet: "An …" in the
  note after a cut-out.
- "Geteilt mit mir" in the library (sidebar and start page): notebooks others share with you, the
  ones open right now first, with Beitreten / Öffnen.
- Invites "Für eine Person" or "Für alle mit Link": a person invite lets in the first device that
  uses it and that person's own paired devices, nobody else.
- Waiting guests can be let in straight from the library.
- Browser tabs: "+", links that want a new window open as tabs; the tab you see is the one shared.
- Pen and highlighter have their own palettes (highlighter colours) and widths and remember colour
  and size.
- A new colour menu (hold or right-click a colour): colour field, hue, pipette, the whole palette,
  presets, recent colours — on n0te Tablet too.
- Favourites show their pen's stroke: kind, colour, width, line.
- Laser: new trails "Solange der Stift da ist" and "Bis Taste".
- Toolbar option "Zu breite Reihen seitlich schieben".
- Text boxes get a width grip; the text rewraps.
- Holding a picture, graph or text box selects it and shows its menu; a pen held still on it
  carries it (n0te Tablet).
- Cut-outs and "Als Bild" can include the page's squares, lines or dots (Settings › Bilder einer
  Seite).
- Jumping from the outline zooms in when you are far out (setting with a live sample).
- PDF import: choose where the pages go (start, after page N, end).
- "PDF einfügen" like pictures: PDFs used lately and the newest in Downloads, with a preview.
- Export shows a preview of its pages first.
- Presenting: transitions (fade, slide, zoom), speed and direction (left→right or top→bottom).
- More than two panes in split screen (Settings): up to four, each can be split again.
- Open a page beside on your other device (page menu).
- Updates show what's new: the update dialog and Settings › Updates list the changes of every
  version the update brings, also skipped ones (Android too).
- .n0te files open with n0te on Android ("Öffnen mit"); a .n0te file opened while n0te runs goes to
  the open window instead of a second one (Windows, Linux).

### Changed

- Guests appear (and "… ist dazugekommen" shows) only once they actually open the notebook, not
  when they merely start n0te; guest lists are right at once on every device.
- Following glides smoothly instead of jumping and never fights your hand.
- Shared web page much faster: up to 30 pictures a second, rougher while scrolling and sharp after,
  only the changed parts while typing (on a local network a change reaches the guest in a few ms
  instead of about 50 ms).
- Guests with write rights type freely in a shared page (not clipboard keys or browser commands)
  and paste from their own clipboard; a guest's tap into a field brings up their keyboard, not the
  owner's. "Gäste dürfen tippen" can be switched off per page.
- Shared web page: a small "Geteilt" badge (it shows who is typing) instead of the red frame and
  banner.
- Split screen: no chips over the pages — a tap on the divider shows them.
- Import dialog in the middle; folder choice with a search, "Zuletzt verwendet" and a folder tree.
- Library: long folder names no longer squeeze "+ Ordner"; folder tiles one height, notebooks a
  section of their own.
- Fill treats shapes with small gaps, dashed outlines and shapes of several strokes as closed;
  dropping onto a line fills the area beside it.

### Fixed

- Windows: the on-screen keyboard no longer pushes n0te up; it lies over the bottom edge and the
  window stays put (also with the browser).
- Windows: beside the browser the pen bar stays where it is; no more slow flicker.
- Windows: a big turned picture is drawn in one piece; its frame and knob turn along.
- Windows: a deleted picture vanishes at once.
- "Holen" works right after a guest joins and to new pages.
- Stalled connections heal themselves ("Verbindung … wird wiederhergestellt") — a guest's view no
  longer freezes until a restart.
- Recolouring a selection no longer changes the pen's colour.
- Swiping across the colours switches the palette again (Android), now on n0te Tablet too.
- The outline marks the page jumped to, also when zoomed far out.
- Copying a selection "to the laptop" only reached a Linux laptop with n0bridge; "Senden" reaches
  any of your devices.

### Known issues

- Windows-only parts (touch keyboard, WebView2, pen holds, big turned pictures) are checked by CI
  and type checks; they were not tried on a Windows device before this release.
- Windows (WebView2): a link that wants a new window doesn't open a tab yet ("+" does); on Linux
  and Android it does.

## [0.48.0] - 2026-12-08

Wishes after 0.47: a bar you arrange yourself, presenting as large as the screen allows, the
laser your way, following in the guests menu, the Geodreieck at an angle you type, and web
pages beside the notebook on every device, shared live with guests.

### Added

- "Leiste anpassen": show or hide every button of the bar and drag them into any order, choose
  how many colours (1–6) and widths (1–4) it shows, "Immer eine Leiste" (one bar that slides
  sideways) or two bars with each button above or below as you like, a live preview and
  "Zurücksetzen". In Settings › Werkzeugleiste, or hold a free spot of the bar (right click on
  the desktop). Android, n0te Tablet and n0te Laptop (its own part of the bar).
- Presenting as large as it gets: Einpassen, An Breite, An Höhe, Füllen (crops the edges) or
  Strecken (fills the screen, distorted; the pen still writes right under its tip), from the
  new fit button in the presenting controls and the zoom menu. The controls never cover the
  slide: a row below or a column beside it, whichever leaves the slide larger; "Knöpfe
  ausblenden" gives it the whole screen (they come back with a tap or a mouse move). Tap the
  pen again for its colours and widths, the laser again for its look.
- The laser pointer your way: colour (six), size (Klein / Mittel / Groß) and trail (Nur Punkt,
  Kurz, Lang, Ganzer Weg), in the laser button's menu (tap it again or hold it) and in the
  settings. Your other devices and your guests see it in your colour.
- Following in the guests menu: follow a guest ("Folgen": your view goes where they look);
  make guests follow you ("Folgt mir" per guest, "Alle folgen mir" also for guests who join
  later): they can't end it, their view comes back after they move it, and they can still
  write. A guest can never lead you.
- Tap the ruler, Geodreieck or protractor with a finger to set its angle: type the degrees,
  −1° / +1°, or 0°, 30°, 45°, 60°, 90°, 180° in one tap; it turns about its point. Also in the
  instrument menu.
- Web pages beside the notebook on n0te Laptop and n0te Tablet too (Linux, Windows, iPad), as
  on the Android tablet: links in PDFs and notes open in n0te's own browser pane with back,
  forward, reload, the address and "In die Notizen" (screenshot, cut-out, link). Linux uses the
  system's WebKitGTK (webkit2gtk-4.1, needed at run time only), Windows its built-in WebView2.
- Share the web page beside a notebook with its guests ("Mit Gästen teilen"): they see it live
  beside their notebook (Android, Laptop, Tablet, iPad); guests who may write tap, scroll,
  click and type in it, the others watch. A red frame shows it, "Beenden" stops; before the
  first share with guests who may write, n0te asks once. Guests can't open addresses.

### Changed

- The angle on an instrument reads counter-clockwise as on paper (30° rises to the right; it
  used to say 330°).
- A laser held still stays visible (5 s) instead of fading at once; the trail setting moved
  to Stift & Eingabe.
- Guests you lead see where you look even with "Gäste sehen, wo ich hinschaue" off.
- Turning slides by tapping the edges works with a finger (or the mouse on the laptop) only:
  the pen writes everywhere on the slide. Slide mode's bar no longer covers the slide.

### Known issues

- The browser pane on Windows (WebView2) has run on GitHub's Windows machines, not yet on a pen
  device: pages show and take input; links that open a new window may not open, and where
  Windows doesn't hand over its own pictures the page is photographed once a second (a shared
  page then updates more slowly). If no picture comes at all, the pane offers "Im Browser
  öffnen" instead of staying blank. On the iPad (WKWebView) it has only been built; input into
  the page is emulated there, so pages that accept only real touches may not react.
- Strecken shows as Einpassen where n0te draws without the graphics card (software renderer).
- Guests on 0.47 don't follow ("Folgt mir") and don't see shared web pages.

## [0.47.0] - 2026-12-08

A big round of wishes: pages and selections turn, slide mode, a search through everything,
handwriting → formula right on the device, pictures, undo for page edits, and n0te Tablet at
home on Windows 2-in-1s.

### Added

- Handwriting → LaTeX without a laptop: a formula reader on the device (Pix2Text-MFR 1.5, MIT),
  loaded once with one tap in Settings › Text & Formeln (about 120 MB, then offline, no
  account). The Android tablet reads with its own when it is loaded, else asks the laptop; the
  laptop answers with its own when n0bridge isn't there; if neither has one, the tablet offers
  the download. n0te Tablet: "Formel" in the lasso's bar; the result can be edited, inserted
  below, put in place of the handwriting or copied.
- Formulas without installing LaTeX on Windows and Linux: n0te Laptop and n0te Tablet set them
  with the built-in engine (Typst); Settings › Text & Formeln › "Installiertes LaTeX" uses TeX
  Live or MiKTeX instead. Android marks a formula it can't read.
- Turning: every selection turns with its knob (snaps to 15°), pictures, graphs, text boxes and
  tape too; pages turn with everything on them, PDF pages too, also in the PDF export ("Seite
  drehen ↻ / Zurückdrehen ↺" in the page menu, Ctrl+R / Ctrl+Shift+R; Hoch/Quer stays).
- Outline: pick several pages (Ctrl/Shift+click or "Auswählen", "Alle") and turn, move or delete
  them in one step; on the desktop drag pages into the gaps between rows, the depth follows the
  sideways movement, the list scrolls by itself at its edges.
- Slide mode (zoom menu; per pane): one slide at a time with Weiter/Zurück, arrow keys, Page
  up/down, space or a presenter remote; "Präsentieren" full screen with pen, laser and eraser.
  Main pages are the slides; side pages too if switched on.
- The library search finds what the pages say: handwriting, text, PDF text of every notebook;
  hits show page and snippet and open the notebook there. Scanned PDF pages are read once with
  text recognition (Windows OCR, Vision on the iPad, ML Kit on Android), synced, searchable
  everywhere.
- "Wohin?": an incoming PDF asks where it goes: a new notebook in a folder (also a new
  subfolder) or added to a notebook (after the page in view). A proper dialog on Android too.
- Boards turn into ordinary pages ("In Seiten umwandeln …"): several pages in a grid (A4, A5,
  Letter) or one large page; one undo brings the board back.
- n0te Tablet: rectangle selection; a cut-out tool that copies a region in full resolution (PDF,
  pictures, ink, text) to n0te and the system clipboard; "Als Bild speichern" for selections and
  cut-outs (Android: "Als Bild" saves to Pictures/n0te and shares).
- n0te Laptop / n0te Tablet: pictures onto pages through "+" › Bild (a file or the newest
  pictures), by dropping files and with Ctrl+V.
- Favourites for every tool: pen, marker, eraser (mode and size), lasso, rectangle, cut-out,
  insert space, laser and fill; six per page, swipe to page through them; their own icon.
- Set square, ruler and protractor resize: two fingers, a grip at the end, "An Ansicht
  anpassen"; their opacity is set in the instrument menu ("Deckkraft").
- Designs: "Teilen" on every card, cards all the same height, designs can style their own card
  preview (`"preview"` in the design file, docs/styles.md).
- Your own name for the people you share with: asked once, shown to guests and owners at once,
  never stored in the cloud.
- The laptop's guests show on the paired tablet too: admit, deny, remove and summon them there.
- Test mode with a time limit (15 min to 2 h or unlimited), a chip on every screen and a
  reminder every 5 minutes.
- Cloud folder: one-tap suggestions (OneDrive, Google Drive, iCloud, Nextcloud, Dropbox) and
  "Ordner wählen …" with the system's folder dialog; signing in is shown as the recommended way.
- n0te Tablet: pen button 1, button 2 and the eraser end each erase, mark, select, point
  (laser) or do nothing; "Stift testen" shows pressure, tilt, buttons and samples live.
- n0te Laptop / n0te Tablet: a notebook exports as a .n0te file (card menu, share dialog).
- New folders right away: "Neuer Ordner" is made and named in place; dropping notebooks on the
  "Neuer Ordner" tile makes it and moves them in; "+ Ordner" on Start and Alle too.

### Changed

- Cloud: end-to-end protection is off until you switch it on, with consent; switching it on
  makes a new recovery code and seals everything again with a new key. Clouds that 0.46 made
  protected stay protected; the switch can be cancelled while it runs and finishes even if the
  device that started it goes away. After switching it on, 0.46 devices must reconnect with the
  new code. Every device of this version uses the same vault in a chosen folder.
- Undo covers page edits on every device: deleting, adding, moving, renaming and turning pages,
  their paper and size, an imported PDF and a board turned into pages are undone with Ctrl+Z /
  the undo button, in the same timeline as the ink (n0te Laptop too).
- Shapes form while the pen is held (looked at again every tenth of a second); on Windows a ring
  shows it. A rectangle, triangle, circle or ellipse drawn with a gap closes.
- Fills have smooth edges and fill small pockets; the area eraser cuts holes in fills; both
  erasers reach a fill from its inside.
- Thinner pens: from 0.05 mm; the width slider is logarithmic.
- The lasso takes a straight line already when a quarter of it is inside (writing: half).
- Set square, ruler and protractor are clearly visible: a more opaque body, a light rim, opaque
  marks.
- Messages go by themselves after a few seconds; a tap with pen or finger closes them and never
  writes on the page under them.
- n0te Tablet / n0te Laptop on touch screens: the on-screen keyboard opens for every text field
  tapped with a finger or the pen; finger and mouse swipes glide on ("Schwung", on by default);
  n0te Laptop pans with one finger and zooms with two.
- Small windows: n0te works in a window snapped to half the screen (from 480 × 400): bars wrap,
  the library's sidebar and the settings' sections fold away, dialogs scroll.
- Split view: each pane has its own zoom lock.
- Android: the toolbar wraps by its real width, "+" and "Teilen" are never pushed out of view.
- n0te Tablet: Ctrl+R turns the page (Hoch/Quer stays in the palette).
- Windows: the colour palette menu stays open when tapped; swipe through the palettes.

### Fixed

- Deleting a side page from the page menu deleted its whole row (n0te Laptop / n0te Tablet).
  The page menu now works on the sheet in view or held; deleting a page says how many side
  pages go with it.
- Other devices showed an old recovery code after it changed.

## [0.46.0] - 2026-12-03

Your own cloud: sync and backups in Google Drive, OneDrive or iCloud Drive; a test mode to share.

### Added

- Cloud & Backup (all apps, Settings › Cloud & Backup): Google Drive, OneDrive, or a folder
  another program syncs (iCloud Drive on the iPad; on a computer iCloud for Windows, Nextcloud, a
  USB stick …). End-to-end encrypted before it leaves the device: the provider sees only random
  data, and n0te still runs no server. A recovery code (shown once, can be shown again) opens it
  on a new device.
- Sign in once: an account connected on one device reaches the paired devices over the direct,
  encrypted connection (never guests).
- Sync through the cloud: devices that never meet directly get each other's changes (after a
  quiet moment of 20 s; they look every 2 minutes, or as set; on Android only over Wi-Fi unless
  allowed).
- Backups: hourly, every 6 hours, daily or weekly, kept 4 weeks, a year, 3 years or all; one
  before every update; by hand ("Jetzt sichern"). The backups of all devices are listed; a
  notebook or everything comes back as a copy, merged (a lost or new device), or set back to that
  state on every device (an update that broke something). PDFs and pictures go up too unless
  switched off.
- Test mode (Settings › Diagnose › Testmodus): records every tap and pen contact, every button,
  sync and cloud events and about one picture of the screen per second; "Protokoll teilen" packs
  it into a zip with a viewer (pictures and events on one timeline) and opens the share sheet
  (WhatsApp, mail; a computer saves it to Downloads). Codes and tokens stay out of it.

## [0.45.0] - 2026-12-03

n0te for iPad: the tablet app on iPadOS.

### Added

- iPad: n0te Tablet built for iPadOS 17 and newer (`n0te-<version>-ipad.ipa`, installs with
  AltStore, SideStore or Sideloadly; see README › Install › iPad). The Apple Pencil writes with
  force, tilt and every 240 Hz sample, hovers (iPads with pencil hover), rests the palm, and its
  double tap or squeeze switches to the eraser or the last tool as the iPad's Apple Pencil
  settings say. The on-screen and hardware keyboards type, copy and paste use the iPad's
  clipboard, the screen's corners, home indicator and keyboard stay clear of the controls.
- iPad: the sync service runs inside the app (pairing, live, guests while n0te is open); invite
  links (`n0te://` and the web form) open n0te; PDFs and notebooks come from Files ("Aus Dateien
  …", or "Open in n0te"), exports go to the share sheet and to "n0te" in Files; the camera scans
  pairing and invite codes; handwriting search reads with Apple's Vision on the device; LaTeX
  formulas are set by Typst inside the app (no TeX needed); the language follows the iPad's.
- n0te Tablet (Windows touch screens, iPad): fingers tap and hold everything the mouse clicks
  and right-clicks: the bar's menus, a held colour or width, library cards, the page's hold
  menu, grips and the graph editor.

### Changed

- n0te Laptop / n0te Tablet: an invite link opened while a notebook is open goes to the
  library and shows the join dialog (before, it waited there unseen).
- n0te Laptop / n0te Tablet: in narrow windows the library's search, order and view sit below
  its heading.
- CI builds the iPad app and runs it in the iPad simulator on every push: a walk through the
  app with screenshots, pairing and syncing with a second device, invite links, handwriting
  search, the keyboard, Files and the share sheet; releases carry the .ipa.

### Known issues

- iPad: not yet tried on a real iPad (the Apple Pencil, the camera and typing have only run in
  tests and the simulator). Please report what you find.

## [0.44.1] - 2026-12-01

Fewer hitches on weak graphics chips and on the tablet's first formula.

### Changed

- n0te Tablet / Laptop: a frame hands the graphics chip only so much new ink; the rest follows
  in the next frames. Zooming or scrolling onto a full page no longer stalls one frame while
  the driver takes in all of it (the worst frames on an integrated Intel chip about a third
  shorter).
- n0te Tablet / Laptop: text boxes and typed pages keep to a few text sizes while a zoom is
  under way and take the exact size once it rests: pinch-zooming a page of typed notes is
  about twice as smooth.
- Tablet (Android): the first formula on a page no longer freezes the page for a moment: the
  formula fonts and tables load in the background when n0te starts.

## [0.44.0] - 2026-12-01

Faster everywhere: fewer dropped frames while writing, scrolling and zooming, also on slow
machines and weak graphics.

### Changed

- n0te Tablet / Laptop: page pictures in the outline and the split's page strip are drawn once
  in the background and kept as pictures (before, every row redrew its whole page each frame).
  With the outline open, every frame takes half the time; scrolling the outline is three times
  smoother.
- n0te Tablet / Laptop: pages just out of view are read ahead in the background, so scrolling
  rarely waits for a page to load.
- n0te Tablet / Laptop: a new stroke no longer makes its part of the page be rebuilt: the frame
  after lifting the pen on a full page takes half the time.
- n0te Tablet / Laptop: a huge page coming into view fills in over a few frames instead of
  freezing the window for a moment; one less full-screen graphics pass per frame (paper
  ruling), the "+" handles and the pen's hover ring are drawn without one too.
- n0te Tablet / Laptop: panning and zooming no longer send all the ink in view to the graphics
  chip again with every frame, only where it now is: panning a page of handwriting takes half
  the time per frame or less (iced's wgpu renderer, patched in third_party/iced_wgpu).
- n0te Tablet / Laptop: big pages (a page full of dense writing) are read in the background
  also when they come into view: the page shows paper for a moment instead of the window
  freezing for up to a second (opening such a notebook: worst frame 343 → 30 ms).
- n0te Tablet / Laptop: dotted paper draws its dots straight away (as circles a new zoom took
  up to a quarter of a second per screen of dots).
- n0te Tablet / Laptop: on computers without a usable graphics chip (n0te then draws in
  software) the ink shows again; it was missing there altogether.
- n0te Tablet: a pen hovering over the bars no longer redraws the window continuously, nor does
  a pen resting mid-stroke (the shape timer wakes only when due).
- n0te Tablet / Laptop: asking the sync service for devices and guests runs in the background
  (it held up the window for a moment every 10 seconds).
- Tablet (Android): the pen's hover cursor is drawn on a layer of its own (hovering redrew the
  whole page view at the display's rate, even with the cursor off).
- Tablet: opening a notebook and every undo no longer wait for the outline's headings to be read
  from every page.
- Tablet: the pen-up no longer plans the page's whole ink anew; resting pens don't redraw the
  live stroke.
- Tablet: with the outline open, writing no longer redraws page pictures twice per stroke (the
  page being written on gets a new picture once the pen rests), and opening the outline draws
  its pictures over a few frames instead of freezing.
- Tablet: pinch-zooming a text page scales the text and lays it out once the zoom rests (it was
  laid out anew every frame).
- Tablet: a page full of writing coming into view is drawn over a few frames instead of in one
  long one (ink just written still shows at once).
- Tablet: a long stroke stays as quick to draw at its end as at its start (each new bit of it
  no longer works out the whole stroke again).

## [0.43.0] - 2026-12-01

### Added

- Invite links are clickable in every chat: they are now web links
  (`https://discoveryfox.github.io/n0te/j#…`) that open n0te, or show how to get it. The invite
  stays behind the `#`, which no server sees. QR codes of invites open in any phone camera.
  n0te 0.40 and newer read both forms; older versions take the `n0te://` link the page copies.
- Links in notes: web addresses and `[Text](https://…)` in text boxes and text pages are drawn
  as links and open with a tap (tablet: beside in n0te; n0te Laptop/Tablet: in the browser).
- Handwriting → text (tablet): "In Text" in the selection's bar reads the selected handwriting
  line by line, lets you correct it, and puts a text box where the writing was (replacing it,
  if you like; undo brings it back). Needs the handwriting recognizer.
- Arrowheads for selected lines (tablet and n0te Tablet): none, at the end, at the start or at
  both; clean heads in the line's colour and width, replacing the ones that were there.
- "Begradigen" (tablet and n0te Tablet): selected lines of handwriting that slant are turned level,
  each about its middle.
- An open curve held at its end snaps to a clean arc, like the other shapes.

## [0.42.0] - 2026-12-01

0.41.0 had no GitHub release of its own, so this release also brings its changes if you come
from 0.40.0: web links in PDFs open the page in n0te's split screen, and the selection's line
menu ticks the line at once (details under 0.41.0).

### Changed

- The web page beside a notebook is a small browser now (tablet):
  - it slides in from its side and out when closed; the notebook's tool bar glides to a
    compact bar over the notebook only, and back;
  - its own bar: back, forward, reload, the address (a lock for https; a tap copies it), share,
    "open in the browser" with that browser's own icon, swap and close; the page is a card
    with round corners (no black band at the top any more);
  - into the notes: a screenshot of what shows of the page, a cut-out (drag a frame over the
    page) or its link land on the page in view, ready to be moved.
- Share a web page (its title and address) to any app.

### Fixed

- The pen menu's line (solid, dashed, dotted, dash-dot) showed the line picked only after the
  menu was opened again; it shows at once, the lines drawn as samples.

## [0.41.0] - 2026-12-01

### Added

- Tablet: a web link in a PDF opens the page in n0te's split screen, beside the notebook, like a
  second notebook: the divider sizes it, ⇄ swaps it, ✕ (or dragging the divider to its edge)
  closes it; its head has back, reload and "open in the browser". The notebook keeps the tool bar.
  Links on the page open in the pane; mail, phone and store links go to their apps. With
  "Links in PDFs öffnen: Hier" web pages open in the browser as before.

### Fixed

- Picking a line for a selection keeps the menu open and ticks the line at once (it showed only
  after the menu was opened again; tablet and n0te Tablet).

## [0.40.0] - 2026-12-01

### Added

- Links in PDFs open beside, in the split screen: a link to a page of the notebook opens that
  page in the other pane (the split opens if there is none), and on the tablet a web link opens
  beside n0te in Android's split screen. A setting switches back to jumping here (tablet:
  Seiten & Ansicht → "Links in PDFs öffnen"; PC: Seiten → "Links in PDFs daneben öffnen"; the
  back gesture or Alt+← returns).
- The pen's side button does what you choose (Settings → Stifttaste, tablet and n0te Tablet):
  erase (as before), marker, select, laser pointer or nothing. Held, it lends that tool for the
  stroke; the tool in the bar stays.
- Picking pages to export or share shows a map of the notebook: each page with its side pages
  left and right of it (each can be picked), boards, landscape pages and groups, also the pages
  in folded groups.
- Boards keep their dots in exported PDFs, as on screen.
- Invite links: a click on one while n0te Laptop or n0te Tablet runs opens the join dialog in
  that window instead of a second n0te. On Linux the launcher entry now opens `n0te://` links.
  The web form `https://discoveryfox.github.io/n0te/j#…` (a page that opens n0te; the invite
  stays behind the `#`, which no server sees) is understood wherever a link is read.

### Changed

- Swap the split screen's panes with ⇄ in each pane's head on the tablet too; the ink doesn't
  flicker while they swap.
- The split's divider rests where you let it go (no more snapping to thirds); a page fitted to
  the width grows back when its pane grows. Dragged to an edge, it still closes that pane.
- The instrument menu works like the other menus: each instrument with its icon, the one on the
  page ticked, a line on how to use it; the bar's button shows the instrument picked. Picking
  the one in use again brings it back into view. The compass draws with the pen or the marker,
  tapping its needle starts over, a grip on the circle changes the radius.
- The selection's "Linie" opens a menu with the four lines drawn as samples and the selection's
  ticked; it says how many strokes changed (pencil and marker stay solid).

### Fixed

- A guest on Windows saw only the last letters of what the tablet was writing until it stopped:
  the writing now shows as it's written, also through the laptop.
- "Holen" (summon) didn't reach a guest connected to the laptop, and did nothing when the guest
  had the notebook closed; it now opens the notebook there (unfolding the page's group) and goes
  to the page.
- n0te Tablet follows links in PDFs with a finger tap.
- Exporting picked pages: pages in folded groups can be picked one by one.
- Tablet: text boxes and the text of text pages were missing on the page while writing on it
  (only the editor showed them, since 0.36).
- Tablet: after erasing, recolouring, changing the line or moving a selection the undo button
  stayed grey until the next change.
- Tablet: in a narrow split pane the selection's bar was cut off (it scrolls now) and the chips
  lay over it (they step above it); a page that fits its pane is centred when the split opens
  or closes.

## [0.39.0] - 2026-11-30

0.37.1 and 0.38.0 had no GitHub release of their own, so this release also brings their changes
if you come from 0.37.0: n0te Laptop and n0te Tablet look like the Android app, the Windows
installer explains n0te Tablet for laptops with a pen, pasted cut-outs reach guests behind the
laptop, pasting onto writing works, graphs move on the page by their axes (details under 0.38.0
and 0.37.1 in [CHANGELOG.md](https://github.com/DiscoveryFox/n0te/blob/main/CHANGELOG.md)).

### Changed

- A calmer tool bar (tablet and n0te Tablet): the paint bucket is gone from it. Drag a colour
  out of the bar into a closed area to fill it, see-through or hatched (the colour's menu says
  which); a tap still picks the colour.
- Nothing moves in the tool bar any more: the title is always as wide, the favourite "+" and the
  writing magnifier keep their places (greyed while they can't be used), and opening or leaving
  a board and the text/pen switch of text pages are chips at the bottom right.

### Fixed

- Filling an area in a board opened on its own went to the wrong page.

## [0.38.0] - 2026-11-30

### Changed

- n0te Laptop and n0te Tablet (Windows and Linux) now look like the Android app: the same
  controls, icons, menus and dialogs, in every design.
  - The library: the head with the gear, the sidebar, "Zuletzt bearbeitet" with pictures of the
    pages written on lately, cards showing their first page, and Android's dialogs for new
    notebooks (folder, paper, format, preview, "keep as default"), invites, folders, tags and
    covers. What n0te says shows as a short note at the bottom; the hint bar is gone (Ctrl K
    and F1 still work).
  - The settings are a screen of their own, with Android's sections and design cards.
  - In a notebook: one floating bar (back, outline, title, settings, split; on n0te Tablet the
    pens, colours and widths; undo, redo, +, share), the page chips at the bottom right (live,
    zoom with a lock, page), the outline as a floating panel, Android's menus (pen, eraser,
    select, fill, instruments, +, export & share) and heads for the split's panes with a new
    button to swap them.
- The Windows installer says what each program is for: n0te Tablet is for writing with a pen,
  also on laptops with a pen or touch screen. On such a PC it is ticked and started first.

### Fixed

- Dialogs, menus and panels on the desktop no longer let clicks through to what is behind
  them (behind the settings, for example).

## [0.37.1] - 2026-11-30

### Added

- Move a graph right on the page: pull an axis across itself and it moves, the picture with
  it (pulling along it still stretches it); grab where the axes cross and the whole picture
  follows the pen.

### Fixed

- A cut-out or picture pasted on the tablet now reaches guests connected through the laptop.
  The guest asked the laptop for it before the laptop had it from the tablet, got "don't have
  it" and never asked again. A picture that arrives after its page now shows at once, without
  touching the page.
- Pasting a cut-out: right after copying, a finger held on writing or a picture opens the paste
  menu (with "Auswählen" to select instead) rather than picking it up; holding before the
  cut-out is ready pastes it there as soon as it is, not what was copied before.

## [0.37.0] - 2026-11-27

0.36.0 had no GitHub release of its own, so this release also brings its changes if you come
from 0.35.0: a new laser pointer guests see and use, scribbling out that looks at what is
underneath, links and chapters from PDFs, favourite pens and dashed lines (details under 0.36.0
in [CHANGELOG.md](https://github.com/DiscoveryFox/n0te/blob/main/CHANGELOG.md)).

### Added

- Geodreieck, protractor and compass, next to the ruler: hold the ruler button (tablet) or "▾"
  (n0te Tablet) to pick one. They are true to size: the Geodreieck's 16 cm side with
  millimetres both ways from its 0 and a degree scale round it, a 10 cm protractor. The pen
  follows every edge (the Geodreieck's legs too); one finger moves an instrument, two turn it
  (the ruler snaps at 45°, the others at 15°).
- The compass: put the pen down for the needle (it snaps to stroke ends and to where straight
  lines cross), drag for the radius (half centimetres, whole squares on squared paper; shown in
  cm), then draw round the needle anywhere; almost all the way round becomes the whole circle.
  Starting on the needle moves it. The arc is an ordinary stroke in the pen's style.
- Paint bucket (a bucket on the tablet, "Füllen" on n0te Tablet): tap inside an area closed by
  ink and it fills with the colour in use, see-through so writing under it stays readable, or
  hatched (hold the bucket on the tablet; the dashed line on n0te Tablet). Ink inside stays
  clear, small gaps in a hand-drawn outline close, and an area open to the page's edge isn't
  filled (n0te says so). A fill can be selected, moved, recoloured, erased, undone and exported
  like any stroke; older versions show its edge as a line.

## [0.36.0] - 2026-11-26

### Added

- Laser pointer: a new look, the same on every device: a soft glowing dot and a smooth trail
  that thins and fades towards its end (it used to be a jagged line, and a red dot jumping ten
  times a second on the other devices). Guests now see it, also when they are connected to the
  laptop and the tablet points, and guests can point too, each in their own colour. On n0te
  Laptop hold L and the mouse is a laser pointer.
- Links in PDFs work: tap (tablet, where fingers don't write) or click (laptop) a link to jump
  to the page it points to (back with the back gesture or Alt+←), or to open a web address in
  the browser.
- Importing a PDF turns its table of contents into groups, two levels deep; a chapter of a
  single page becomes that page's title. Can be switched off (Settings › PDF on the laptop,
  Einstellungen › Seiten on the tablet).
- Favourite pens: up to six pens with their type, colour, width and line in the tool bar; "+"
  keeps the pen as it is now, a tap picks one, holding (tablet) or a right click (n0te Tablet)
  removes it; keys 1–6 on n0te Tablet.
- Dashed, dotted and dash-dot lines (pen menu, and "Linie" for a selection). Older versions
  show them as solid lines.

### Fixed

- Scribbling out reacts to what is underneath: colouring in and hatching no longer delete the
  outline they touch (they stay ink), and a quick scribble over a single letter now deletes it.
  Only what the scribble really covers goes; a long line it crosses keeps its ends, pictures
  and graphs go when they are mostly covered. One undo brings it all back.
- What a guest scribbled out sometimes stayed on the owner's screen (and the other way round):
  the scribble itself stayed visible there. It now goes at once, and strokes from elsewhere that
  are never stored don't stay for good.

## [0.35.0] - 2026-11-26

### Added

- Designs: write your own with an AI. Settings › Design copies instructions for ChatGPT, Claude
  or Gemini; paste the AI's answer back (or open/drop its `.json` file). n0te checks it, shows a
  preview to apply or save, and otherwise lists exactly what the AI should fix. The same file
  imports on Android, Windows and Linux; share a design from its card. Format:
  [docs/styles.md](https://github.com/DiscoveryFox/n0te/blob/main/docs/styles.md).
- Eight new designs: Christmas (snowfall and fairy lights), Blueprint (drafting grid),
  Chalkboard, Starry night (twinkling stars), Cherry blossom (falling petals), Autumn (falling
  leaves), Terminal (scanlines) and High contrast.
- Decorations behind the library (only there, never while writing), with switches to turn them
  off or hold them still.
- Crash reports: after a crash, n0te (tablet, laptop, n0te Tablet) offers to copy or share a
  report of what went wrong, or to open a GitHub issue for it. Reports contain no notes. On
  Windows a crash used to vanish without a trace.

### Fixed

Your notes are safer:

- Strokes drawn right before leaving the Android app, and text typed right before closing the
  laptop window or an update restart, are always saved.
- Edits are no longer lost when the same notebook or page is open twice at once (e.g. in the
  library and in the editor, or while its handwriting is being read), and devices no longer
  drift apart afterwards. n0te Laptop and n0te Tablet can run at the same time.
- A damaged notebook or page file no longer blocks the library: it is repaired from a paired
  device and the damaged file is kept beside it. Importing a broken `.n0te` file no longer
  leaves half a notebook; a PDF or picture that arrived incomplete is stored again in full.
- "Undo" after deleting a page undoes only the delete; failed saves on the laptop are reported
  instead of silently lost.
- Version history no longer copies every PDF and picture into each checkpoint (much less disk).

Crashes and freezes:

- Graphs: formulas like `f(x) = f(x) + 1`, very long or deeply nested input, huge derivatives
  and extreme values from another device no longer crash or freeze the app.
- Android: crashes while writing with "Mitwandern" at a page edge, with the magnifier in a short
  split pane, in the new-notebook dialog with a folder named "+", and when a file app refuses
  to tell a PDF's name.
- Broken pen samples, a held line far off the page, absurd page sizes, deeply nested groups and
  impossible PDF tiles from another device no longer crash or hang anything.
- Laptop: a hanging sync service no longer freezes the window; a PDF page that can't be
  rendered no longer keeps the CPU busy; pairing with a code no longer blocks the window.
- A misbehaving paired device can no longer make the app reserve gigabytes of memory.

Android:

- Updates reach beta testers (from a beta to the release or the next beta).
- PDF pages no longer stay white after zooming in while they load.
- Picking several notebooks picks the right ones; invite links pasted from chats work; graph
  edits are kept on Back; changes from the laptop made while n0te was paused show at once.
- Cut no longer deletes a newer selection; boards shown alone show their pictures and graphs;
  pages with several photos no longer flicker; graph numbers, angles and decimal commas are
  read correctly and a slider drag is one undo step.
- Turning the tablet keeps open dialogs and typed text; search hits in folded groups unfold
  them; the last page can't be deleted from any menu.

n0te Laptop and n0te Tablet:

- n0te Tablet: undo and Delete no longer change a notebook that isn't on screen; a stroke right
  after a cancelled move is no longer lost; graphs can be undone; strokes no longer blink when a
  sync change arrives; the tool bar fits small pen laptops.
- Windows: the pen writes in the right place after the screen is rotated or monitors change;
  the touch keyboard no longer stalls the window; export file names are always valid; paths and
  hints are Windows ones.
- Panels of one notebook close when another takes its place; deleting a page closes its notes;
  the import panel lists the PDFs in Downloads; text pages open with the cursor at the end.
- README pictures and UI tests no longer show every button as disabled.

### Changed

- The designs come from one shared set of files, so tablet and laptop look exactly alike; the
  design picker groups them into Classic, Special and Your own. Text on the accent colour
  follows the design (Forest's green buttons now carry dark text).
- Faster: the laptop library with 300 notebooks refreshes in 16 ms instead of 1 s, 400-page
  notebooks scroll 3–8× lighter, pages refresh faster after another device saved, and the tablet
  decodes pictures at most at the size it shows them.
- Laptop: PDF export runs in the background and includes what was just typed; Ctrl+Z brings back
  a deleted page; narrow windows get shorter labels; icon buttons have tooltips; empty notebooks
  offer a first page; the settings show the version.
- Android: long dialogs scroll with their buttons always visible; the library's top bar wraps
  when upright.
- A real test suite: more than 120 new tests (fuzzing of every parser, hostile files and peers,
  user flows on every platform); `scripts/test.sh` runs all of it in one go.

## [0.34.1] - 2026-11-26

### Fixed

- Guests of more than one notebook of the same owner kept connecting and disconnecting: the
  owner saw them come and go, and what they wrote or changed in graphs hardly arrived. Each
  shared notebook now has its own connection.
- Opening the same invite link again no longer makes two connections take turns.
- As a guest, "Gast bei …" now shows whether the owner is actually reachable.
- Android: long "what's new" and update dialogs scroll, and their buttons always stay in view.

## [0.34.0] - 2026-11-25

### Added

- Export (tablet and laptop): pick single pages, even a single side page ("03 R1").
- Graphs (Android): stretch an interactive graph's x or y axis right on the page: drag the axis
  with the pen (or a finger where fingers write); on squared paper it snaps to the squares.
- n0te Tablet: a ruler. Move it with one finger, turn it with two (it snaps at 45°); the pen
  follows its edge.
- n0te Tablet: insert space. Put the pen down and drag down or sideways: everything below or to
  the right moves along and the page grows; dragging back takes the space out again.
- n0te Tablet: writing magnifier ("Schreiblupe"). Write large in the strip at the bottom and the
  frame on the page moves along; also "Mitwandern beim Schreiben" (a setting).
- n0te Tablet: scribble quickly over strokes to delete them.
- n0te Tablet: the "+" at the page edges adds a page below or a side page (tap or drag); boards
  open on their own, endless, with a small overview map.
- n0te Laptop and n0te Tablet: pair and accept invites with the camera. "Mit der Kamera scannen"
  reads the other device's QR code with the webcam (Windows: front or back camera; Linux: V4L2).

### Changed

- Very large pages (2 × 2 m) and big boards stay smooth on Android, n0te Laptop and n0te
  Tablet: only what is in view is drawn. Android draws dense ink from tiles and lets go of pages
  not seen for a while. On Windows and Linux only what changed is rebuilt after a stroke, and it
  is saved in the background.
- Your own page sizes can be up to 5 m a side (was 1.4 m).
- Graphs: editing a row to `a = 3b` makes the curve a(b) = 3b, as typing it does. A row that
  other objects use keeps its sliders.

## [0.33.0] - 2026-11-25

### Added

- Graphs: domains as at school: `f(x) = x², 0 ≤ x ≤ 2`, `… für 0 < x < 2`, `x² (x > 0)`; the
  ends show as a dot (included) or a ring (not included), can be dragged on the graph and set
  under "Definitionsbereich von / bis".
- Graphs: stretch one axis on its own: drag the x or y axis to change only that axis (for
  example y in hundreds and x in ones); on squared paper each axis snaps to its own units.
- Graphs: implicit curves (`x² + y² = 4`, `x·y = 1`), parametric curves (`(cos t, sin t)`,
  `Kurve(…)`), polar curves (`r = 1 + cos θ`) and functions of other letters (`a(b) = 3b`).
- Graphs: an equation of two letters that name nothing yet (`a = 3b`) is drawn as a curve; a
  switch in its row turns it into sliders instead.
- Graphs: handwriting next to a graph goes into it: select it and tap "In den Graphen".
- Android: open PDFs with n0te from other apps ("Open with"): as a new notebook named after the
  file, or inserted into a notebook after the page it was last open at.
- PDF export (tablet and laptop): side pages right after their page or all at the end.

### Changed

- Graphs: division always shows as a fraction (rows, the preview while typing, labels on the
  graph), and exact values like ⅓ as fractions instead of 0.33.
- Holding a straight line selects only that line, even right next to writing; its end grips
  change the length and keep the angle, a clear pull sideways turns it (45° and 15° steps).
- Big selections are much faster: a lasso over a full page, moving, putting down and pasting
  thousands of strokes; dragging a selection stays smooth.

### Fixed

- "An den Laptop" cut off the end of big selections (several pages, wide boards).
- Typing in the graph editor made the view jump to the graph.

## [0.32.1] - 2026-11-24

### Added

- Windows (n0te Laptop and n0te Tablet): automatic updates from this repo's releases. A while
  after start and every few hours n0te looks for a new version, downloads the installer for
  your PC (x64 or ARM64), checks its SHA-256 and installs it at the next start; "Restart" in
  the status bar installs it right away. The installer keeps the programs you chose and starts
  n0te again. Settings → Updates switches it off. A portable copy only says a new version is out.
- Android: updates come from this repo by default (Settings → Updates), no setup needed.

### Changed

- Faster builds: CI checks build in a quick profile, release programs use thin LTO.

## [0.32.0] - 2026-11-24

### Added

- n0te for Windows, x64 and ARM64: **n0te Laptop** (the laptop app, keyboard and mouse) and
  **n0te Tablet** (new, for pen and touch devices), with an installer (no administrator rights,
  pick either or both) and a portable zip.
- n0te Tablet: the Windows pen (pressure, tilt, eraser end, side button, hover; press-and-hold
  right click off on the page; resting palm ignored), the tablet's pen types and palettes,
  eraser (strokes or area), lasso (move, scale, recolour, copy, cut, paste), text tool, laser,
  undo and redo across pages, writing with a finger (setting).
- n0te Tablet: shapes and arrowheads snap when the pen rests (the Android app's recognizers,
  ported to the shared core).
- n0te Tablet: handwriting search with Windows' own recognizer; the touch keyboard opens when
  typing starts.
- Windows: the n0te-sync helper starts at sign-in and keeps notebooks in sync with the apps
  closed; pairing by showing a code / QR code or by pasting another device's code; `n0te://`
  invite links open the join dialog.
- n0te Laptop and n0te Tablet in English as well as German (follows the Windows language;
  Settings → Sprache / Language).
- Android: insert space sideways: put the pen down and drag right, everything to the right
  moves over and the page grows wider if needed; dragging left takes the space out again. The
  first direction the pen moves decides (a small cross marks the spot until it is clear).
- Android: dragging down to insert space works with nothing below too: the page grows, so you
  can keep writing.

### Changed

- One version number for the Android app, n0te Laptop, n0te Tablet and n0te-sync; releases
  are published here on GitHub.

### Known issues

- The Windows programs are new and not code-signed yet (SmartScreen may warn); not yet in n0te
  Tablet: ruler, insert space, the writing magnifier, scribble to delete.

## History before the public release

The Android app's versions up to 0.31.2, condensed (the app was in private use before 0.32.0;
the full German notes are in the app).

### 0.31 · 24 Nov 2026 · Graphs like GeoGebra, keyboard, folders

- "Big" graph view laid out like GeoGebra (algebra panel left, tools on top), the formula is
  typeset while you type, LaTeX input (`\frac`, `\sqrt`, `\pi`), a hardware keyboard types into
  the input line.
- Unknown letters become sliders automatically (`y = m x + c`); the big view shows the paper's
  squares and snaps the graph to them.
- Nicer outline (notebook on top, bigger page pictures, groups with counts, the page in view
  framed red); "⧉ open beside" picks a page by its picture or another notebook.
- Folders as tiles when creating a notebook.

### 0.30 · 24 Nov 2026 · Two notebooks side by side

- Split screen: a second notebook beside the first, or the same one twice; drag a page from
  the outline to the edge to open it beside. The divider snaps at a third, half, two thirds.
- One toolbar for the area touched last; ★ marks the main area for the laptop, laser and
  summoning. The same notebook twice shares every edit and one undo.

### 0.28 – 0.29 · 24 Nov 2026 · An organised library

- Library sidebar with nested folders, coloured tags, pinned notebooks, search, sorting and
  multi-select (move, tag, pin, delete).
- Start page: recently opened, pinned, folders, notebooks in no folder; tiles or list; drag
  notebooks onto folders and tags. Recently edited pages, also from the laptop.
- Outline with page pictures and bookmarks.

### 0.27 · 23 Nov 2026 · Updates from GitHub

- n0te looks for new versions in a GitHub repository's releases, downloads them in the
  background, checks them and asks before installing.

### 0.22 – 0.26 · 23 Nov 2026 · Graphs

- Coordinate systems with function graphs on the page: typed functions (`x^2 - 1`, `2sin x`,
  `|x|`, `√x`), snapping to the paper's squares, a hand-drawn look or ruler-straight.
- Constructions like GeoGebra: points, lines, segments, vectors, circles, polygons, angles,
  conics, sliders, functions with If(…); the GeoGebra tools, an algebra view, commands in
  German and English (Schneide/Intersect, Ableitung/Derivative …), object properties, dragging
  points on the page.
- Roots, extrema, intersections and shaded areas; step-by-step hints while constructing; a math
  keyboard like GeoGebra's. Graphs stay ink: the same on the laptop and in the PDF.
- PDF export keeps every page size (custom formats, lengthened pages, boards).

### 0.21 · 21 Nov 2026 · Find your handwriting

- Search finds handwriting (recognised on the tablet with Google ML Kit, offline after a
  one-time ~20 MB download), typed text, headings and PDF text, tolerant of small reading
  errors, case and umlauts. A hit jumps there and lights up.
- Handwritten headings (lasso → heading) show in the outline.

### 0.17 – 0.20 · 20–21 Nov 2026 · Shapes, arrows, space

- Hold the pen at the end of a stroke: it becomes a clean straight line (snapping at 15° and
  45°), rectangle, square, triangle, polygon, circle or ellipse, even with shaky ends or round
  corners (99–100 % of 200 hand-drawn test shapes each). Keep holding and drag to resize.
- Arrows: a line plus a V at its end becomes a clean arrowhead (hold at the tip).
- Insert space: pen down, drag down, everything below moves and the page grows; PDF pages split
  at the line. Handles to stretch and rotate shapes.

### 0.14 – 0.16 · 20 Nov 2026 · Formats and the writing pad

- Page formats (A3–A6, Letter, square, 16:9 slide, custom size), portrait or landscape, for one
  page or all.
- Writing pad: write large at the bottom of the screen, it lands small in a frame on the page
  and moves along the lines.

### 0.10 – 0.13 · 19–20 Nov 2026 · Images and guests

- Images: insert, move, scale, drag and drop or share from other apps; a page region as image.
- Guests: see them live and where they look, change their rights at any time, remove single
  guests, approval and PIN for new guests, expiry dates; guests can follow the owner, the owner
  can bring guests to their view.

### 0.7 – 0.9 · 19 Nov 2026 · Text, themes, pens

- Text pages and text boxes on the tablet (bold, italic, headings) with LaTeX formulas.
- Pairing with the laptop by QR code; six themes with their own shapes and fonts (Nothing,
  Light, OLED, Ocean, Forest, Sepia); fountain pen options; laser pointer with a trail;
  notebooks reopen where you left off.

### 0.2 – 0.6 · 18–19 Nov 2026 · The beginning

- Library with folders; notebooks with a main column, groups, side pages and boards; paper
  patterns; low-latency ink with palm rejection; pens, eraser, lasso, ruler, undo; PDF import,
  annotation and export.
- Sync with the laptop over iroh (peer to peer, end-to-end encrypted), live sessions, guest
  invites and version history.
