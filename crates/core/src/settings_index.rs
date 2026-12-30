//! Einstellungen as both apps show them (1.0): the start page and eleven areas, every setting
//! with its name, the card it sits in, a sentence about what it does, the choices it offers and
//! the words it is also found by; a few questions people ask ("Hilfe"); and the search over all
//! of it, with synonyms in German and English and the areas' old names ("Stift & Eingabe" still
//! finds the pen). The order here is the order on screen: the apps build their rows from it, so
//! a setting reads the same on the tablet, the laptop and the iPad, and search hits are the very
//! rows of the areas.
//!
//! The apps own the values (each its own store) and decide what shows on their device
//! ([`Entry::on`], plus anything they can't do right now).

/// The start page and the areas, in the order of the list on the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Area {
    Start,
    Devices,
    Cloud,
    Design,
    Bar,
    Pen,
    Finger,
    Recognize,
    Pages,
    View,
    Browser,
    About,
}

/// The headings the areas are grouped under on the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    You,
    Look,
    Writing,
    Notebook,
}

impl Group {
    pub fn name(self, en: bool) -> &'static str {
        match (self, en) {
            (Group::You, false) => "Du",
            (Group::You, true) => "You",
            (Group::Look, false) => "Aussehen",
            (Group::Look, true) => "Look",
            (Group::Writing, false) => "Schreiben",
            (Group::Writing, true) => "Writing",
            (Group::Notebook, false) => "Notizbuch",
            (Group::Notebook, true) => "Notebook",
        }
    }
}

impl Area {
    pub const ALL: [Area; 12] = [Area::Start, Area::Devices, Area::Cloud, Area::Design, Area::Bar, Area::Pen, Area::Finger, Area::Recognize, Area::Pages, Area::View, Area::Browser, Area::About];

    /// A stable id (kept by the apps: the area open last).
    pub fn id(self) -> &'static str {
        match self {
            Area::Start => "start",
            Area::Devices => "devices",
            Area::Cloud => "cloud",
            Area::Design => "design",
            Area::Bar => "bar",
            Area::Pen => "pen",
            Area::Finger => "finger",
            Area::Recognize => "recognize",
            Area::Pages => "pages",
            Area::View => "view",
            Area::Browser => "browser",
            Area::About => "about",
        }
    }

    /// The area for `id`; the ids of 0.53's sections lead to where their settings went.
    pub fn from_id(id: &str) -> Option<Area> {
        Some(match id {
            "start" => Area::Start,
            "devices" | "laptop" => Area::Devices,
            "cloud" => Area::Cloud,
            "design" => Area::Design,
            "bar" | "toolbar" => Area::Bar,
            "pen" | "input" => Area::Pen,
            "finger" => Area::Finger,
            "recognize" | "text" => Area::Recognize,
            "pages" | "paper" => Area::Pages,
            "view" => Area::View,
            "browser" => Area::Browser,
            "about" | "updates" | "diag" | "news" => Area::About,
            _ => return None,
        })
    }

    pub fn name(self, en: bool) -> &'static str {
        match self {
            Area::Start => "Start",
            Area::Devices if !crate::friends::enabled() => if en { "Devices" } else { "Geräte" },
            Area::Devices => if en { "Devices & friends" } else { "Geräte & Freunde" },
            Area::Cloud => "Cloud & Backup",
            Area::Design => if en { "Theme" } else { "Design" },
            Area::Bar => if en { "Bar" } else { "Leiste" },
            Area::Pen => if en { "Pen" } else { "Stift" },
            Area::Finger => if en { "Fingers & gestures" } else { "Finger & Gesten" },
            Area::Recognize => if en { "Recognition" } else { "Erkennen" },
            Area::Pages => if en { "Pages & paper" } else { "Seiten & Papier" },
            Area::View => if en { "View" } else { "Ansicht" },
            Area::Browser => "Browser & Videos",
            Area::About => if en { "About n0te" } else { "Über n0te" },
        }
    }

    /// The heading it stands under (none: the start page and "Über n0te").
    pub fn group(self) -> Option<Group> {
        match self {
            Area::Devices | Area::Cloud => Some(Group::You),
            Area::Design | Area::Bar => Some(Group::Look),
            Area::Pen | Area::Finger | Area::Recognize => Some(Group::Writing),
            Area::Pages | Area::View | Area::Browser => Some(Group::Notebook),
            Area::Start | Area::About => None,
        }
    }

    /// Its icon: a glyph's name in lower case (core `glyphs`, Android `Glyph`): "home",
    /// "laptop", "cloud", "palette", "toolbar", "pen", "hand", "wand", "page", "eye", "globe", "info".
    pub fn icon(self) -> &'static str {
        match self {
            Area::Start => "home",
            Area::Devices => "laptop",
            Area::Cloud => "cloud",
            Area::Design => "palette",
            Area::Bar => "toolbar",
            Area::Pen => "pen",
            Area::Finger => "hand",
            Area::Recognize => "wand",
            Area::Pages => "page",
            Area::View => "eye",
            Area::Browser => "globe",
            Area::About => "info",
        }
    }

    /// What the area was called before 1.0 (the search still finds it by these).
    pub fn old(self) -> &'static [&'static str] {
        match self {
            Area::Start => &[],
            Area::Devices => &["Laptop", "Tablet", "Geräte", "Devices", "Namen", "Names"],
            Area::Cloud => &["Cloud & Backup"],
            Area::Design => &["Design"],
            Area::Bar => &["Werkzeugleiste", "Toolbar", "Leiste anpassen"],
            Area::Pen => &["Stift & Eingabe", "Eingabe", "Pen & input", "Input"],
            Area::Finger => &["Stift & Eingabe", "Seiten & Ansicht", "Eingabe", "Touchpad", "Input"],
            Area::Recognize => &["Stift & Eingabe", "Text & Formeln", "Text & formulas"],
            Area::Pages => &["Papier", "Seiten & Ansicht", "Paper", "Pages & view"],
            Area::View => &["Seiten & Ansicht", "Pages & view"],
            Area::Browser => &["Browser"],
            Area::About => &["Updates", "Diagnose", "Neuigkeiten", "Sprache", "Diagnostics", "What's new", "Language"],
        }
    }

    /// One sentence for the right side while nothing is picked.
    pub fn about(self, en: bool) -> &'static str {
        match (self, en) {
            (Area::Start, false) => "Ist alles in Ordnung? Dann kommt, was du oft brauchst, und was du zuletzt geändert hast.",
            (Area::Start, true) => "Is everything all right? Then what you use often, and what you changed lately.",
            (Area::Devices, false) => "Deine Geräte arbeiten direkt miteinander, ohne Server: koppeln, umbenennen, entfernen.",
            (Area::Devices, true) => "Your devices work straight with each other, without a server: pair, rename, remove.",
            (Area::Cloud, false) => "Abgleichen und Backups über deine eigene Cloud. Mit Wiederherstellungscode Ende zu Ende verschlüsselt; ohne ihn kann mitlesen, wer Zugang zu deinem Cloud-Konto hat.",
            (Area::Cloud, true) => "Sync and backups through your own cloud. End-to-end encrypted with a recovery code; without one, whoever has access to your cloud account can read along.",
            (Area::Design, false) => "Farben, Formen, Schriften und Wörter der ganzen App. Exportierte PDFs bleiben weiß.",
            (Area::Design, true) => "Colours, shapes, faces and words of the whole app. Exported PDFs stay white.",
            (Area::Bar, false) => "Deine Leisten: welche Knöpfe, wo sie sitzen, wann welche kommt.",
            (Area::Bar, true) => "Your bars: which buttons, where they sit, which comes when.",
            (Area::Pen, false) => "Was dein Stift tut, und was seine Tasten tun. Rechts siehst du es live.",
            (Area::Pen, true) => "What your pen does, and what its buttons do. See it live on the right.",
            (Area::Finger, false) => "Was Finger auf der Seite tun: halten, tippen, wischen.",
            (Area::Finger, true) => "What fingers do on the page: hold, tap, swipe.",
            (Area::Recognize, false) => "Was n0te aus deiner Schrift macht: Formen, Pfeile, Text und Formeln.",
            (Area::Recognize, true) => "What n0te makes of your writing: shapes, arrows, text and formulas.",
            (Area::Pages, false) => "Papier und Format für neue Notizbücher, und was eine Seite alles kann.",
            (Area::Pages, true) => "Paper and size for new notebooks, and everything a page can do.",
            (Area::View, false) => "Wie du deine Seiten siehst: Zoom, Zahlen, Karten.",
            (Area::View, true) => "How you see your pages: zoom, numbers, maps.",
            (Area::Browser, false) => "Der Browser neben deinen Notizen, und Videos zum Mitschreiben.",
            (Area::Browser, true) => "The browser beside your notes, and videos to take notes along.",
            (Area::About, false) => "Version, Updates, Neuigkeiten und alles für die Fehlersuche.",
            (Area::About, true) => "Version, updates, what's new and everything for finding bugs.",
        }
    }
}

/// Where a setting exists (bits; [`Entry::on`]).
pub mod on {
    /// The Android app.
    pub const ANDROID: u8 = 1;
    /// n0te Laptop (desktop, no ink).
    pub const LAPTOP: u8 = 2;
    /// n0te Tablet on Windows and Linux (pen).
    pub const TABLET: u8 = 4;
    /// n0te Tablet on the iPad.
    pub const IPAD: u8 = 8;
    pub const ALL: u8 = 15;
    /// The desktop crate's two programs and the iPad.
    pub const DESKTOP: u8 = LAPTOP | TABLET | IPAD;
    /// Where there is a pen.
    pub const PEN: u8 = ANDROID | TABLET | IPAD;
}

/// The seven kinds of rows (r5/Einst5c), and two more things a card can hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// On or off.
    Switch,
    /// Two or three short choices, all visible.
    Segments,
    /// Four or more choices, or long words: a field (or text with ›, as the design says).
    Select,
    /// An exact number in fixed steps.
    Counter,
    /// A topic of its own (›): its own page with the entries whose `parent` it is.
    Next,
    /// Something happens at once.
    Button,
    /// A feeling, not a number: a slider in its own row.
    Slider,
    /// A short text typed in (names, an address): edited on the right side.
    Text,
    /// A piece of its own the app draws (the design picker, the bar editor, the device list …).
    Block,
}

/// One setting (or a piece of a settings page).
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    /// Its id. Where the Android app keeps it under a key, this is that key.
    pub key: &'static str,
    pub area: Area,
    /// The [`Kind::Next`] entry it belongs to ("": the area itself).
    pub parent: &'static str,
    /// The card's title (German, English); "" for a card without a title.
    pub card: (&'static str, &'static str),
    pub name: (&'static str, &'static str),
    /// What it does, one or two sentences (the right side shows it).
    pub help: (&'static str, &'static str),
    pub kind: Kind,
    /// Where it exists ([`on`]).
    pub on: u8,
    /// More words that find it (German and English, spaces between).
    pub words: &'static str,
    /// Its choices: (value, German, English).
    pub choices: &'static [(&'static str, &'static str, &'static str)],
    /// Counters and sliders: lowest, highest, step.
    pub range: (f32, f32, f32),
    /// Counters and sliders: the unit shown after the number ("mm", "%", "s").
    pub unit: &'static str,
}

impl Entry {
    pub fn name(&self, en: bool) -> &'static str {
        if en { self.name.1 } else { self.name.0 }
    }
    pub fn card(&self, en: bool) -> &'static str {
        if en { self.card.1 } else { self.card.0 }
    }
    pub fn help(&self, en: bool) -> &'static str {
        if en { self.help.1 } else { self.help.0 }
    }
    /// The name of the choice `value` (None: it isn't one).
    pub fn choice(&self, value: &str, en: bool) -> Option<&'static str> {
        self.choices.iter().find(|c| c.0 == value).map(|c| if en { c.2 } else { c.1 })
    }
    /// Where it is, as the search shows it: "Stift › Tasten am Stift", "Stift › Bleistift".
    pub fn path(&self, en: bool) -> String {
        let second = if !self.parent.is_empty() { entry(self.parent).map_or("", |p| p.name(en)) } else { self.card(en) };
        if second.is_empty() { self.area.name(en).to_string() } else { format!("{} › {second}", self.area.name(en)) }
    }
    pub fn exists_on(&self, platform: u8) -> bool {
        self.on & platform != 0 && (self.key != "friends" || crate::friends::enabled())
    }
}

const NONE: &[(&str, &str, &str)] = &[];
const NO_RANGE: (f32, f32, f32) = (0.0, 0.0, 0.0);

/// The pen's buttons and eraser end (Android PenButtons.CHOICES, desktop tablet BARREL).
pub const PEN_ACTIONS: &[(&str, &str, &str)] = &[("erase", "Radieren", "Erase"), ("mark", "Markieren", "Mark"), ("select", "Auswählen", "Select"), ("laser", "Laserpointer", "Laser pointer"), ("none", "Nichts", "Nothing")];

/// "Design in der Nacht": the apps offer every design; these are the ones the core knows of
/// (the default first).
pub const NIGHT_DESIGNS: &[(&str, &str, &str)] = &[("night", "Nacht", "Night"), ("oled", "OLED", "OLED"), ("nothing", "Nothing", "Nothing")];

macro_rules! e {
    ($key:literal, $area:ident, $parent:literal, ($cd:literal, $ce:literal), ($nd:literal, $ne:literal), ($hd:literal, $he:literal), $kind:ident, $on:expr, $words:literal) => {
        Entry { key: $key, area: Area::$area, parent: $parent, card: ($cd, $ce), name: ($nd, $ne), help: ($hd, $he), kind: Kind::$kind, on: $on, words: $words, choices: NONE, range: NO_RANGE, unit: "" }
    };
    ($key:literal, $area:ident, $parent:literal, ($cd:literal, $ce:literal), ($nd:literal, $ne:literal), ($hd:literal, $he:literal), $kind:ident, $on:expr, $words:literal, choices = $choices:expr) => {
        Entry { key: $key, area: Area::$area, parent: $parent, card: ($cd, $ce), name: ($nd, $ne), help: ($hd, $he), kind: Kind::$kind, on: $on, words: $words, choices: $choices, range: NO_RANGE, unit: "" }
    };
    ($key:literal, $area:ident, $parent:literal, ($cd:literal, $ce:literal), ($nd:literal, $ne:literal), ($hd:literal, $he:literal), $kind:ident, $on:expr, $words:literal, range = $range:expr, unit = $unit:literal) => {
        Entry { key: $key, area: Area::$area, parent: $parent, card: ($cd, $ce), name: ($nd, $ne), help: ($hd, $he), kind: Kind::$kind, on: $on, words: $words, choices: NONE, range: $range, unit: $unit }
    };
}

use on::{ALL, ANDROID, DESKTOP, IPAD, LAPTOP, PEN, TABLET};

/// Every setting, in the order the areas show them.
pub const ENTRIES: &[Entry] = &[
    // --- Geräte & Freunde ------------------------------------------------------------------------
    e!("devices", Devices, "", ("", ""), ("Deine Geräte", "Your devices"), ("Alle deine Geräte: was dort gerade offen ist und ob alles abgeglichen ist. Antippen: umbenennen, anklopfen, dort öffnen, hier weitermachen, entfernen.", "All your devices: what is open there and whether everything is in sync. Tap one to rename it, knock, open something there, go on here, or remove it."), Block, ALL, "gerät geräte laptop tablet ipad gekoppelt verbunden online status device devices paired"),
    e!("pair", Devices, "", ("", ""), ("Gerät dazu", "Add a device"), ("Koppelt ein weiteres Gerät: QR-Code scannen, Code einfügen oder an das Tablet schicken. Danach gleichen sie sich direkt ab, ohne Server.", "Pairs another device: scan the QR code, paste a code or send it to the tablet. Then they sync straight away, without a server."), Block, ALL, "koppeln koppel qr code scannen pair pairing verbinden connect hinzufügen"),
    e!("together", Devices, "", ("Was überall gleich ist", "What is the same everywhere"), ("Überall gleich oder je Gerät", "The same everywhere or per device"), ("Ob Design, Leisten, Stift, Seiten und Browser auf allen deinen Geräten gleich sind. Einzelne Einstellungen kannst du rechts unter „Gilt für“ anders halten.", "Whether design, bars, pen, pages and browser are the same on all your devices. Single settings can differ: “Applies to” on the right."), Block, ALL, "überall gleich je gerät abgleichen sync settings weitermachen kopieren einfügen zwischenablage zusammenarbeit continue clipboard handoff"),
    e!("friends", Devices, "", ("", ""), ("Freunde", "Friends"), ("Menschen, mit denen du schreibst und Notizbücher teilst. Kein Konto, kein Server von n0te: nur ihr könnt lesen, was ihr schickt.", "People you write to and share notebooks with. No account, no n0te server: only you can read what you send."), Block, ALL, "freunde freund chat nachricht gruppe zettel teilen relay drive sofort lesebestätigung online friends messages"),
    e!("person_name", Devices, "", ("Namen", "Names"), ("Dein Name", "Your name"), ("Leute, mit denen du teilst, sehen ihn: Gäste, Besitzer geteilter Notizbücher, Einladungen. Deine eigenen Geräte sehen den Gerätenamen.", "People you share with see it: guests, owners of shared notebooks, invitations. Your own devices see the device's name."), Text, ALL, "name ich profil person profile"),
    e!("display_name", Devices, "", ("Namen", "Names"), ("Name dieses Geräts", "This device's name"), ("So heißt dieses Gerät auf deinen anderen Geräten.", "What your other devices call this one."), Text, ALL, "gerätename device name umbenennen rename"),
    e!("guest_frames", Devices, "", ("Wer was sehen darf", "Who sees what"), ("Zeigen, wo Gäste hinschauen", "Show where guests look"), ("Ein Rahmen mit Namen zeigt, welchen Teil der Seite ein Gast gerade sieht.", "A frame with a name shows which part of the page a guest is looking at."), Switch, ALL, "gäste gast rahmen guests frame privat privacy"),
    e!("share_view", Devices, "", ("Wer was sehen darf", "Who sees what"), ("Gäste sehen, wo ich hinschaue", "Guests see where I look"), ("Deine Gäste sehen einen Rahmen um den Teil der Seite, den du gerade ansiehst.", "Your guests see a frame around the part of the page you are looking at."), Switch, ALL, "gäste gast rahmen guests frame privat privacy"),
    e!("remote_frame", Devices, "", ("Wer was sehen darf", "Who sees what"), ("Ansicht meiner anderen Geräte zeigen", "Show the view of my other devices"), ("Arbeitest du auf zwei Geräten im selben Notizbuch, zeigt ein Rahmen, was das andere gerade sieht.", "Working on two devices in the same notebook, a frame shows what the other one is looking at."), Switch, ALL, "rahmen live laptop tablet frame"),
    // --- Cloud & Backup --------------------------------------------------------------------------
    e!("cloud", Cloud, "", ("", ""), ("Cloud verbinden", "Connect a cloud"), ("Google Drive, OneDrive, iCloud Drive oder ein Ordner: abgleichen und sichern. Auf Wunsch schützt ein Wiederherstellungscode alles Ende zu Ende. Ohne Cloud gleichen sich deine Geräte direkt ab.", "Google Drive, OneDrive, iCloud Drive or a folder: sync and back up. If you like, a recovery code protects everything end to end. Without a cloud your devices sync directly."), Block, ALL, "cloud drive google onedrive icloud ordner folder abgleichen sync backup sichern sicherung wiederherstellen restore code wiederherstellungscode recovery testmodus trennen disconnect"),
    e!("cloud_sync", Cloud, "", ("", ""), ("Über die Cloud abgleichen", "Sync through the cloud"), ("Deine Geräte bekommen Änderungen auch, wenn sie sich nie direkt erreichen.", "Your devices get changes even when they never reach each other directly."), Block, ALL, "abgleichen sync synchronisieren"),
    e!("cloud_backup", Cloud, "", ("", ""), ("Backups", "Backups"), ("Stände zum Zurückholen: nach einem verlorenen Gerät oder einem Update, das etwas kaputt gemacht hat. Auch vor jedem Update, wenn du willst.", "Versions to go back to: after losing a device or an update that broke something. Before every update too, if you like."), Block, ALL, "backup sicherung sichern wiederherstellen restore vor update"),
    e!("cloud_blobs", Cloud, "", ("", ""), ("PDFs und Bilder mit hochladen", "Upload PDFs and pictures too"), ("Für vollständige Backups. Aus: nur deine Schrift und Seiten.", "For complete backups. Off: only your writing and pages."), Block, ALL, "pdf bilder pictures upload"),
    e!("cloud_code", Cloud, "", ("", ""), ("Wiederherstellungscode", "Recovery code"), ("Eingeschaltet kann deine Cloud-Daten nur noch lesen, wer eines deiner Geräte oder den Code hat. Ohne ihn sind sie auf einem neuen Gerät dann nicht zu öffnen: bewahre ihn gut auf.", "Switched on, only someone with one of your devices or the code can read your cloud data. A new device can't open it without the code then: keep it safe."), Block, ALL, "code schlüssel key passwort password entsperren unlock"),
    // --- Design ----------------------------------------------------------------------------------
    e!("theme", Design, "", ("", ""), ("Design wählen", "Choose a theme"), ("Jedes Design ändert Farben, Formen, Schriften und manche Wörter der ganzen App.", "Every theme changes colours, shapes, faces and some words of the whole app."), Block, ALL, "design farbe farben theme thema aussehen look dunkel hell dark light nothing sepia kreidetafel weihnachten"),
    e!("plain_first", Design, "", ("Lesen", "Reading"), ("Lesbarkeit zuerst", "Readability first"), ("n0tes eigene Wörter und gut lesbare Schriften in jedem Design. Farben und Formen bleiben, wie das Design sie will.", "n0te's own words and readable faces in every theme. Colours and shapes stay as the theme wants them."), Switch, ALL, "lesbar lesbarkeit schrift schriften font fonts readable plain einfach"),
    e!("decor_show", Design, "", ("Lesen", "Reading"), ("Dekorationen", "Decorations"), ("Schnee, Lichter, Sterne … mancher Designs hinter der Bibliothek.", "Snow, lights, stars … of some themes behind the library."), Switch, ALL, "deko dekoration schnee sterne snow stars"),
    e!("decor_motion", Design, "", ("Lesen", "Reading"), ("Dekorationen bewegen sich", "Decorations move"), ("Aus: sie stehen still und sparen etwas Akku.", "Off: they hold still and save a little battery."), Switch, ALL, "deko bewegung animation akku battery motion"),
    e!("sounds_on", Design, "", ("Lesen", "Reading"), ("Töne", "Sounds"), ("Kleine Töne beim Tippen, Umschalten und Merken, wie das Design sie hat. Aus: n0te bleibt still.", "Small sounds when tapping, switching and keeping something, as the theme has them. Off: n0te stays silent."), Switch, ALL, "töne ton klang klänge sound sounds klick click audio leise"),
    e!("folder_designs", Design, "", ("Wann welches Design", "Which theme when"), ("Eigenes Design je Ordner", "A theme per folder"), ("Die Notizbücher eines Ordners und seine Ansicht in der Bibliothek öffnen in seinem Design. Unterordner nehmen das ihres Ordners.", "A folder's notebooks and its view in the library open in its theme. Subfolders take their folder's."), Switch, ALL, "ordner design je ordner folder theme per folder fach"),
    e!("folder_design_list", Design, "", ("Wann welches Design", "Which theme when"), ("Ordner und ihre Designs", "Folders and their themes"), ("Welcher Ordner in welchem Design erscheint.", "Which folder shows in which theme."), Next, ALL, "ordner design liste folders"),
    e!("folder_design_block", Design, "folder_design_list", ("", ""), ("Ordner", "Folders"), ("Jeder Ordner mit seinem Design; „Wie überall“ nimmt das gewählte (oder das des Ordners darüber).", "Every folder with its theme; “As everywhere” takes the chosen one (or that of the folder above)."), Block, ALL, "ordner"),
    e!("day_night", Design, "", ("Wann welches Design", "Which theme when"), ("Tag und Nacht", "Day and night"), ("Am Tag das gewählte Design, in der Nacht ein zweites. Ein Design, das schwer lesbar ist, zeigt n0te nie: dann bleibt das gewählte.", "By day the chosen theme, at night a second one. n0te never shows a theme that is hard to read: then the chosen one stays."), Switch, ALL, "tag nacht dunkel hell automatisch abends sonnenuntergang day night dark auto"),
    e!("night_design", Design, "", ("Wann welches Design", "Which theme when"), ("Design in der Nacht", "Theme at night"), ("Welches Design n0te in der Nacht zeigt.", "Which theme n0te shows at night."), Select, ALL, "nacht design dunkel night", choices = NIGHT_DESIGNS),
    e!("night_when", Design, "", ("Wann welches Design", "Which theme when"), ("Nacht ist", "Night is"), ("Von Sonnenuntergang bis Sonnenaufgang (ungefähr, aus der Zeitzone, ohne deinen Standort) oder zu festen Zeiten.", "From sunset to sunrise (roughly, from the time zone, without your location) or at fixed times."), Segments, ALL, "sonne sonnenuntergang zeiten uhr sun sunset times", choices = &[("sun", "Sonne", "Sun"), ("fixed:420-1140", "19–7 Uhr", "7 pm–7 am"), ("fixed:360-1320", "22–6 Uhr", "10 pm–6 am")]),
    e!("workshop", Design, "", ("Eigenes Design", "Your own theme"), ("Werkstatt", "Workshop"), ("Gestalte eine Kopie des Designs: Farben, Ecken, Schriften, Wörter, Hintergrund, Symbole, Bewegung und Töne, mit Vorschau. Das Original bleibt, wie es ist.", "Shape a copy of the theme: colours, corners, faces, words, backdrop, icons, motion and sounds, with a preview. The original stays as it is."), Button, ALL, "werkstatt editor anpassen gestalten bearbeiten kopie ecken schriften wörter hintergrund workshop customise edit"),
    e!("design_own", Design, "", ("Eigenes Design", "Your own theme"), ("Mit KI gestalten", "Make one with an AI"), ("Beschreib einer KI, wie n0te aussehen soll. Sie schreibt eine kleine Design-Datei, die du hier einfügst, aus der Zwischenablage oder als Datei. Teilen, kopieren und löschen kannst du sie an ihrer Karte.", "Describe to an AI how n0te should look. It writes a small theme file you paste here, from the clipboard or as a file. Share, copy and delete it on its card."), Block, ALL, "ki ai chatgpt claude eigenes design datei file zwischenablage clipboard teilen share importieren import"),
    // --- Leiste ----------------------------------------------------------------------------------
    // 1.0 (pkg L): the bars are built in the editor (core bars.rs); here its entries.
    e!("toolbar", Bar, "", ("Deine Leisten", "Your bars"), ("Leisten bearbeiten", "Edit bars"), ("Knöpfe hineinziehen, umordnen und herausnehmen, Fächer und Abläufe, wo die Leiste sitzt und wie groß sie ist. Im Notizbuch auch: eine freie Stelle der Leiste halten.", "Drag buttons in, reorder and take them out, drawers and sequences, where the bar sits and how big it is. In a notebook too: hold a free spot of the bar."), Block, ALL, "leiste leisten toolbar knöpfe buttons werkzeuge tools reihenfolge order anpassen fach ablauf andocken schweben"),
    e!("bar_rules", Bar, "", ("Wann welche Leiste", "Which bar when"), ("Regeln", "Rules"), ("Im Ordner, beim Präsentieren, im geteilten Bildschirm oder beim Tippen wechselt n0te die Leiste von selbst.", "In a folder, while presenting, in split screen or while typing n0te switches the bar by itself."), Block, ALL, "regel regeln rules ordner präsentieren geteilt tippen wechseln automatisch"),
    e!("tool_fill", Bar, "", ("Farben", "Colours"), ("Farbe in eine Fläche ziehen füllt sie", "Dragging a colour into a shape fills it"), ("Zieh eine Farbe aus der Leiste in eine umrandete Fläche. Fläche oder Schraffur stellst du im Farbmenü ein.", "Drag a colour from the bar into an outlined shape. Tint or hatching is in the colour menu."), Switch, PEN, "füllen fill eimer bucket schraffur hatch"),
    e!("bars_scope", Bar, "", ("Teilen", "Sharing"), ("Leisten gelten", "Bars apply"), ("Auf allen deinen Geräten dieselben Leisten, oder nur auf diesem.", "The same bars on all your devices, or only on this one."), Segments, ALL, "geräte gleich überall nur dieses devices same", choices = &[("all", "Überall", "Everywhere"), ("device", "Nur hier", "Only here")]),
    e!("bar_share", Bar, "", ("Teilen", "Sharing"), ("Leiste teilen", "Share a bar"), ("Die Leiste in Gebrauch als kleine Datei, für dich oder andere.", "The bar in use as a small file, for you or others."), Button, ALL, "teilen share datei export leiste"),
    e!("bar_load", Bar, "", ("Teilen", "Sharing"), ("Leiste laden", "Load a bar"), ("Eine geteilte Leiste aus einer Datei hinzufügen.", "Add a shared bar from a file."), Button, ALL, "laden load import datei öffnen leiste"),
    // --- Stift -----------------------------------------------------------------------------------
    e!("pen_id", Pen, "", ("", ""), ("Dieser Stift", "This pen"), ("Der Stift, den n0te gerade sieht. Gib ihm einen Namen, dann erkennst du ihn wieder.", "The pen n0te sees right now. Give it a name to know it again."), Text, PEN, "stift pen stylus name"),
    e!("pen_button", Pen, "", ("Seine Tasten", "Its buttons"), ("Stifttaste 1", "Pen button 1"), ("Solange du die Taste drückst, tut die Spitze das. Loslassen, und du schreibst weiter.", "While you hold the button, the tip does this. Let go and you write on."), Select, PEN, "taste knopf button seitentaste barrel radieren erase", choices = PEN_ACTIONS),
    e!("pen_button2", Pen, "", ("Seine Tasten", "Its buttons"), ("Stifttaste 2", "Pen button 2"), ("Die zweite Taste, wenn dein Stift eine hat. Solange du sie drückst, tut die Spitze das.", "The second button, if your pen has one. While you hold it, the tip does this."), Select, PEN, "taste knopf button zweite second", choices = PEN_ACTIONS),
    e!("pen_eraser_end", Pen, "", ("Seine Tasten", "Its buttons"), ("Radierer-Ende", "Eraser end"), ("Das andere Ende mancher Stifte. Umgedreht tut der Stift das.", "The other end of some pens. Turned round, the pen does this."), Select, PEN, "radierer radiergummi gummi eraser ende end", choices = PEN_ACTIONS),
    e!("pen_only", Pen, "", ("Beim Schreiben", "While writing"), ("Nur der Stift zeichnet", "Only the pen draws"), ("Finger verschieben und zoomen, zeichnen nie. Gilt beim Öffnen eines Notizbuchs, im Notizbuch schaltest du es mit der Hand in der Leiste.", "Fingers move and zoom, they never draw. Applies when a notebook opens; inside, the hand in the bar switches it."), Switch, ANDROID, "finger zeichnen nur stift handflächen touch"),
    e!("finger_draws", Pen, "", ("Beim Schreiben", "While writing"), ("Mit dem Finger schreiben", "Write with a finger"), ("Für Geräte ohne Stift: ein Finger schreibt wie der Stift, zwei verschieben und zoomen.", "For devices without a pen: one finger writes like the pen, two move and zoom."), Switch, TABLET | IPAD, "finger schreiben touch ohne stift"),
    e!("hover_cursor", Pen, "", ("Beim Schreiben", "While writing"), ("Punkt unter dem Stift zeigen", "Show a dot under the pen"), ("Ein kleiner Kreis zeigt, wo der schwebende Stift aufsetzen wird.", "A small circle shows where the hovering pen will touch down."), Switch, ANDROID, "punkt kreis cursor vorschau schweben hover"),
    e!("write_flow", Pen, "", ("Beim Schreiben", "While writing"), ("Seite wandert beim Schreiben mit", "The page moves along as you write"), ("Hineingezoomt: setzt du den Stift im markierten Streifen rechts ab, rückt die Seite weiter, am Rand eine Zeile tiefer.", "Zoomed in: put the pen down in the marked strip on the right and the page moves on, at the edge one line down."), Switch, PEN, "mitwandern wandern schreiben flow zeile"),
    e!("palm_mm", Pen, "", ("Beim Schreiben", "While writing"), ("Handballen ignorieren ab", "Ignore the palm from"), ("Größere Berührungen hält n0te für deinen Handballen und tut nichts damit.", "n0te takes larger touches for your palm and does nothing with them."), Counter, ANDROID, "handballen hand palm ballen ignorieren", range = (15.0, 50.0, 1.0), unit = "mm"),
    e!("pencil", Pen, "", ("Stifte", "Pens"), ("Bleistift", "Pencil"), ("Wie der Bleistift aussieht: rau oder glatt, weich oder gleichmäßig, wie deckend.", "How the pencil looks: rough or smooth, soft or even, how opaque."), Next, PEN, "bleistift pencil körnung weich deckkraft"),
    e!("pencil_grain", Pen, "pencil", ("Bleistift", "Pencil"), ("Körnung", "Grain"), ("Links glatt, rechts rau: viel Papier sichtbar.", "Left smooth, right rough: much paper shows."), Slider, ANDROID, "körnung rau glatt grain rough", range = (0.0, 1.0, 0.05), unit = "%"),
    e!("pencil_softness", Pen, "pencil", ("Bleistift", "Pencil"), ("Weiche Kante", "Soft edge"), ("Links gleichmäßig, rechts weicher Rand mit dunklem Kern bei Druck.", "Left even, right a soft edge with a dark core under pressure."), Slider, ANDROID, "weich kante soft edge", range = (0.0, 1.0, 0.05), unit = "%"),
    e!("pencil_opacity", Pen, "pencil", ("Bleistift", "Pencil"), ("Deckkraft", "Opacity"), ("Wie deckend neue Bleistiftstriche sind.", "How opaque new pencil strokes are."), Slider, PEN, "deckkraft deckend opacity transparent", range = (0.3, 1.0, 0.05), unit = "%"),
    e!("laser", Pen, "", ("Stifte", "Pens"), ("Laserpointer", "Laser pointer"), ("Farbe, Größe und Spur des Laserpointers. Deine anderen Geräte und Gäste sehen ihn so (ältere Versionen: rot).", "Colour, size and trail of the laser pointer. Your other devices and guests see it like this (older versions: red)."), Next, ALL, "laser zeiger pointer spur trail präsentieren"),
    e!("laser_look", Pen, "laser", ("Laserpointer", "Laser pointer"), ("Aussehen", "Look"), ("Farbe, Größe und Spur.", "Colour, size and trail."), Block, ALL, "laser farbe größe spur"),
    e!("pen_test", Pen, "", ("", ""), ("Stift-Test", "Pen test"), ("Schreib, schwebe und drück die Tasten: die Anzeige zeigt, was dein Stift tut, darunter schreibst du auf einer echten Seite. „Alle Messwerte“ zeigt alles, was der Stift meldet.", "Write, hover and press the buttons: the display shows what your pen does, below it you write on a real page. “All readings” shows everything the pen reports."), Block, PEN, "test stift testen messwerte druck neigung pressure tilt diagnose"),
    // --- Finger & Gesten ---------------------------------------------------------------------------
    e!("hold_menu", Finger, "", ("Halten", "Holding"), ("Finger halten", "Holding a finger"), ("Hältst du einen Finger auf die Seite, kommt das: eine Karte mit großen Kacheln, eine Leiste am Finger oder ein Ring zum Ziehen.", "Hold a finger on the page and this comes: a card with big tiles, a bar at the finger or a ring to drag."), Select, PEN, "halten finger menü hold karte leiste ring einfügen paste", choices = &[("card", "Karte", "Card"), ("bar", "Leiste", "Bar"), ("ring", "Ring", "Ring")]),
    e!("hold_tiles", Finger, "", ("Halten", "Holding"), ("Kacheln und Vorschau", "Tiles and preview"), ("Welche Kacheln kommen, in welcher Reihenfolge, und ob auch der Stift halten darf. Ausprobieren auf der Vorschau.", "Which tiles come, in which order, and whether the pen may hold too. Try it on the preview."), Next, PEN, "kacheln tiles halten hold reihenfolge"),
    e!("hold_settings", Finger, "hold_tiles", ("", ""), ("Finger halten", "Holding a finger"), ("Karte, Leiste oder Ring, die Kacheln und ihre Reihenfolge.", "Card, bar or ring, the tiles and their order."), Block, PEN, "halten hold kacheln"),
    e!("double_tap", Finger, "", ("Tippen und Wischen", "Tapping and swiping"), ("Doppeltippen passt die Seite ein", "Double tap fits the page"), ("Zweimal mit dem Finger tippen: die Seite füllt die Breite.", "Tap twice with a finger: the page fills the width."), Switch, ANDROID, "doppeltippen doppelt tippen double tap zoom"),
    e!("handle_hold_ms", Finger, "", ("Tippen und Wischen", "Tapping and swiping"), ("Plus-Knopf bestätigen", "Confirm the plus button"), ("Halten, bis sich der Ring um das Plus schließt: verhindert versehentliche Seiten. Sofort: Antippen genügt.", "Hold until the ring around the plus closes: no pages by accident. At once: a tap is enough."), Select, ANDROID, "plus knopf neue seite halten hold", choices = &[("0", "Sofort", "At once"), ("300", "0,3 s", "0.3 s"), ("500", "0,5 s", "0.5 s"), ("800", "0,8 s", "0.8 s"), ("1200", "1,2 s", "1.2 s")]),
    e!("lock_momentum", Finger, "", ("Tippen und Wischen", "Tapping and swiping"), ("Schwung bei Seitensperre", "Momentum with the page lock"), ("Gesperrt und hineingezoomt: Wischen gleitet innerhalb der Seite weiter.", "Locked and zoomed in: a swipe glides on within the page."), Switch, ANDROID, "schwung sperre gleiten momentum lock"),
    e!("momentum", Finger, "", ("Tippen und Wischen", "Tapping and swiping"), ("Schwung", "Momentum"), ("Die Seiten gleiten nach dem Wischen weiter, mit Finger, Maus oder Touchpad; ein Tipp hält sie an.", "The pages glide on after a swipe with a finger, the mouse or the touchpad; a tap stops them."), Switch, DESKTOP, "schwung touchpad wischen gleiten momentum scroll"),
    // 1.0 (pkg L): gestures (core bars::GESTURES), the same rows as in the bar editor.
    e!("gesture_two", Finger, "", ("Gesten", "Gestures"), ("Mit zwei Fingern tippen", "Tap with two fingers"), ("Zwei Finger kurz zugleich auf die Seite.", "Two fingers briefly on the page at once."), Select, ALL, "zwei finger tippen geste rückgängig undo gesture", choices = crate::bars::GESTURE_ACTIONS),
    e!("gesture_three", Finger, "", ("Gesten", "Gestures"), ("Mit drei Fingern tippen", "Tap with three fingers"), ("Drei Finger kurz zugleich auf die Seite.", "Three fingers briefly on the page at once."), Select, ALL, "drei finger tippen geste wiederholen redo gesture", choices = crate::bars::GESTURE_ACTIONS),
    e!("gesture_pen", Finger, "", ("Gesten", "Gestures"), ("Mit dem Stift doppelt tippen", "Double tap with the pen"), ("Zweimal kurz mit der Stiftspitze auf dieselbe Stelle, beim iPad der Doppeltipp am Apple Pencil. Die zwei Punkte bleiben nicht stehen.", "Tap the same spot twice quickly with the pen tip; on the iPad the Apple Pencil's double tap. The two dots don't stay."), Select, PEN, "stift doppelt tippen pencil double tap letztes werkzeug geste", choices = crate::bars::GESTURE_ACTIONS),
    e!("left_handed", Finger, "", ("Gesten", "Gestures"), ("Für Linkshänder spiegeln", "Mirror for left-handed people"), ("Die Leiste läuft von rechts nach links, Links und Rechts tauschen.", "The bar runs from right to left, left and right swap."), Switch, ALL, "linkshänder links hand spiegeln mirror left handed"),
    // --- Erkennen --------------------------------------------------------------------------------
    e!("shapes", Recognize, "", ("Beim Schreiben", "While writing"), ("Formen erkennen", "Recognise shapes"), ("Am Strichende still halten: aus Linie, Kreis, Rechteck … wird eine saubere Form.", "Hold still at the end of a stroke: a line, circle, rectangle … becomes a clean shape."), Switch, ANDROID, "formen kreis linie rechteck shapes circle gerade"),
    e!("arrows", Recognize, "", ("Beim Schreiben", "While writing"), ("Pfeile erkennen", "Recognise arrows"), ("Eine Spitze an ein Linienende zeichnen und still halten: wird eine saubere Pfeilspitze.", "Draw a head at the end of a line and hold still: it becomes a clean arrowhead."), Switch, ANDROID, "pfeil pfeile spitze arrow arrows"),
    e!("scribble_erase", Recognize, "", ("Beim Schreiben", "While writing"), ("Wegkritzeln löscht", "Scribbling out erases"), ("Schnelles Zickzack über Striche löscht sie (nicht mit dem Textmarker).", "A quick zigzag over strokes erases them (not with the marker)."), Switch, ANDROID, "kritzeln wegkritzeln zickzack durchstreichen scribble"),
    e!("handwriting_search", Recognize, "", ("Lesen", "Reading"), ("Handschrift durchsuchbar", "Searchable handwriting"), ("n0te liest deine Schrift auf dem Gerät, offline, damit du sie suchen kannst: in der Gliederung und auf dem Laptop. Lädt die Erkennung einmal (etwa 20 MB, über WLAN).", "n0te reads your handwriting on the device, offline, so you can search it: in the outline and on the laptop. Loads the recogniser once (about 20 MB, over Wi-Fi)."), Switch, ANDROID, "handschrift suchen suche ocr erkennung text lesen search"),
    e!("formula_reader", Recognize, "", ("Lesen", "Reading"), ("Formel-Leser", "Formula reader"), ("Liest handgeschriebene Formeln als LaTeX, auf dem Gerät selbst: ohne Laptop, ohne Internet, ohne Konto. Einmal laden, danach offline.", "Reads handwritten formulas as LaTeX, on the device itself: no laptop, no internet, no account. Load it once, then offline."), Button, ANDROID, "formel formeln latex mathe math lesen leser laden entfernen"),
    e!("formula_ui", Recognize, "", ("Lesen", "Reading"), ("Formeln lesen", "Reading formulas"), ("Handgeschriebene Formeln als LaTeX lesen.", "Read handwritten formulas as LaTeX."), Block, DESKTOP, "formel formeln latex mathe math lesen"),
    e!("formula_center", Recognize, "", ("Formeln", "Formulas"), ("Formeln zentrieren", "Centre formulas"), ("Eine Zeile nur mit $$…$$ und Formelblöcke stehen in der Mitte.", "A line with only $$…$$ and formula blocks sit in the middle."), Switch, ALL, "formel zentrieren mitte center latex"),
    e!("formula_tex", Recognize, "", ("Formeln", "Formulas"), ("Formeln setzen mit", "Typeset formulas with"), ("Eingebaut: funktioniert ohne Installation. Installiertes LaTeX (TeX Live, MiKTeX) muss auf diesem Computer installiert sein.", "Built in: works without installing anything. Installed LaTeX (TeX Live, MiKTeX) must be installed on this computer."), Select, LAPTOP | TABLET, "latex tex miktex texlive setzen", choices = &[("0", "Eingebaut", "Built in"), ("1", "Installiertes LaTeX", "Installed LaTeX")]),
    // --- Seiten & Papier ---------------------------------------------------------------------------
    e!("paper", Pages, "", ("Neue Notizbücher", "New notebooks"), ("Papier", "Paper"), ("Für neue Notizbücher; ein Notizbuch behält sein Papier für neue Seiten.", "For new notebooks; a notebook keeps its paper for new pages."), Select, ALL, "papier kästchen linien punkte leer cornell paper grid lines dots raster", choices = &[("blank", "Leer", "Blank"), ("lines", "Linien", "Lines"), ("grid", "Kästchen", "Grid"), ("dots", "Punkte", "Dots"), ("cornell", "Cornell", "Cornell")]),
    e!("spacing", Pages, "", ("Neue Notizbücher", "New notebooks"), ("Abstand", "Spacing"), ("Wie groß die Kästchen sind, wie weit Linien und Punkte auseinander liegen.", "How big the squares are, how far apart lines and dots are."), Slider, ALL, "kästchengröße linienabstand punktabstand abstand größe spacing size", range = (8.0, 40.0, 0.5), unit = "mm"),
    e!("format", Pages, "", ("Neue Notizbücher", "New notebooks"), ("Format", "Page size"), ("Für neue Notizbücher. Jede Seite lässt sich später drehen oder ändern: auf ihre Seitenzahl tippen.", "For new notebooks. Every page can be turned or changed later: tap its page number."), Next, ALL, "format größe a4 a5 letter hoch quer size portrait landscape eigene maße mm"),
    e!("format_picker", Pages, "format", ("", ""), ("Format", "Page size"), ("A4, A5, Letter, Quadrat, 16:9 oder eigene Maße, hoch oder quer.", "A4, A5, Letter, square, 16:9 or a size of your own, portrait or landscape."), Block, ALL, "format"),
    e!("side_pages", Pages, "", ("Seiten", "Pages"), ("Seitenblätter links und rechts", "Side pages left and right"), ("Neben jede Seite weitere Blätter legen.", "Lay more sheets beside every page."), Switch, ANDROID, "seitenblätter seite neben side pages"),
    e!("handles", Pages, "", ("Seiten", "Pages"), ("Plus-Knöpfe an der Seite", "Plus buttons at the page"), ("Neue Seite links, rechts und unten.", "A new page left, right and below."), Switch, ANDROID, "plus knöpfe neue seite handles"),
    e!("boards", Pages, "", ("Seiten", "Pages"), ("Boards (unendliche Fläche)", "Boards (endless space)"), ("Im Plus-Menü anbieten.", "Offer them in the plus menu."), Switch, ANDROID, "board boards unendlich whiteboard fläche"),
    e!("groups", Pages, "", ("Seiten", "Pages"), ("Gruppen", "Groups"), ("Seiten zu einklappbaren Gruppen zusammenfassen.", "Put pages into groups that fold."), Switch, ANDROID, "gruppen gruppe kapitel groups"),
    e!("pdf_chapters", Pages, "", ("Seiten", "Pages"), ("Inhaltsverzeichnis von PDFs übernehmen", "Take over the table of contents of PDFs"), ("Beim Import werden Kapitel zu Gruppen, einseitige Kapitel zu Seitentiteln.", "On import chapters become groups, one-page chapters page titles."), Switch, ALL, "pdf kapitel inhaltsverzeichnis import chapters toc"),
    e!("page_gap_v", Pages, "", ("Abstände", "Spacing"), ("Zwischen Seiten (unten)", "Between pages (below)"), ("Wie weit die Seiten untereinander auseinander liegen.", "How far apart the pages below each other are."), Slider, ALL, "abstand abstände zwischen seiten gap", range = (8.0, 120.0, 1.0), unit = "mm"),
    e!("page_gap_h", Pages, "", ("Abstände", "Spacing"), ("Zu Seitenblättern (seitlich)", "To side pages (beside)"), ("Wie weit Seitenblätter neben ihrer Seite liegen.", "How far side pages lie beside their page."), Slider, ALL, "abstand abstände seitlich seitenblätter gap", range = (8.0, 120.0, 1.0), unit = "mm"),
    e!("snip_paper", Pages, "", ("Bilder einer Seite", "Pictures of a page"), ("Ausschnitt mit Hintergrund", "Cut-out with background"), ("Kästchen, Linien oder Punkte der Seite im Ausschnitt. Aus: weiß, passt auf jede Seite.", "The page's squares, lines or dots in a cut-out. Off: white, fits any page."), Switch, ALL, "ausschnitt bild hintergrund papier snip"),
    e!("picture_paper", Pages, "", ("Bilder einer Seite", "Pictures of a page"), ("„Als Bild“ mit Hintergrund", "“As picture” with background"), ("Kästchen, Linien oder Punkte der Seite im Bild einer Auswahl.", "The page's squares, lines or dots in the picture of a selection."), Switch, ALL, "als bild auswahl hintergrund papier picture"),
    // --- Ansicht ---------------------------------------------------------------------------------
    e!("page_scale", View, "", ("Beim Öffnen", "When opening"), ("Zoom beim Öffnen", "Zoom when opening"), ("Wie groß eine Seite erscheint, wenn du ein Notizbuch öffnest.", "How large a page shows when you open a notebook."), Select, ALL, "zoom öffnen größe seitenbreite ganze seite", choices = &[("width", "Seitenbreite", "Page width"), ("page", "Ganze Seite", "Whole page"), ("75", "75 %", "75 %"), ("100", "100 %", "100 %"), ("150", "150 %", "150 %")]),
    e!("jump_zoom", View, "", ("Beim Öffnen", "When opening"), ("Sprung aus der Gliederung", "Jump from the outline"), ("Weit herausgezoomt zoomt ein Tippen auf eine Seite in der Gliederung hinein, bis die Seite mindestens so groß ist. 100 %: die ganze Seite füllt den Bildschirm.", "Far zoomed out, tapping a page in the outline zooms in until the page is at least this large. 100 %: the whole page fills the screen."), Slider, ALL, "sprung gliederung zoom outline jump", range = (0.0, 1.0, 0.05), unit = "%"),
    e!("show_zoom", View, "", ("Auf der Seite", "On the page"), ("Zoomstufe anzeigen", "Show the zoom"), ("Unten rechts; antippen sperrt den Zoom.", "At the bottom right; tap it to lock the zoom."), Switch, ANDROID, "zoom zahl zoomzahl anzeigen"),
    e!("page_numbers", View, "", ("Auf der Seite", "On the page"), ("Seitenzahlen", "Page numbers"), ("Neben jeder Seite.", "Beside every page."), Switch, ANDROID, "seitenzahl seitenzahlen nummer numbers"),
    e!("main_column", View, "", ("Auf der Seite", "On the page"), ("Hauptspalte hervorheben", "Highlight the main column"), ("Ein sanftes Band hinter den Hauptseiten, wenn es Seitenblätter gibt.", "A soft band behind the main pages when there are side pages."), Switch, ANDROID, "hauptspalte band spalte column"),
    e!("minimap", View, "", ("Auf der Seite", "On the page"), ("Minikarte im Board", "Mini map on boards"), ("Beim Verschieben und Zoomen.", "While moving and zooming."), Switch, ANDROID, "minikarte karte board map"),
    e!("many_panes", View, "", ("Bereiche", "Panes"), ("Mehr als zwei Bereiche", "More than two panes"), ("Im Splitscreen bis zu vier: ⧉ → „Bereich teilen“ teilt den aktiven nebeneinander oder untereinander.", "Up to four in split screen: ⧉ → “Split pane” splits the active one side by side or one above the other."), Switch, ALL, "bereiche splitscreen geteilt split panes vier"),
    // --- Browser & Videos --------------------------------------------------------------------------
    e!("web_engine", Browser, "", ("Suche und Startseite", "Search and start page"), ("Suchmaschine", "Search engine"), ("Womit die Adressleiste sucht, was keine Adresse ist.", "What the address bar searches with when it isn't an address."), Select, ALL, "suche suchmaschine google duckduckgo ecosia bing startpage search engine", choices = &[("google", "Google", "Google"), ("duckduckgo", "DuckDuckGo", "DuckDuckGo"), ("ecosia", "Ecosia", "Ecosia"), ("bing", "Bing", "Bing"), ("startpage", "Startpage", "Startpage")]),
    e!("web_home", Browser, "", ("Suche und Startseite", "Search and start page"), ("Startseite", "Start page"), ("Was „+ → Browser“ und ein neuer Tab zeigen: die Suchseite oder eine eigene Adresse.", "What “+ → Browser” and a new tab show: the search page or an address of your own."), Text, ALL, "startseite home homepage adresse"),
    e!("links_open", Browser, "", ("Suche und Startseite", "Search and start page"), ("Links aus Notizen und PDFs", "Links from notes and PDFs"), ("Eine Webseite oder Seite des Notizbuchs, auf die ein Link zeigt: im Splitscreen daneben oder im Browser des Systems (Seiten: die Ansicht springt hin).", "A web page or page of the notebook a link points to: beside in split screen, or in the system's browser (pages: the view jumps there)."), Segments, ALL, "links öffnen daneben browser system", choices = &[("beside", "Daneben", "Beside"), ("here", "System", "System")]),
    e!("web_desktop", Browser, "", ("Webseiten", "Web pages"), ("Desktop-Version anfordern", "Ask for the desktop version"), ("Webseiten kommen wie auf einem Computer, nicht in der Handy-Ansicht.", "Web pages come as on a computer, not in their phone view."), Switch, ANDROID | IPAD, "desktop version handy mobil"),
    e!("web_dark", Browser, "", ("Webseiten", "Web pages"), ("Webseiten dunkel", "Dark web pages"), ("In dunklen Designs: Seiten, die es können, kommen dunkel, die anderen werden abgedunkelt.", "In dark designs: pages that can come dark, the others are darkened."), Switch, ALL, "dunkel nacht dark night modus"),
    e!("web_restore", Browser, "", ("Webseiten", "Web pages"), ("Tabs wiederherstellen", "Restore tabs"), ("„+ → Browser“ öffnet die Tabs von zuletzt.", "“+ → Browser” opens the tabs of last time."), Switch, ALL, "tabs wiederherstellen restore"),
    e!("web_guests_type", Browser, "", ("Webseiten", "Web pages"), ("Gäste dürfen tippen", "Guests may type"), ("So beginnt das Teilen einer Seite: Gäste mit Schreibrecht tippen in Felder der Seite.", "How sharing a page starts: guests with write rights type into the page's fields."), Switch, ALL, "gäste tippen teilen guests type share"),
    e!("web_block_ads", Browser, "", ("Werbung & Cookie-Banner", "Ads & cookie banners"), ("Werbung und Tracker blockieren", "Block ads and trackers"), ("EasyList, EasyList Germany und EasyPrivacy, von easylist.to. Die Listen lädt jedes Gerät selbst und erneuert sie wöchentlich, kein n0te-Server.", "EasyList, EasyList Germany and EasyPrivacy, from easylist.to. Every device loads the lists itself and renews them weekly, no n0te server."), Switch, ALL, "werbung blocker adblock tracker ads"),
    e!("web_block_cookies", Browser, "", ("Werbung & Cookie-Banner", "Ads & cookie banners"), ("Cookie-Banner ausblenden", "Hide cookie banners"), ("EasyList Cookie, von secure.fanboy.co.nz: Einwilligungsfenster verschwinden, die Seite scrollt wieder.", "EasyList Cookie, from secure.fanboy.co.nz: consent windows go, the page scrolls again."), Switch, ALL, "cookie cookies banner einwilligung consent"),
    e!("web_block_off", Browser, "", ("Werbung & Cookie-Banner", "Ads & cookie banners"), ("Seiten ohne Blocker", "Sites without the blocker"), ("Wo du den Blocker ausgeschaltet hast. Antippen: überall wieder blockieren.", "Where you switched the blocker off. Tap: block everywhere again."), Button, ALL, "blocker aus ausnahmen exceptions"),
    e!("web_sources", Browser, "", ("In die Notizen", "Into the notes"), ("Quelle unter Eingefügtem zeigen", "Show the source under what you insert"), ("Titel, Adresse und Datum klein unter Bildern und Zitaten aus dem Web, auch im PDF. Gemerkt wird die Quelle immer.", "Title, address and date small under pictures and quotes from the web, in PDFs too. The source is always kept."), Switch, ALL, "quelle zitat source quote"),
    e!("web_cards", Browser, "", ("In die Notizen", "Into the notes"), ("Links als Karte einfügen", "Insert links as cards"), ("Mit Titel, Beschreibung und Bild der Seite; dafür lädt n0te die Seite direkt von ihrem Server.", "With the page's title, description and picture; for that n0te loads the page straight from its server."), Switch, ALL, "link karte card vorschau"),
    e!("web_mark_snap", Browser, "", ("In die Notizen", "Into the notes"), ("Marker rastet auf Text ein", "The marker snaps to text"), ("Über Text markiert der Marker sauber die Wörter, die er überstreicht.", "Over text the marker neatly marks the words it passes."), Switch, ALL, "marker markieren text highlight"),
    e!("web_mark_keep", Browser, "", ("In die Notizen", "Into the notes"), ("Markierungen merken", "Keep marks"), ("Die Markierungen einer Seite kommen wieder, wenn du sie im selben Notizbuch wieder öffnest (auf diesem Gerät).", "A page's marks come back when you open it again in the same notebook (on this device)."), Switch, ALL, "markierungen merken marks keep"),
    e!("web_marks_clear", Browser, "", ("In die Notizen", "Into the notes"), ("Alle gemerkten Markierungen löschen", "Delete all kept marks"), ("Die Markierungen aller Webseiten in allen Notizbüchern auf diesem Gerät gehen.", "The marks of all web pages in all notebooks on this device go."), Button, ALL, "markierungen löschen marks delete"),
    e!("web_reading", Browser, "", ("Lesen und Vorlesen", "Reading and reading aloud"), ("Leseansicht, Vorlesen, Übersetzen", "Reader view, reading aloud, translating"), ("Wie die Leseansicht aussieht, wie schnell vorgelesen wird, Nachschlagen und Übersetzen mit Sprachpaketen auf dem Gerät.", "How the reader view looks, how fast it reads aloud, looking up, and translating with language packs on the device."), Next, ALL, "lesen leseansicht vorlesen stimme tempo übersetzen sprache sprachpakete nachschlagen wikipedia reader voice translate"),
    e!("web_reading_block", Browser, "web_reading", ("", ""), ("Lesen und Vorlesen", "Reading and reading aloud"), ("", ""), Block, ALL, "lesen"),
    e!("videos", Browser, "", ("Videos", "Videos"), ("Videos", "Videos"), ("Der Mini-Player beim Schreiben: Schrift läuft mit dem Video, anhalten beim Schreiben, Videos herunterladen und abgleichen.", "The mini player while writing: writing runs with the video, pause while writing, download and sync videos."), Next, ALL, "video videos youtube yt-dlp herunterladen download mini player qualität abgleichen"),
    e!("video_ink_time", Browser, "videos", ("Beim Schreiben", "While writing"), ("Schrift läuft mit dem Video", "Writing runs with the video"), ("Was du schreibst, während ein Video läuft, merkt sich die Stelle im Video: antippen springt hin, „Mit Video abspielen“ zeigt es im Takt.", "What you write while a video runs remembers its place: tap it to jump there, “Play with video” shows it in time."), Switch, ALL, "video schrift zeit time"),
    e!("video_pause_writing", Browser, "videos", ("Beim Schreiben", "While writing"), ("Beim Schreiben anhalten", "Pause while writing"), ("Das Video hält an, solange der Stift schreibt, und läuft kurz danach weiter.", "The video pauses while the pen writes and goes on shortly after."), Switch, ALL, "video anhalten pause"),
    e!("video_back", Browser, "videos", ("Beim Schreiben", "While writing"), ("Danach ein Stück zurück", "Then a little back"), ("Läuft das Video weiter, beginnt es so viel früher.", "When the video goes on, it starts this much earlier."), Segments, ALL, "video zurück back sekunden", choices = &[("0", "Nicht", "No"), ("2", "2 s", "2 s"), ("5", "5 s", "5 s")]),
    e!("video_downloads", Browser, "videos", ("Herunterladen", "Downloading"), ("Videos herunterladen", "Downloading videos"), ("yt-dlp, die Qualität zu Beginn und welche Videodateien zu deinen Geräten und in die Cloud gehen.", "yt-dlp, the quality to start with and which video files go to your devices and the cloud."), Block, ALL, "yt-dlp herunterladen download qualität abgleichen"),
    e!("web_sync_marks", Browser, "", ("Mit deinen Geräten", "With your devices"), ("Lesezeichen abgleichen", "Sync bookmarks"), ("Auch Schnellzugriff und die Tabs der Notizbücher; direkt zwischen deinen gekoppelten Geräten, nie mit Gästen.", "Also quick access and the notebooks' tabs; straight between your paired devices, never with guests."), Switch, ALL, "lesezeichen bookmarks abgleichen sync"),
    e!("web_sync_history", Browser, "", ("Mit deinen Geräten", "With your devices"), ("Verlauf abgleichen", "Sync history"), ("Seiten aus privaten Tabs nie.", "Never pages from private tabs."), Switch, ALL, "verlauf history abgleichen sync"),
    e!("web_quick", Browser, "", ("Mit deinen Geräten", "With your devices"), ("Schnellzugriff", "Quick access"), ("Seiten als Kacheln im neuen Tab: überall, nur in einem Ordner oder nur in einem Notizbuch.", "Pages as tiles in a new tab: everywhere, only in a folder or only in a notebook."), Next, ALL, "schnellzugriff kacheln quick access tiles"),
    e!("web_quick_list", Browser, "web_quick", ("", ""), ("Schnellzugriff", "Quick access"), ("", ""), Block, ALL, "schnellzugriff"),
    e!("web_downloads", Browser, "", ("Mit deinen Geräten", "With your devices"), ("Downloads und Passwörter", "Downloads and passwords"), ("Dateien von Webseiten kommen in den Ordner Downloads. Passwörter speichert n0te keine: dein Passwort-Manager füllt Anmeldefelder aus.", "Files from web pages go to the Downloads folder. n0te keeps no passwords: your password manager fills in sign-in fields."), Block, ALL, "downloads passwörter passwort password manager"),
    e!("web_history_clear", Browser, "", ("Daten", "Data"), ("Verlauf löschen", "Clear history"), ("Die Liste der besuchten Seiten auf diesem Gerät geht. Lesezeichen und Zoom bleiben.", "The list of pages visited on this device goes. Bookmarks and zoom stay."), Button, ALL, "verlauf löschen history clear"),
    e!("web_cookies_clear", Browser, "", ("Daten", "Data"), ("Cookies & Anmeldungen löschen", "Clear cookies & sign-ins"), ("Webseiten melden dich ab und vergessen, was sie auf diesem Gerät gespeichert haben.", "Web pages sign you out and forget what they stored on this device."), Button, ALL, "cookies anmeldungen löschen abmelden clear"),
    // --- Über n0te ---------------------------------------------------------------------------------
    e!("language", About, "", ("", ""), ("Sprache", "Language"), ("Automatisch: unter Windows die Sprache des Systems.", "Automatic: on Windows, the system's language."), Select, DESKTOP, "sprache language deutsch englisch english german", choices = &[("auto", "Automatisch", "Automatic"), ("de", "Deutsch", "Deutsch"), ("en", "English", "English")]),
    e!("update_auto", About, "", ("Updates", "Updates"), ("Automatisch aktualisieren", "Update by itself"), ("Neue Versionen laden sich von GitHub und installieren sich beim nächsten Start.", "New versions download from GitHub and install at the next start."), Switch, LAPTOP | TABLET | IPAD, "update updates automatisch aktualisieren version"),
    e!("update_mode", About, "", ("Updates", "Updates"), ("Nach Updates sehen", "Look for updates"), ("Wann n0te in den Releases auf GitHub nach einer neuen Version sieht. Installiert wird erst, wenn du tippst.", "When n0te looks for a new version in the releases on GitHub. It installs only when you tap."), Select, ANDROID, "update updates suchen version", choices = &[("open", "Beim Öffnen", "When opening"), ("periodic", "Beim Öffnen und alle 6 Stunden", "When opening and every 6 hours"), ("manual", "Nur von Hand", "Only by hand")]),
    e!("update_pre", About, "", ("Updates", "Updates"), ("Vorabversionen anbieten", "Offer pre-releases"), ("Auch Alphas und Betas von GitHub anbieten, bevor eine Version fertig ist. Sie können Fehler haben: vorher ein Backup ist gut.", "Offer alphas and betas from GitHub too, before a version is finished. They may have bugs: a backup first is a good idea."), Switch, ALL, "vorab vorabversion alpha beta prerelease pre-release test testversion"),
    e!("update_check", About, "", ("Updates", "Updates"), ("Jetzt nach Updates suchen", "Look for updates now"), ("Sieht sofort nach, ob es eine neuere Version gibt.", "Looks right away whether there is a newer version."), Button, ALL, "update suchen jetzt check"),
    e!("update_repo", About, "", ("Updates", "Updates"), ("GitHub-Repo", "GitHub repo"), ("Woher die Updates kommen (besitzer/repo).", "Where updates come from (owner/repo)."), Text, ANDROID, "github repo quelle"),
    e!("update_token", About, "", ("Updates", "Updates"), ("Zugangs-Token", "Access token"), ("Nur für private Repos. Bleibt nur auf diesem Gerät; Lesen der Releases reicht (Contents: read).", "Only for private repos. Stays on this device only; reading releases is enough (Contents: read)."), Text, ANDROID, "token github zugang privat"),
    e!("news", About, "", ("Mehr", "More"), ("Neuigkeiten", "What's new"), ("Was sich in jeder Version geändert hat.", "What changed in every version."), Next, ALL, "neuigkeiten neu changelog version änderungen whats new"),
    e!("news_list", About, "news", ("", ""), ("Neuigkeiten", "What's new"), ("", ""), Block, ALL, "neuigkeiten"),
    e!("licenses", About, "", ("Mehr", "More"), ("Lizenzen", "Licences"), ("Schriften und Bausteine, die n0te benutzt, und ihre Lizenzen.", "Fonts and parts n0te uses, and their licences."), Next, ALL, "lizenz lizenzen schriften license fonts open source"),
    e!("licenses_list", About, "licenses", ("", ""), ("Lizenzen", "Licences"), ("", ""), Block, ALL, "lizenzen"),
    e!("test_mode", About, "", ("Fehlersuche", "Finding bugs"), ("Testmodus", "Test mode"), ("Für Fehler, die nur bei dir auftreten: einschalten, den Fehler auslösen, Protokoll teilen.", "For bugs that only happen to you: switch it on, make the bug happen, share the record."), Next, ALL, "testmodus test protokoll log fehler bug diagnose"),
    e!("test_mode_block", About, "test_mode", ("", ""), ("Testmodus", "Test mode"), ("", ""), Block, ALL, "testmodus"),
    e!("measure", About, "", ("Fehlersuche", "Finding bugs"), ("Messungen", "Measurements"), ("Wie schnell dieses Gerät schreibt und rechnet.", "How fast this device writes and computes."), Next, ANDROID, "messungen verzögerung tempo latenz benchmark"),
    e!("measure_block", About, "measure", ("", ""), ("Messungen", "Measurements"), ("", ""), Block, ANDROID, "messungen"),
    e!("crashes", About, "", ("Fehlersuche", "Finding bugs"), ("Absturzberichte", "Crash reports"), ("Stürzt n0te ab, schreibt es einen Bericht ohne Notizen. Er hilft beim Beheben.", "When n0te crashes it writes a report without notes. It helps fixing it."), Next, LAPTOP | TABLET | IPAD, "absturz absturzbericht crash fehler bericht github"),
    e!("crashes_block", About, "crashes", ("", ""), ("Absturzberichte", "Crash reports"), ("", ""), Block, LAPTOP | TABLET | IPAD, "absturz"),
    e!("files", About, "", ("Fehlersuche", "Finding bugs"), ("Dateien", "Files"), ("Wo n0te Notizbücher, Einstellungen und Designs ablegt.", "Where n0te keeps notebooks, settings and designs."), Next, DESKTOP, "dateien ordner öffnen files folder bibliothek pfad"),
    e!("files_block", About, "files", ("", ""), ("Dateien", "Files"), ("", ""), Block, DESKTOP, "dateien"),
];

/// The entry with `key`.
pub fn entry(key: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| e.key == key)
}

/// What an area (or the topic `parent`) shows on `platform`, as cards: (title, entries), in
/// order; entries `show` refuses (what the app can't do right now) are left out, and so are
/// cards that end up empty.
pub fn cards(area: Area, parent: &str, platform: u8, show: impl Fn(&Entry) -> bool) -> Vec<((&'static str, &'static str), Vec<&'static Entry>)> {
    let mut out: Vec<((&'static str, &'static str), Vec<&'static Entry>)> = Vec::new();
    for e in ENTRIES.iter().filter(|e| e.area == area && e.parent == parent && e.exists_on(platform) && show(e)) {
        match out.last_mut() {
            Some((card, list)) if *card == e.card => list.push(e),
            _ => out.push((e.card, vec![e])),
        }
    }
    out
}

/// A question people ask, with where the answer is.
#[derive(Debug, Clone, Copy)]
pub struct Help {
    pub question: (&'static str, &'static str),
    pub answer: (&'static str, &'static str),
    /// Where tapping it goes: an entry's key (its area, its topic).
    pub goes: &'static str,
    pub words: &'static str,
    pub on: u8,
}

impl Help {
    pub fn question(&self, en: bool) -> &'static str {
        if en { self.question.1 } else { self.question.0 }
    }
    pub fn answer(&self, en: bool) -> &'static str {
        match (self.goes, en) {
            // (The area is called so without friends.)
            ("pair", false) if !crate::friends::enabled() => "Geräte › Gerät dazu, dann den QR-Code scannen",
            ("pair", true) if !crate::friends::enabled() => "Devices › Add a device, then scan the QR code",
            (_, true) => self.answer.1,
            (_, false) => self.answer.0,
        }
    }
}

pub const HELP: &[Help] = &[
    Help { question: ("Ganze Striche oder nur einen Bereich löschen?", "Erase whole strokes or only an area?"), answer: ("Doppelt auf den Radierer in der Leiste tippen", "Tap the eraser in the bar twice"), goes: "toolbar", words: "radierer radieren löschen bereich striche eraser erase area strokes", on: PEN },
    Help { question: ("Wie kopple ich ein Gerät?", "How do I pair a device?"), answer: ("Geräte & Freunde › Gerät dazu, dann den QR-Code scannen", "Devices & friends › Add a device, then scan the QR code"), goes: "pair", words: "koppeln laptop tablet verbinden qr pair connect", on: ALL },
    Help { question: ("Wo ist der Stift-Test?", "Where is the pen test?"), answer: ("Unter Stift: die Anzeige zeigt, was dein Stift tut", "Under Pen: the display shows what your pen does"), goes: "pen_test", words: "stift test testen druck neigung pen test pressure tilt", on: PEN },
    Help { question: ("Warum zeichnet mein Finger nicht?", "Why doesn't my finger draw?"), answer: ("„Nur der Stift zeichnet“ ist an; im Notizbuch schaltet die Hand in der Leiste um", "“Only the pen draws” is on; in a notebook the hand in the bar switches it"), goes: "pen_only", words: "finger zeichnen malen schreiben geht nicht draw", on: ANDROID | IPAD },
    Help { question: ("Warum schreibt mein Finger nicht?", "Why doesn't my finger write?"), answer: ("Stift › Mit dem Finger schreiben einschalten", "Pen › switch on Write with a finger"), goes: "finger_draws", words: "finger zeichnen malen schreiben geht nicht draw", on: TABLET | IPAD },
    Help { question: ("Wie hole ich einen alten Stand zurück?", "How do I get an old version back?"), answer: ("Cloud & Backup › Backups, dann einen Stand wiederherstellen", "Cloud & Backup › Backups, then restore a version"), goes: "cloud_backup", words: "backup alt zurück wiederherstellen verloren restore lost", on: ALL },
    Help { question: ("Wie mache ich ein eigenes Design?", "How do I make my own theme?"), answer: ("Design › Mit KI gestalten", "Theme › Make one with an AI"), goes: "design_own", words: "eigenes design farben ki selber own", on: ALL },
    Help { question: ("Wie bekomme ich Vorabversionen?", "How do I get pre-releases?"), answer: ("Über n0te › Vorabversionen anbieten einschalten", "About n0te › switch on Offer pre-releases"), goes: "update_pre", words: "alpha beta vorab test neue version früher", on: ALL },
    Help { question: ("Die Seite rutscht beim Schreiben weg?", "The page slides away while I write?"), answer: ("Stift › Seite wandert beim Schreiben mit", "Pen › The page moves along as you write"), goes: "write_flow", words: "seite rutscht wandert bewegt sich schreiben moves", on: PEN },
    Help { question: ("Wo stelle ich die Leiste ein?", "Where do I set up the bar?"), answer: ("Leiste › Leisten bearbeiten, oder im Notizbuch eine freie Stelle der Leiste halten", "Bar › Edit bars, or hold a free spot of the bar in a notebook"), goes: "toolbar", words: "leiste knöpfe toolbar buttons anpassen", on: ALL },
    Help { question: ("Wie stelle ich die Sprache um?", "How do I change the language?"), answer: ("Über n0te › Sprache", "About n0te › Language"), goes: "language", words: "sprache deutsch englisch language", on: DESKTOP },
];

/// Words that mean the same when searching (German and English, folded: no umlauts, lower
/// case). A word of the query finds what any word of its group finds.
pub const SYNONYMS: &[&[&str]] = &[
    &["radier", "losch", "gummi", "wegmach", "entfern", "erase", "eraser", "rubber", "delete", "clear", "remove"],
    &["stift", "pen", "stylus", "eingabestift", "pencil"],
    &["dunkel", "nacht", "dark", "night", "schwarz"],
    &["hell", "light", "bright", "weiss"],
    &["schrift", "font", "schriftart", "typeface", "lesbar"],
    &["farbe", "color", "colour", "design", "theme", "thema", "aussehen", "look"],
    &["backup", "sicher", "sicherung", "wiederherstell", "restore", "zuruckhol"],
    &["cloud", "drive", "onedrive", "icloud"],
    &["zoom", "vergross", "grosse", "scale", "lupe"],
    &["seite", "page", "blatt", "sheet"],
    &["update", "aktualis", "version", "upgrade"],
    &["sprache", "language", "deutsch", "english", "englisch"],
    &["laser", "zeiger", "pointer"],
    &["finger", "touch", "beruhr", "hand"],
    &["koppel", "pair", "verbind", "connect", "gerat", "device", "laptop", "tablet"],
    &["formel", "formula", "latex", "mathe", "math"],
    &["handschrift", "handwriting", "erkenn", "ocr", "recogni"],
    &["leiste", "toolbar", "knopf", "knopfe", "buttons"],
    &["werbung", "ads", "blocker", "adblock", "tracker"],
    &["video", "youtube", "film", "clip"],
    &["vorles", "read aloud", "stimme", "voice", "sprachausgabe"],
    &["ubersetz", "translat"],
    &["papier", "paper", "kastchen", "raster", "grid", "linien", "lines"],
    &["name", "profil", "profile", "ich"],
    &["handballen", "palm", "ballen"],
    &["taste", "button", "knopf"],
    &["geste", "gesture", "wisch", "swipe"],
    &["absturz", "crash", "fehler", "bug", "error"],
    &["test", "prufen", "diagnose", "messung"],
    &["vorab", "alpha", "beta", "prerelease"],
    &["halten", "hold", "gedruckt"],
];

/// Lower case without umlauts and accents, everything else that isn't a letter or digit a
/// space: "Löschen" and "loschen" are the same word.
pub fn fold(s: &str) -> String {
    fold_mapped(s).0
}

/// [`fold`], with the char index in `s` each char of the result came from.
fn fold_mapped(s: &str) -> (String, Vec<usize>) {
    let mut out = String::new();
    let mut from = Vec::new();
    for (i, c) in s.chars().enumerate() {
        let push = |t: &str, out: &mut String, from: &mut Vec<usize>| {
            for ch in t.chars() {
                out.push(ch);
                from.push(i);
            }
        };
        match c {
            'ä' | 'Ä' | 'á' | 'à' | 'â' => push("a", &mut out, &mut from),
            'ö' | 'Ö' | 'ó' | 'ò' | 'ô' => push("o", &mut out, &mut from),
            'ü' | 'Ü' | 'ú' | 'ù' | 'û' => push("u", &mut out, &mut from),
            'é' | 'è' | 'ê' | 'É' => push("e", &mut out, &mut from),
            'ß' => push("ss", &mut out, &mut from),
            c if c.is_alphanumeric() => {
                for l in c.to_lowercase() {
                    out.push(l);
                    from.push(i);
                }
            }
            _ => push(" ", &mut out, &mut from),
        }
    }
    (out, from)
}

/// A setting found: its entry, how well it fits, and the chars of its name to mark (in the
/// language searched; char indices, end exclusive).
#[derive(Debug, Clone)]
pub struct Hit {
    pub entry: &'static Entry,
    pub score: u32,
    pub mark: Option<(usize, usize)>,
}

/// What a search finds: settings, then questions.
#[derive(Debug, Clone, Default)]
pub struct Found {
    pub settings: Vec<Hit>,
    pub help: Vec<&'static Help>,
}

/// The words a query word also stands for (itself first).
fn meanings(word: &str) -> Vec<String> {
    let mut out = vec![word.to_string()];
    if word.chars().count() < 3 {
        return out;
    }
    for group in SYNONYMS {
        if group.iter().any(|g| g.starts_with(word) || word.starts_with(g)) {
            out.extend(group.iter().map(|g| g.to_string()));
        }
    }
    out.dedup();
    out
}

/// How well `word` (folded) fits `hay` (folded): 3 a word starts with it, 1 inside a word (from
/// three letters), 0 not at all.
fn fits(hay: &str, word: &str) -> u32 {
    if word.is_empty() {
        return 0;
    }
    if hay.split(' ').any(|w| w.starts_with(word)) {
        3
    } else if word.chars().count() >= 3 && hay.contains(word) {
        1
    } else {
        0
    }
}

/// Searches every setting that exists on `platform` (and `show` lets through) and the
/// questions. Every word of the query must fit (directly or as a synonym): the name counts most,
/// then the card, the words, the area and its old names.
pub fn search(query: &str, platform: u8, en: bool, show: impl Fn(&Entry) -> bool) -> Found {
    let words: Vec<String> = fold(query).split_whitespace().map(str::to_string).collect();
    if words.is_empty() {
        return Found::default();
    }
    let mut settings = Vec::new();
    for e in ENTRIES.iter().filter(|e| e.exists_on(platform) && show(e)) {
        // A piece only found by its own topic's words (the blocks under a topic) isn't a hit of
        // its own: its topic is.
        if e.kind == Kind::Block && !e.parent.is_empty() {
            continue;
        }
        let name = fold(e.name(en));
        let other = fold(e.name(!en));
        let card = fold(&format!("{} {}", e.card.0, e.card.1));
        let parent = entry(e.parent).map(|p| fold(&format!("{} {}", p.name.0, p.name.1))).unwrap_or_default();
        let choices = fold(&e.choices.iter().map(|c| format!("{} {}", c.1, c.2)).collect::<Vec<_>>().join(" "));
        let area = fold(&format!("{} {} {}", e.area.name(false), e.area.name(true), e.area.old().join(" ")));
        let extra = fold(e.words);
        let mut score = 0;
        let mut all = true;
        for w in &words {
            let mut best = 0;
            for (i, m) in meanings(w).iter().enumerate() {
                // The word itself counts more than what it stands for.
                let k = if i == 0 { 3 } else { 2 };
                let s = [fits(&name, m) * 4, fits(&other, m) * 2, fits(&card, m) * 2, fits(&parent, m) * 2, fits(&choices, m) * 2, fits(&extra, m) * 2, fits(&area, m)].into_iter().max().unwrap_or(0) * k;
                best = best.max(s);
            }
            if best == 0 {
                all = false;
                break;
            }
            score += best;
        }
        if all {
            settings.push(Hit { entry: e, score, mark: mark(e.name(en), &words) });
        }
    }
    settings.sort_by(|a, b| b.score.cmp(&a.score));
    let mut help = Vec::new();
    for h in HELP.iter().filter(|h| h.on & platform != 0) {
        let hay = fold(&format!("{} {} {}", h.question(en), h.answer(en), h.words));
        if words.iter().all(|w| meanings(w).iter().any(|m| fits(&hay, m) > 0)) {
            help.push(h);
        }
    }
    Found { settings, help }
}

/// Where the query's first word that is in `name` stands (char indices of `name`).
fn mark(name: &str, words: &[String]) -> Option<(usize, usize)> {
    let (folded, from) = fold_mapped(name);
    for w in words {
        for m in meanings(w) {
            if let Some(at) = folded.find(m.as_str()) {
                let start = folded[..at].chars().count();
                let len = m.chars().count();
                let first = *from.get(start)?;
                let last = *from.get(start + len - 1)?;
                return Some((first, last + 1));
            }
        }
    }
    None
}

/// What "Oft gebraucht" starts with before anything was changed (the apps keep those their
/// device has).
pub const OFTEN: &[&str] = &["pen_only", "hold_menu", "web_dark", "paper", "page_scale", "momentum", "page_numbers", "formula_center"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_once_and_every_parent_a_topic_of_its_area() {
        let mut keys: Vec<&str> = ENTRIES.iter().map(|e| e.key).collect();
        keys.sort_unstable();
        let n = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), n, "keys are unique");
        for e in ENTRIES {
            assert!(!e.name.0.is_empty() && !e.name.1.is_empty(), "{} has names", e.key);
            assert!(e.on != 0, "{} exists somewhere", e.key);
            if !e.parent.is_empty() {
                let p = entry(e.parent).unwrap_or_else(|| panic!("{}: parent {}", e.key, e.parent));
                assert_eq!(p.kind, Kind::Next, "{}'s parent is a topic", e.key);
                assert_eq!(p.area, e.area, "{} is in its topic's area", e.key);
            }
            if matches!(e.kind, Kind::Select | Kind::Segments) {
                assert!(!e.choices.is_empty(), "{} has choices", e.key);
            }
            if e.kind == Kind::Segments {
                assert!(e.choices.len() <= 3, "{}: a switch of segments has two or three", e.key);
            }
            if matches!(e.kind, Kind::Counter | Kind::Slider) {
                assert!(e.range.0 < e.range.1 && e.range.2 > 0.0, "{} has a range", e.key);
            }
            if e.kind != Kind::Block {
                assert!(!e.help.0.is_empty() && !e.help.1.is_empty(), "{} says what it does", e.key);
            }
        }
        for h in HELP {
            assert!(entry(h.goes).is_some(), "help goes to {}", h.goes);
        }
    }

    #[test]
    fn eleven_areas_and_the_start_page_none_with_more_than_nine_cards() {
        assert_eq!(Area::ALL.len(), 12);
        for a in Area::ALL {
            assert_eq!(Area::from_id(a.id()), Some(a));
            let cards = cards(a, "", on::ALL, |_| true);
            assert!(cards.len() <= 9, "{:?}: {} cards", a, cards.len());
            if a != Area::Start {
                assert!(!cards.is_empty(), "{a:?} has settings");
            }
        }
        // The old sections lead to where their settings are now.
        assert_eq!(Area::from_id("input"), Some(Area::Pen));
        assert_eq!(Area::from_id("diag"), Some(Area::About));
        assert_eq!(Area::from_id("news"), Some(Area::About));
        assert_eq!(Area::from_id("nope"), None);
    }

    #[test]
    fn a_card_keeps_its_entries_together_in_order() {
        let pen = cards(Area::Pen, "", on::ANDROID, |_| true);
        let names: Vec<&str> = pen.iter().map(|(c, _)| c.0).collect();
        assert_eq!(names, vec!["", "Seine Tasten", "Beim Schreiben", "Stifte", ""]);
        assert_eq!(pen[1].1.iter().map(|e| e.key).collect::<Vec<_>>(), vec!["pen_button", "pen_button2", "pen_eraser_end"]);
        // The laptop has no pen: only the laser pointer.
        let laptop = cards(Area::Pen, "", on::LAPTOP, |_| true);
        assert_eq!(laptop.iter().flat_map(|(_, l)| l.iter().map(|e| e.key)).collect::<Vec<_>>(), vec!["laser"]);
        // What the app can't show goes, and so does a card left empty.
        let no_buttons = cards(Area::Pen, "", on::ANDROID, |e| !e.key.starts_with("pen_b") && e.key != "pen_eraser_end");
        assert!(!no_buttons.iter().any(|(c, _)| c.0 == "Seine Tasten"));
        // A topic's own page.
        let pencil = cards(Area::Pen, "pencil", on::ANDROID, |_| true);
        assert_eq!(pencil[0].1.len(), 3);
        assert_eq!(entry("pencil_grain").unwrap().path(false), "Stift › Bleistift");
        assert_eq!(entry("pen_button").unwrap().path(false), "Stift › Seine Tasten");
        assert_eq!(entry("pen_button").unwrap().path(true), "Pen › Its buttons");
    }

    #[test]
    fn radier_finds_the_eraser_and_so_do_its_synonyms() {
        let f = search("radier", on::ANDROID, false, |_| true);
        let keys: Vec<&str> = f.settings.iter().map(|h| h.entry.key).collect();
        assert!(keys.contains(&"pen_eraser_end") && keys.contains(&"pen_button") && keys.contains(&"scribble_erase"), "{keys:?}");
        assert_eq!(keys[0], "pen_eraser_end", "the name with the word first: {keys:?}");
        assert_eq!(f.settings[0].mark, Some((0, 6)), "„Radier“ marked in „Radierer-Ende“");
        assert!(!f.help.is_empty() && f.help[0].question.0.contains("löschen"));
        for q in ["löschen", "Gummi", "wegmachen", "erase"] {
            let k: Vec<&str> = search(q, on::ANDROID, false, |_| true).settings.iter().map(|h| h.entry.key).collect();
            assert!(k.contains(&"pen_eraser_end"), "{q}: {k:?}");
        }
    }

    #[test]
    fn old_names_english_and_umlauts_without_dots_all_find() {
        let keys = |q: &str, p: u8, en: bool| search(q, p, en, |_| true).settings.iter().map(|h| h.entry.key).collect::<Vec<_>>();
        assert!(keys("Stift & Eingabe", on::ANDROID, false).contains(&"pen_only"), "the old area's name");
        assert!(keys("Werkzeugleiste", on::ANDROID, false).contains(&"toolbar"));
        assert!(keys("kastchen", on::LAPTOP, false).contains(&"paper"), "without umlauts");
        assert!(keys("Kästchen", on::LAPTOP, false).contains(&"paper"), "a choice's name");
        assert!(keys("dark", on::LAPTOP, true).contains(&"web_dark"));
        assert!(keys("nacht", on::LAPTOP, false).contains(&"web_dark"), "a synonym");
        assert!(keys("pre-release", on::ANDROID, true).contains(&"update_pre"));
        assert!(keys("vorab", on::IPAD, false).contains(&"update_pre"));
        assert!(!keys("handballen", on::LAPTOP, false).contains(&"palm_mm"), "only what the device has");
        assert!(keys("xyzzy", on::ALL, false).is_empty());
        assert!(search("", on::ALL, false, |_| true).settings.is_empty());
        // Two words: both must fit.
        assert_eq!(keys("taste 2", on::ANDROID, false).first(), Some(&"pen_button2"));
        // The app's own filter.
        assert!(!keys("radier", on::ANDROID, false).is_empty());
        assert!(search("radier", on::ANDROID, false, |e| e.area != Area::Pen).settings.iter().all(|h| h.entry.area != Area::Pen));
    }

    #[test]
    fn marks_count_chars_not_bytes() {
        let f = search("loschen", on::ALL, false, |_| true);
        let hit = f.settings.iter().find(|h| h.entry.key == "web_history_clear").expect("Verlauf löschen");
        assert_eq!(hit.mark, Some((8, 15)), "„löschen“ in „Verlauf löschen“");
        assert_eq!(fold("Größe & Maß"), "grosse   mass");
    }
}
