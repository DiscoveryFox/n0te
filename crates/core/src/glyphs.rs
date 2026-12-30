//! n0te's line icons, the same on every device: the Android app's glyphs (Icons.kt, drawn on a
//! 24-unit grid with even 1.7-unit strokes, round ends) as data, and as SVG for the desktop.
//! The Android app checks that it knows exactly these names (`glyph_names` over FFI).

/// A line icon. The names are the Android app's (`Glyph` in Icons.kt).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Glyph {
    Bucket,
    Loupe,
    ArrowLeft,
    ArrowRight,
    Return,
    Close,
    Back,
    Pen,
    Marker,
    Eraser,
    Lasso,
    Undo,
    Redo,
    Hand,
    Plus,
    Menu,
    Send,
    Trash,
    Check,
    Pdf,
    Ruler,
    Board,
    Down,
    Left,
    Right,
    Group,
    Share,
    Laptop,
    /// A tablet standing up (pkg G: Weitermachen, the live menus).
    Tablet,
    Page,
    UpArrow,
    DownArrow,
    Settings,
    Pipette,
    Lock,
    Unlock,
    Copy,
    Cut,
    Paste,
    Laser,
    Text,
    Space,
    Heading,
    Search,
    Plot,
    Folder,
    Tag,
    Pin,
    Home,
    Mark,
    List,
    Grid,
    Split,
    Star,
    Maximize,
    Restore,
    Swap,
    SetSquare,
    Protractor,
    Compass,
    Forward,
    Reload,
    Camera,
    Globe,
    Link,
    Crop,
    Tape,
    Synced,
    Unsynced,
    Favorite,
    Picture,
    NewFolder,
    Cast,
    WebPage,
    /// A private tab (pkg2 T): a hat and glasses.
    Private,
    // pkg2 R: the reader view, reading aloud, translating
    Book,
    Speaker,
    Translate,
    Play,
    Pause,
    // pkg2 V: video notes.
    Video,
    Clock,
    // 0.53.0 menus: "Mehr" (three dots), a formula (Σ), handwriting into typed text, straightening,
    // a line's look, the rectangle selection, a new page.
    More,
    Formula,
    ToText,
    Straighten,
    Line,
    RectSelect,
    PageAdd,
    // 1.0 menus (pkg M): a person (whom an invite is for), a shield (its safety), a QR code, an
    // eye (what is shown), a drop (an own colour).
    Person,
    Shield,
    Qr,
    Eye,
    Drop,
    // 1.0 Einstellungen (pkg E): the areas' icons, a counter's minus, a field's chevron.
    Cloud,
    Palette,
    Toolbar,
    Wand,
    Info,
    Minus,
    ChevronDown,
    // 1.0 Leisten (pkg L): the bar's grip, a timer, friends, a gap, a divider.
    Grip,
    Timer,
    People,
    Gap,
    Divider,
    // 1.0 Freunde (pkg F2): the nudge, a muted conversation, a note on a page.
    Bell,
    BellOff,
    Note,
    // The short signs under a friend's message.
    ThumbUp,
    Heart,
    Question,
    Smile,
}

impl Glyph {
    /// Every glyph, in the Android app's order.
    pub const ALL: [Glyph; 113] = [
        Glyph::Bucket,
        Glyph::Loupe,
        Glyph::ArrowLeft,
        Glyph::ArrowRight,
        Glyph::Return,
        Glyph::Close,
        Glyph::Back,
        Glyph::Pen,
        Glyph::Marker,
        Glyph::Eraser,
        Glyph::Lasso,
        Glyph::Undo,
        Glyph::Redo,
        Glyph::Hand,
        Glyph::Plus,
        Glyph::Menu,
        Glyph::Send,
        Glyph::Trash,
        Glyph::Check,
        Glyph::Pdf,
        Glyph::Ruler,
        Glyph::Board,
        Glyph::Down,
        Glyph::Left,
        Glyph::Right,
        Glyph::Group,
        Glyph::Share,
        Glyph::Laptop,
        Glyph::Tablet,
        Glyph::Page,
        Glyph::UpArrow,
        Glyph::DownArrow,
        Glyph::Settings,
        Glyph::Pipette,
        Glyph::Lock,
        Glyph::Unlock,
        Glyph::Copy,
        Glyph::Cut,
        Glyph::Paste,
        Glyph::Laser,
        Glyph::Text,
        Glyph::Space,
        Glyph::Heading,
        Glyph::Search,
        Glyph::Plot,
        Glyph::Folder,
        Glyph::Tag,
        Glyph::Pin,
        Glyph::Home,
        Glyph::Mark,
        Glyph::List,
        Glyph::Grid,
        Glyph::Split,
        Glyph::Star,
        Glyph::Maximize,
        Glyph::Restore,
        Glyph::Swap,
        Glyph::SetSquare,
        Glyph::Protractor,
        Glyph::Compass,
        Glyph::Forward,
        Glyph::Reload,
        Glyph::Camera,
        Glyph::Globe,
        Glyph::Link,
        Glyph::Crop,
        Glyph::Tape,
        Glyph::Synced,
        Glyph::Unsynced,
        Glyph::Favorite,
        Glyph::Picture,
        Glyph::NewFolder,
        Glyph::Cast,
        Glyph::WebPage,
        Glyph::Private,
        Glyph::Book,
        Glyph::Speaker,
        Glyph::Translate,
        Glyph::Play,
        Glyph::Pause,
        Glyph::Video,
        Glyph::Clock,
        Glyph::More,
        Glyph::Formula,
        Glyph::ToText,
        Glyph::Straighten,
        Glyph::Line,
        Glyph::RectSelect,
        Glyph::PageAdd,
        Glyph::Person,
        Glyph::Shield,
        Glyph::Qr,
        Glyph::Eye,
        Glyph::Drop,
        Glyph::Cloud,
        Glyph::Palette,
        Glyph::Toolbar,
        Glyph::Wand,
        Glyph::Info,
        Glyph::Minus,
        Glyph::ChevronDown,
        Glyph::Grip,
        Glyph::Timer,
        Glyph::People,
        Glyph::Gap,
        Glyph::Divider,
        Glyph::Bell,
        Glyph::BellOff,
        Glyph::Note,
        Glyph::ThumbUp,
        Glyph::Heart,
        Glyph::Question,
        Glyph::Smile,
    ];

    /// The Android name (`ARROW_LEFT`).
    pub fn name(self) -> String {
        let s = format!("{self:?}");
        let mut out = String::new();
        for (i, c) in s.chars().enumerate() {
            if c.is_uppercase() && i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_uppercase());
        }
        out
    }

    /// The glyph's parts on the 24-unit grid.
    pub fn parts(self) -> Vec<Part> {
        use Part::*;
        let l = |xy: &'static [f32]| Line(xy);
        match self {
            Glyph::Back => vec![l(&[15.0, 5.0, 8.0, 12.0, 15.0, 19.0])],
            Glyph::Pen => vec![l(&[5.0, 19.0, 6.0, 15.0, 16.0, 5.0, 19.0, 8.0, 9.0, 18.0, 5.0, 19.0]), l(&[14.0, 7.0, 17.0, 10.0])],
            Glyph::Marker => vec![l(&[7.0, 17.0, 7.0, 11.0, 13.0, 5.0, 19.0, 11.0, 13.0, 17.0, 7.0, 17.0]), l(&[5.0, 20.0, 19.0, 20.0])],
            Glyph::Eraser => vec![l(&[9.0, 19.0, 4.0, 14.0, 13.0, 5.0, 20.0, 12.0, 13.0, 19.0, 9.0, 19.0]), l(&[8.5, 9.5, 15.5, 16.5]), l(&[13.0, 19.0, 20.0, 19.0])],
            Glyph::Lasso => vec![Oval { x: 4.0, y: 4.0, w: 16.0, h: 11.0, dash: Some((3.0, 2.6)) }, l(&[9.0, 15.0, 8.0, 20.0])],
            Glyph::Undo => vec![l(&[9.0, 6.0, 5.0, 10.0, 9.0, 14.0]), Path("M5 10C11 10 19 10 19 15C19 18 16 19 13 19")],
            Glyph::Redo => vec![l(&[15.0, 6.0, 19.0, 10.0, 15.0, 14.0]), Path("M19 10C13 10 5 10 5 15C5 18 8 19 11 19")],
            Glyph::Hand => vec![
                l(&[8.0, 13.0, 8.0, 6.0]),
                l(&[11.0, 12.0, 11.0, 4.0]),
                l(&[14.0, 12.0, 14.0, 5.0]),
                l(&[17.0, 13.0, 17.0, 8.0]),
                l(&[17.0, 13.0, 17.0, 15.0, 14.0, 20.0, 9.0, 20.0, 5.0, 15.0, 6.0, 13.0, 8.0, 15.0]),
            ],
            Glyph::Plus => vec![l(&[12.0, 5.0, 12.0, 19.0]), l(&[5.0, 12.0, 19.0, 12.0])],
            Glyph::Menu => vec![l(&[5.0, 7.0, 19.0, 7.0]), l(&[5.0, 12.0, 19.0, 12.0]), l(&[5.0, 17.0, 13.0, 17.0])],
            Glyph::Send => vec![l(&[4.0, 12.0, 20.0, 4.0, 15.0, 20.0, 11.0, 13.0, 4.0, 12.0]), l(&[11.0, 13.0, 20.0, 4.0])],
            Glyph::Trash => vec![l(&[5.0, 7.0, 19.0, 7.0]), l(&[7.0, 7.0, 8.0, 20.0, 16.0, 20.0, 17.0, 7.0]), l(&[10.0, 7.0, 10.0, 4.0, 14.0, 4.0, 14.0, 7.0])],
            Glyph::Check => vec![l(&[5.0, 12.0, 10.0, 17.0, 19.0, 7.0])],
            // The writing pad: the pen writing into a box.
            Glyph::Loupe => vec![
                l(&[2.5, 12.0, 13.0, 12.0]),
                l(&[21.5, 16.0, 21.5, 21.0, 2.5, 21.0, 2.5, 12.0]),
                l(&[5.5, 17.5, 7.5, 15.5, 9.5, 17.5, 11.0, 16.5]),
                l(&[12.0, 17.2, 12.72, 14.32, 19.92, 7.12, 22.08, 9.28, 14.88, 16.48, 12.0, 17.2]),
                l(&[18.48, 8.56, 20.64, 10.72]),
            ],
            Glyph::ArrowLeft => vec![l(&[19.0, 12.0, 5.0, 12.0]), l(&[11.0, 6.0, 5.0, 12.0, 11.0, 18.0])],
            Glyph::ArrowRight => vec![l(&[5.0, 12.0, 19.0, 12.0]), l(&[13.0, 6.0, 19.0, 12.0, 13.0, 18.0])],
            Glyph::Return => vec![l(&[19.0, 5.0, 19.0, 14.0, 6.0, 14.0]), l(&[10.0, 10.0, 6.0, 14.0, 10.0, 18.0])],
            Glyph::Close => vec![l(&[6.0, 6.0, 18.0, 18.0]), l(&[18.0, 6.0, 6.0, 18.0])],
            Glyph::Ruler => vec![l(&[3.0, 15.0, 15.0, 3.0, 21.0, 9.0, 9.0, 21.0, 3.0, 15.0]), l(&[7.0, 11.0, 9.0, 13.0]), l(&[10.0, 8.0, 12.0, 10.0]), l(&[13.0, 5.0, 15.0, 7.0])],
            Glyph::Board => vec![l(&[4.0, 5.0, 20.0, 5.0, 20.0, 19.0, 4.0, 19.0, 4.0, 5.0]), l(&[8.0, 15.0, 11.0, 10.0, 14.0, 13.0, 17.0, 9.0])],
            Glyph::Down => vec![l(&[5.0, 4.0, 19.0, 4.0, 19.0, 12.0, 5.0, 12.0, 5.0, 4.0]), l(&[12.0, 14.0, 12.0, 21.0]), l(&[9.0, 18.0, 12.0, 21.0, 15.0, 18.0])],
            Glyph::Left => vec![l(&[10.0, 4.0, 20.0, 4.0, 20.0, 20.0, 10.0, 20.0, 10.0, 4.0]), l(&[8.0, 12.0, 2.0, 12.0]), l(&[5.0, 9.0, 2.0, 12.0, 5.0, 15.0])],
            Glyph::Right => vec![l(&[4.0, 4.0, 14.0, 4.0, 14.0, 20.0, 4.0, 20.0, 4.0, 4.0]), l(&[16.0, 12.0, 22.0, 12.0]), l(&[19.0, 9.0, 22.0, 12.0, 19.0, 15.0])],
            Glyph::Group => vec![l(&[3.0, 7.0, 9.0, 7.0, 11.0, 9.0, 21.0, 9.0, 21.0, 19.0, 3.0, 19.0, 3.0, 7.0]), l(&[3.0, 12.0, 21.0, 12.0])],
            Glyph::Share => vec![l(&[12.0, 3.0, 12.0, 15.0]), l(&[8.0, 7.0, 12.0, 3.0, 16.0, 7.0]), l(&[6.0, 11.0, 4.0, 11.0, 4.0, 21.0, 20.0, 21.0, 20.0, 11.0, 18.0, 11.0])],
            Glyph::Laptop => vec![l(&[5.0, 6.0, 19.0, 6.0, 19.0, 15.0, 5.0, 15.0, 5.0, 6.0]), l(&[2.0, 18.0, 22.0, 18.0])],
            Glyph::Tablet => vec![l(&[6.0, 3.0, 18.0, 3.0, 18.0, 21.0, 6.0, 21.0, 6.0, 3.0]), Circle { cx: 12.0, cy: 17.6, r: 1.1, fill: true }],
            Glyph::Page => vec![l(&[6.0, 3.0, 18.0, 3.0, 18.0, 21.0, 6.0, 21.0, 6.0, 3.0]), l(&[9.0, 8.0, 15.0, 8.0]), l(&[9.0, 12.0, 15.0, 12.0]), l(&[9.0, 16.0, 13.0, 16.0])],
            // Gear: ring with six teeth.
            Glyph::Settings => {
                let mut v = vec![Circle { cx: 12.0, cy: 12.0, r: 3.2, fill: false }, Circle { cx: 12.0, cy: 12.0, r: 6.6, fill: false }];
                for i in 0..6 {
                    let a = (i as f32 * 60.0).to_radians();
                    let (c, s) = (a.cos(), a.sin());
                    v.push(Seg(12.0 + 6.6 * c, 12.0 + 6.6 * s, 12.0 + 9.0 * c, 12.0 + 9.0 * s));
                }
                v
            }
            Glyph::Pipette => vec![
                l(&[5.0, 19.0, 6.0, 16.0, 13.0, 9.0, 15.0, 11.0, 8.0, 18.0, 5.0, 19.0]),
                l(&[12.0, 8.0, 16.0, 12.0]),
                l(&[14.0, 10.0, 17.0, 7.0, 18.5, 5.5]),
                Circle { cx: 17.6, cy: 6.4, r: 2.2, fill: false },
            ],
            Glyph::Lock => vec![
                l(&[6.0, 11.0, 18.0, 11.0, 18.0, 20.0, 6.0, 20.0, 6.0, 11.0]),
                l(&[8.5, 11.0, 8.5, 8.0]),
                l(&[15.5, 11.0, 15.5, 8.0]),
                Arc { x: 8.5, y: 4.5, w: 7.0, h: 7.0, start: 180.0, sweep: 180.0 },
            ],
            Glyph::Unlock => vec![l(&[6.0, 11.0, 18.0, 11.0, 18.0, 20.0, 6.0, 20.0, 6.0, 11.0]), l(&[8.5, 11.0, 8.5, 8.0]), Arc { x: 8.5, y: 4.5, w: 7.0, h: 7.0, start: 180.0, sweep: 160.0 }],
            Glyph::Copy => vec![l(&[9.0, 8.0, 19.0, 8.0, 19.0, 20.0, 9.0, 20.0, 9.0, 8.0]), l(&[5.0, 16.0, 5.0, 4.0, 15.0, 4.0])],
            Glyph::Cut => vec![
                Circle { cx: 7.0, cy: 17.0, r: 2.8, fill: false },
                Circle { cx: 17.0, cy: 17.0, r: 2.8, fill: false },
                l(&[9.0, 15.0, 17.0, 4.0]),
                l(&[15.0, 15.0, 7.0, 4.0]),
            ],
            Glyph::Paste => vec![
                l(&[7.0, 5.0, 5.0, 5.0, 5.0, 21.0, 19.0, 21.0, 19.0, 5.0, 17.0, 5.0]),
                l(&[9.0, 3.0, 15.0, 3.0, 15.0, 7.0, 9.0, 7.0, 9.0, 3.0]),
                l(&[9.0, 13.0, 15.0, 13.0]),
                l(&[9.0, 17.0, 13.0, 17.0]),
            ],
            // The paint bucket: a tipped pail pouring a drop.
            Glyph::Bucket => vec![l(&[5.0, 11.0, 11.0, 5.0, 18.0, 12.0, 12.0, 18.0, 5.0, 11.0]), l(&[5.0, 11.0, 18.0, 12.0]), l(&[19.0, 14.0, 20.0, 17.0, 19.0, 19.0, 18.0, 17.0, 19.0, 14.0])],
            Glyph::Laser => vec![
                Circle { cx: 16.0, cy: 8.0, r: 3.0, fill: true },
                l(&[4.0, 20.0, 13.0, 11.0]),
                l(&[16.0, 2.0, 16.0, 3.5]),
                l(&[22.0, 8.0, 20.5, 8.0]),
                l(&[20.2, 3.8, 19.2, 4.8]),
            ],
            Glyph::Text => vec![l(&[5.0, 7.0, 5.0, 4.5, 19.0, 4.5, 19.0, 7.0]), l(&[12.0, 4.5, 12.0, 19.5]), l(&[9.0, 19.5, 15.0, 19.5])],
            Glyph::UpArrow => vec![l(&[12.0, 20.0, 12.0, 4.0]), l(&[6.0, 10.0, 12.0, 4.0, 18.0, 10.0])],
            Glyph::DownArrow => vec![l(&[12.0, 4.0, 12.0, 20.0]), l(&[6.0, 14.0, 12.0, 20.0, 18.0, 14.0])],
            // A coordinate system with a curve.
            Glyph::Plot => vec![l(&[4.0, 3.5, 4.0, 20.0, 20.5, 20.0]), l(&[6.5, 5.0, 9.0, 12.5, 12.0, 16.0, 15.0, 12.5, 17.5, 5.0])],
            // A heading: an H over a line.
            Glyph::Heading => vec![l(&[6.0, 4.0, 6.0, 16.0]), l(&[15.0, 4.0, 15.0, 16.0]), l(&[6.0, 10.0, 15.0, 10.0]), l(&[4.0, 20.5, 20.0, 20.5])],
            Glyph::Folder => vec![l(&[3.0, 18.0, 3.0, 6.0, 9.0, 6.0, 11.0, 8.5, 21.0, 8.5, 21.0, 18.0, 3.0, 18.0])],
            Glyph::Tag => vec![l(&[11.0, 4.0, 20.0, 4.0, 20.0, 13.0, 11.5, 21.5, 2.5, 12.5, 11.0, 4.0]), Circle { cx: 16.0, cy: 8.0, r: 1.4, fill: false }],
            Glyph::Home => vec![l(&[3.5, 11.0, 12.0, 4.0, 20.5, 11.0]), l(&[6.0, 9.5, 6.0, 20.0, 18.0, 20.0, 18.0, 9.5]), l(&[10.0, 20.0, 10.0, 14.5, 14.0, 14.5, 14.0, 20.0])],
            Glyph::Mark => vec![l(&[7.0, 3.5, 17.0, 3.5, 17.0, 20.5, 12.0, 16.0, 7.0, 20.5, 7.0, 3.5])],
            Glyph::List => vec![l(&[9.0, 6.0, 20.0, 6.0]), l(&[9.0, 12.0, 20.0, 12.0]), l(&[9.0, 18.0, 20.0, 18.0]), l(&[4.0, 6.0, 5.0, 6.0]), l(&[4.0, 12.0, 5.0, 12.0]), l(&[4.0, 18.0, 5.0, 18.0])],
            Glyph::Grid => vec![
                l(&[4.0, 4.0, 10.5, 4.0, 10.5, 10.5, 4.0, 10.5, 4.0, 4.0]),
                l(&[13.5, 4.0, 20.0, 4.0, 20.0, 10.5, 13.5, 10.5, 13.5, 4.0]),
                l(&[4.0, 13.5, 10.5, 13.5, 10.5, 20.0, 4.0, 20.0, 4.0, 13.5]),
                l(&[13.5, 13.5, 20.0, 13.5, 20.0, 20.0, 13.5, 20.0, 13.5, 13.5]),
            ],
            Glyph::Pin => vec![l(&[9.0, 3.5, 15.0, 3.5]), l(&[10.0, 3.5, 10.0, 9.0, 7.0, 13.0, 17.0, 13.0, 14.0, 9.0, 14.0, 3.5]), l(&[12.0, 13.0, 12.0, 20.5])],
            Glyph::Search => vec![Circle { cx: 10.5, cy: 10.5, r: 6.5, fill: false }, l(&[15.3, 15.3, 20.5, 20.5])],
            Glyph::Space => vec![
                l(&[4.0, 3.5, 20.0, 3.5]),
                l(&[4.0, 20.5, 20.0, 20.5]),
                l(&[12.0, 11.0, 12.0, 7.0]),
                l(&[9.5, 9.0, 12.0, 6.5, 14.5, 9.0]),
                l(&[12.0, 13.0, 12.0, 17.0]),
                l(&[9.5, 15.0, 12.0, 17.5, 14.5, 15.0]),
            ],
            Glyph::Split => vec![l(&[3.0, 5.0, 10.5, 5.0, 10.5, 19.0, 3.0, 19.0, 3.0, 5.0]), l(&[13.5, 5.0, 21.0, 5.0, 21.0, 19.0, 13.5, 19.0, 13.5, 5.0])],
            Glyph::Star => vec![l(&[12.0, 3.5, 14.35, 9.26, 20.56, 9.72, 15.8, 13.74, 17.29, 19.78, 12.0, 16.5, 6.71, 19.78, 8.2, 13.74, 3.44, 9.72, 9.65, 9.26, 12.0, 3.5])],
            Glyph::Maximize => vec![l(&[4.0, 9.0, 4.0, 4.0, 9.0, 4.0]), l(&[15.0, 4.0, 20.0, 4.0, 20.0, 9.0]), l(&[20.0, 15.0, 20.0, 20.0, 15.0, 20.0]), l(&[9.0, 20.0, 4.0, 20.0, 4.0, 15.0])],
            Glyph::Restore => vec![l(&[9.0, 4.0, 9.0, 9.0, 4.0, 9.0]), l(&[15.0, 4.0, 15.0, 9.0, 20.0, 9.0]), l(&[20.0, 15.0, 15.0, 15.0, 15.0, 20.0]), l(&[4.0, 15.0, 9.0, 15.0, 9.0, 20.0])],
            // The instruments: a Geodreieck (its long side down, the angle scale inside), a
            // protractor (half a circle on its base line) and a compass (two legs from the hinge).
            Glyph::SetSquare => vec![
                l(&[2.5, 17.0, 21.5, 17.0, 12.0, 7.5, 2.5, 17.0]),
                Arc { x: 8.5, y: 13.5, w: 7.0, h: 7.0, start: 180.0, sweep: 180.0 },
                l(&[7.0, 17.0, 7.0, 15.5]),
                l(&[17.0, 17.0, 17.0, 15.5]),
            ],
            Glyph::Protractor => vec![
                Arc { x: 3.0, y: 7.0, w: 18.0, h: 18.0, start: 180.0, sweep: 180.0 },
                l(&[3.0, 16.0, 21.0, 16.0]),
                Arc { x: 9.0, y: 13.0, w: 6.0, h: 6.0, start: 180.0, sweep: 180.0 },
                l(&[12.0, 7.0, 12.0, 9.0]),
                l(&[5.6, 9.6, 7.0, 11.0]),
                l(&[18.4, 9.6, 17.0, 11.0]),
            ],
            Glyph::Compass => vec![Circle { cx: 12.0, cy: 4.5, r: 1.8, fill: false }, l(&[11.2, 6.2, 6.5, 20.5]), l(&[12.8, 6.2, 17.5, 20.5]), l(&[8.5, 14.5, 15.5, 14.5])],
            // The web page's bar: forward, reload, a picture of it into the notes, the browser, a
            // link into the notes, a cut-out of it.
            Glyph::Forward => vec![l(&[9.0, 5.0, 16.0, 12.0, 9.0, 19.0])],
            Glyph::Reload => vec![Arc { x: 5.0, y: 5.0, w: 14.0, h: 14.0, start: 20.0, sweep: 300.0 }, l(&[18.0, 4.3, 18.0, 8.3, 14.1, 7.6])],
            Glyph::Camera => vec![l(&[3.0, 8.0, 7.0, 8.0, 9.0, 5.5, 15.0, 5.5, 17.0, 8.0, 21.0, 8.0, 21.0, 19.0, 3.0, 19.0, 3.0, 8.0]), Circle { cx: 12.0, cy: 13.0, r: 3.5, fill: false }],
            Glyph::Globe => vec![Circle { cx: 12.0, cy: 12.0, r: 8.5, fill: false }, Oval { x: 8.0, y: 3.5, w: 8.0, h: 17.0, dash: None }, l(&[3.5, 12.0, 20.5, 12.0]), l(&[5.2, 7.8, 18.8, 7.8]), l(&[5.2, 16.2, 18.8, 16.2])],
            Glyph::Link => vec![Oval { x: 2.5, y: 8.0, w: 11.0, h: 8.0, dash: None }, Oval { x: 10.5, y: 8.0, w: 11.0, h: 8.0, dash: None }],
            Glyph::Crop => vec![l(&[7.0, 3.0, 7.0, 17.0, 21.0, 17.0]), l(&[3.0, 7.0, 17.0, 7.0, 17.0, 21.0])],
            // Masking tape: a band with torn ends and two stripes.
            Glyph::Tape => vec![
                l(&[4.0, 8.0, 20.0, 8.0]),
                l(&[4.0, 16.0, 20.0, 16.0]),
                l(&[4.0, 8.0, 6.0, 10.0, 4.0, 12.0, 6.0, 14.0, 4.0, 16.0]),
                l(&[20.0, 8.0, 18.0, 10.0, 20.0, 12.0, 18.0, 14.0, 20.0, 16.0]),
                l(&[9.0, 10.0, 11.0, 14.0]),
                l(&[13.0, 10.0, 15.0, 14.0]),
            ],
            // Synced: a check in a circle. Not yet: two arrows going round.
            Glyph::Synced => vec![Circle { cx: 12.0, cy: 12.0, r: 8.5, fill: false }, l(&[8.0, 12.3, 11.0, 15.2, 16.2, 9.4])],
            Glyph::Unsynced => vec![
                Arc { x: 5.0, y: 5.0, w: 14.0, h: 14.0, start: 200.0, sweep: 130.0 },
                l(&[18.2, 4.9, 18.1, 8.5, 14.9, 6.8]),
                Arc { x: 5.0, y: 5.0, w: 14.0, h: 14.0, start: 20.0, sweep: 130.0 },
                l(&[5.8, 19.1, 5.9, 15.5, 9.1, 17.2]),
            ],
            // A favourite to add: a small star with a plus (the "+" alone means insert).
            Glyph::Favorite => vec![
                l(&[8.4, 2.45, 10.05, 6.48, 14.39, 6.8, 11.06, 9.62, 12.1, 13.85, 8.4, 11.55, 4.7, 13.85, 5.74, 9.62, 2.41, 6.8, 6.76, 6.48, 8.4, 2.45]),
                l(&[18.0, 13.5, 18.0, 20.5]),
                l(&[14.5, 17.0, 21.5, 17.0]),
            ],
            // A new folder: the folder with a plus inside.
            Glyph::NewFolder => vec![l(&[3.0, 18.0, 3.0, 6.0, 9.0, 6.0, 11.0, 8.5, 21.0, 8.5, 21.0, 18.0, 3.0, 18.0]), l(&[12.0, 10.75, 12.0, 15.75]), l(&[9.5, 13.25, 14.5, 13.25])],
            // Shared with guests: a screen sending from its corner.
            Glyph::Cast => vec![
                l(&[3.0, 9.0, 3.0, 5.0, 21.0, 5.0, 21.0, 18.0, 13.0, 18.0]),
                Arc { x: -1.0, y: 15.0, w: 8.0, h: 8.0, start: 270.0, sweep: 90.0 },
                Arc { x: -5.0, y: 11.0, w: 16.0, h: 16.0, start: 270.0, sweep: 90.0 },
                Circle { cx: 3.6, cy: 18.4, r: 1.2, fill: true },
            ],
            // A web page as a page of the notebook: a page with a globe at its corner.
            Glyph::WebPage => vec![
                l(&[11.5, 21.0, 4.0, 21.0, 4.0, 3.0, 17.0, 3.0, 17.0, 11.5]),
                l(&[7.0, 8.0, 14.0, 8.0]),
                l(&[7.0, 12.0, 11.0, 12.0]),
                Circle { cx: 16.5, cy: 16.5, r: 5.0, fill: false },
                Oval { x: 14.2, y: 11.5, w: 4.6, h: 10.0, dash: None },
                l(&[11.5, 16.5, 21.5, 16.5]),
            ],
            // A private tab: a hat over round glasses.
            Glyph::Private => vec![
                l(&[2.5, 11.0, 21.5, 11.0]),
                l(&[5.5, 11.0, 7.5, 4.5, 12.0, 5.8, 16.5, 4.5, 18.5, 11.0]),
                Circle { cx: 7.5, cy: 16.5, r: 3.0, fill: false },
                Circle { cx: 16.5, cy: 16.5, r: 3.0, fill: false },
                l(&[10.5, 16.0, 13.5, 16.0]),
            ],
            // pkg2 R. The reader view: an open book.
            Glyph::Book => vec![l(&[12.0, 6.5, 9.0, 5.0, 3.0, 5.0, 3.0, 18.0, 9.0, 18.0, 12.0, 19.5]), l(&[12.0, 6.5, 15.0, 5.0, 21.0, 5.0, 21.0, 18.0, 15.0, 18.0, 12.0, 19.5]), l(&[12.0, 6.5, 12.0, 19.5])],
            // Reading aloud: a speaker with two waves.
            Glyph::Speaker => vec![
                l(&[3.5, 9.5, 7.5, 9.5, 12.5, 5.0, 12.5, 19.0, 7.5, 14.5, 3.5, 14.5, 3.5, 9.5]),
                Arc { x: 12.0, y: 8.5, w: 7.0, h: 7.0, start: -50.0, sweep: 100.0 },
                Arc { x: 9.0, y: 5.5, w: 13.0, h: 13.0, start: -50.0, sweep: 100.0 },
            ],
            // Translating: a "文" and an "A".
            Glyph::Translate => vec![
                l(&[6.5, 2.5, 6.5, 4.5]),
                l(&[2.5, 4.5, 10.5, 4.5]),
                l(&[4.0, 7.0, 10.0, 14.5]),
                l(&[9.0, 7.0, 3.0, 14.5]),
                l(&[12.5, 21.0, 16.75, 10.0, 21.0, 21.0]),
                l(&[14.0, 17.5, 19.5, 17.5]),
            ],
            // Reading aloud goes on / waits.
            Glyph::Play => vec![l(&[8.0, 5.0, 19.0, 12.0, 8.0, 19.0, 8.0, 5.0])],
            Glyph::Pause => vec![l(&[9.0, 5.5, 9.0, 18.5]), l(&[15.0, 5.5, 15.0, 18.5])],
            // pkg2 V: play (a triangle), pause (two bars), a video (a screen playing), a time.
            Glyph::Video => vec![l(&[3.0, 5.5, 21.0, 5.5, 21.0, 18.5, 3.0, 18.5, 3.0, 5.5]), l(&[10.0, 9.0, 15.5, 12.0, 10.0, 15.0, 10.0, 9.0])],
            Glyph::Clock => vec![Circle { cx: 12.0, cy: 12.0, r: 8.5, fill: false }, l(&[12.0, 7.5, 12.0, 12.0, 15.0, 14.0])],
            // A picture: a frame with hills and the sun.
            Glyph::Picture => vec![l(&[3.5, 5.5, 20.5, 5.5, 20.5, 18.5, 3.5, 18.5, 3.5, 5.5]), l(&[3.5, 16.5, 9.0, 11.0, 13.0, 15.0, 15.5, 12.5, 20.5, 17.0]), Circle { cx: 15.5, cy: 9.2, r: 1.6, fill: false }],
            // Swap the two panes: an arrow each way.
            Glyph::Swap => vec![l(&[4.0, 8.0, 20.0, 8.0]), l(&[16.0, 4.0, 20.0, 8.0, 16.0, 12.0]), l(&[20.0, 16.0, 4.0, 16.0]), l(&[8.0, 12.0, 4.0, 16.0, 8.0, 20.0])],
            Glyph::Pdf => vec![l(&[6.0, 3.0, 14.0, 3.0, 19.0, 8.0, 19.0, 21.0, 6.0, 21.0, 6.0, 3.0]), l(&[14.0, 3.0, 14.0, 8.0, 19.0, 8.0]), l(&[9.0, 14.0, 16.0, 14.0]), l(&[9.0, 17.0, 14.0, 17.0])],
            // 0.53.0: more (three dots), a formula (a Σ), handwriting over typed lines, a slanted
            // line put level, a solid and a dashed line, a dashed box, a page with a plus.
            Glyph::More => vec![Circle { cx: 5.5, cy: 12.0, r: 1.6, fill: true }, Circle { cx: 12.0, cy: 12.0, r: 1.6, fill: true }, Circle { cx: 18.5, cy: 12.0, r: 1.6, fill: true }],
            Glyph::Formula => vec![l(&[17.5, 7.0, 17.5, 4.5, 6.5, 4.5, 12.5, 12.0, 6.5, 19.5, 17.5, 19.5, 17.5, 17.0])],
            Glyph::ToText => vec![l(&[3.5, 8.5, 6.0, 4.5, 8.5, 8.5, 11.0, 4.5, 13.5, 8.5]), l(&[3.5, 14.0, 20.5, 14.0]), l(&[3.5, 19.0, 14.5, 19.0])],
            Glyph::Straighten => vec![l(&[3.0, 11.0, 21.0, 5.0]), l(&[12.0, 10.0, 12.0, 16.0]), l(&[9.5, 13.5, 12.0, 16.0, 14.5, 13.5]), l(&[3.0, 19.5, 21.0, 19.5])],
            Glyph::Line => vec![l(&[3.5, 8.0, 20.5, 8.0]), l(&[3.5, 16.0, 7.0, 16.0]), l(&[10.25, 16.0, 13.75, 16.0]), l(&[17.0, 16.0, 20.5, 16.0])],
            Glyph::RectSelect => vec![
                l(&[3.5, 8.5, 3.5, 5.5, 6.5, 5.5]),
                l(&[17.5, 5.5, 20.5, 5.5, 20.5, 8.5]),
                l(&[20.5, 15.5, 20.5, 18.5, 17.5, 18.5]),
                l(&[6.5, 18.5, 3.5, 18.5, 3.5, 15.5]),
                l(&[10.0, 5.5, 14.0, 5.5]),
                l(&[10.0, 18.5, 14.0, 18.5]),
                l(&[3.5, 11.0, 3.5, 13.0]),
                l(&[20.5, 11.0, 20.5, 13.0]),
            ],
            Glyph::PageAdd => vec![l(&[6.0, 3.0, 18.0, 3.0, 18.0, 21.0, 6.0, 21.0, 6.0, 3.0]), l(&[12.0, 9.0, 12.0, 15.0]), l(&[9.0, 12.0, 15.0, 12.0])],
            // 1.0 (pkg M): a head over shoulders; a shield; a QR code's three corners and dots; an
            // eye; a drop of colour.
            Glyph::Person => vec![Circle { cx: 12.0, cy: 8.0, r: 3.8, fill: false }, Path("M4.5 20.5C4.5 16 8 13.8 12 13.8C16 13.8 19.5 16 19.5 20.5")],
            Glyph::Shield => vec![Path("M12 3L19.5 6V11.5C19.5 16 16.3 19.6 12 21C7.7 19.6 4.5 16 4.5 11.5V6Z")],
            Glyph::Qr => vec![
                l(&[4.0, 4.0, 10.0, 4.0, 10.0, 10.0, 4.0, 10.0, 4.0, 4.0]),
                l(&[14.0, 4.0, 20.0, 4.0, 20.0, 10.0, 14.0, 10.0, 14.0, 4.0]),
                l(&[4.0, 14.0, 10.0, 14.0, 10.0, 20.0, 4.0, 20.0, 4.0, 14.0]),
                l(&[14.0, 14.0, 16.0, 14.0]),
                l(&[19.0, 14.0, 20.0, 14.0, 20.0, 16.0]),
                l(&[14.0, 17.5, 14.0, 20.0, 16.5, 20.0]),
                l(&[17.5, 17.5, 20.0, 20.0]),
            ],
            Glyph::Eye => vec![Path("M2.5 12C5 7.5 8.3 5.5 12 5.5C15.7 5.5 19 7.5 21.5 12C19 16.5 15.7 18.5 12 18.5C8.3 18.5 5 16.5 2.5 12Z"), Circle { cx: 12.0, cy: 12.0, r: 3.0, fill: false }],
            Glyph::Drop => vec![Path("M12 3.5C12 3.5 5.5 10.5 5.5 14.5C5.5 18.1 8.4 20.5 12 20.5C15.6 20.5 18.5 18.1 18.5 14.5C18.5 10.5 12 3.5 12 3.5Z")],
            // 1.0 Einstellungen: a cloud, a painter's palette, a bar with buttons, a magic wand,
            // an "i", a minus, a chevron down (a field that opens a list).
            Glyph::Cloud => vec![Path("M7 18.5H17.5A4 4 0 0 0 17.9 10.5A6 6 0 0 0 6.3 9.6A4.5 4.5 0 0 0 7 18.5Z")],
            Glyph::Palette => vec![
                Path("M12 3.5A8.5 8.5 0 1 0 12 20.5C13.5 20.5 14 19.5 14 18.5C14 17.5 13.2 16.9 13.2 15.9C13.2 14.8 14.1 14 15.2 14H17.5C19.7 14 21 12.4 21 10.2C21 6.6 17 3.5 12 3.5Z"),
                Circle { cx: 7.8, cy: 10.5, r: 1.2, fill: true },
                Circle { cx: 11.0, cy: 7.3, r: 1.2, fill: true },
                Circle { cx: 15.3, cy: 8.0, r: 1.2, fill: true },
                Circle { cx: 7.6, cy: 14.8, r: 1.2, fill: true },
            ],
            Glyph::Toolbar => vec![l(&[3.0, 8.5, 21.0, 8.5, 21.0, 15.5, 3.0, 15.5, 3.0, 8.5]), Circle { cx: 8.0, cy: 12.0, r: 1.1, fill: true }, Circle { cx: 12.0, cy: 12.0, r: 1.1, fill: true }, Circle { cx: 16.0, cy: 12.0, r: 1.1, fill: true }],
            Glyph::Wand => vec![l(&[5.0, 19.0, 15.0, 9.0]), l(&[13.0, 7.0, 17.0, 11.0]), l(&[17.0, 3.0, 17.0, 7.0]), l(&[15.0, 5.0, 19.0, 5.0]), l(&[20.0, 11.0, 20.0, 14.0]), l(&[18.5, 12.5, 21.5, 12.5])],
            Glyph::Info => vec![Circle { cx: 12.0, cy: 12.0, r: 8.5, fill: false }, l(&[12.0, 11.0, 12.0, 16.5]), Circle { cx: 12.0, cy: 7.8, r: 1.1, fill: true }],
            Glyph::Minus => vec![l(&[5.0, 12.0, 19.0, 12.0])],
            Glyph::ChevronDown => vec![l(&[6.0, 9.0, 12.0, 15.0, 18.0, 9.0])],
            // Six dots to take the bar by; a stopwatch; two people; a gap between two bars; a
            // divider between dots.
            Glyph::Grip => [(9.0, 6.0), (15.0, 6.0), (9.0, 12.0), (15.0, 12.0), (9.0, 18.0), (15.0, 18.0)].into_iter().map(|(cx, cy)| Circle { cx, cy, r: 1.5, fill: true }).collect(),
            Glyph::Timer => vec![Circle { cx: 12.0, cy: 13.5, r: 7.5, fill: false }, l(&[12.0, 13.5, 12.0, 9.5]), l(&[10.0, 3.0, 14.0, 3.0]), l(&[12.0, 3.0, 12.0, 6.0]), l(&[18.0, 6.5, 19.5, 5.0])],
            Glyph::People => vec![Circle { cx: 9.0, cy: 9.0, r: 3.2, fill: false }, Path("M3 20C3 16.4 5.7 14.4 9 14.4C12.3 14.4 15 16.4 15 20"), Circle { cx: 16.5, cy: 7.8, r: 2.6, fill: false }, Path("M16.2 12.9C19 12.9 21 14.9 21 18.3")],
            Glyph::Gap => vec![l(&[4.0, 6.0, 4.0, 18.0]), l(&[20.0, 6.0, 20.0, 18.0]), l(&[7.5, 12.0, 16.5, 12.0]), l(&[10.0, 9.5, 7.5, 12.0, 10.0, 14.5]), l(&[14.0, 9.5, 16.5, 12.0, 14.0, 14.5])],
            Glyph::Divider => vec![l(&[12.0, 4.0, 12.0, 20.0]), Circle { cx: 6.0, cy: 12.0, r: 1.3, fill: true }, Circle { cx: 18.0, cy: 12.0, r: 1.3, fill: true }],
            // A bell, the same crossed out, a sticky note with its corner turned up.
            Glyph::Bell => vec![Path("M6 17C7.2 15.8 7.5 14 7.5 10.8C7.5 7.8 9.4 5.5 12 5.5C14.6 5.5 16.5 7.8 16.5 10.8C16.5 14 16.8 15.8 18 17Z"), l(&[12.0, 3.5, 12.0, 5.5]), Path("M10 19.7C10.6 20.8 13.4 20.8 14 19.7")],
            Glyph::BellOff => vec![Path("M6 17C7.2 15.8 7.5 14 7.5 10.8C7.5 7.8 9.4 5.5 12 5.5C14.6 5.5 16.5 7.8 16.5 10.8C16.5 14 16.8 15.8 18 17Z"), l(&[12.0, 3.5, 12.0, 5.5]), Path("M10 19.7C10.6 20.8 13.4 20.8 14 19.7"), l(&[4.0, 4.0, 20.0, 20.0])],
            Glyph::Note => vec![l(&[14.0, 20.0, 4.5, 20.0, 4.5, 4.5, 19.5, 4.5, 19.5, 14.5, 14.0, 20.0, 14.0, 14.5, 19.5, 14.5]), l(&[8.0, 9.0, 16.0, 9.0]), l(&[8.0, 12.5, 12.0, 12.5])],
            // A thumb up, a heart, a question mark, a smile.
            Glyph::ThumbUp => vec![l(&[4.0, 11.0, 7.5, 11.0, 7.5, 20.0, 4.0, 20.0, 4.0, 11.0]), Path("M7.5 11.5L11 4.5C12.8 4.5 13.8 5.8 13.5 7.5L13 10H18C19.5 10 20.3 11.2 20 12.6L18.7 18.2C18.4 19.4 17.6 20 16.5 20H7.5")],
            Glyph::Heart => vec![Path("M12 20C7 16.2 4 13.2 4 9.4C4 6.8 5.9 5 8.2 5C9.8 5 11.2 5.9 12 7.3C12.8 5.9 14.2 5 15.8 5C18.1 5 20 6.8 20 9.4C20 13.2 17 16.2 12 20Z")],
            Glyph::Question => vec![Path("M8 8.6C8 6.2 9.8 4.5 12.1 4.5C14.4 4.5 16.2 6.1 16.2 8.3C16.2 11.2 12 11.4 12 14.6"), Circle { cx: 12.0, cy: 18.9, r: 1.3, fill: true }],
            Glyph::Smile => vec![Circle { cx: 12.0, cy: 12.0, r: 8.5, fill: false }, Circle { cx: 9.0, cy: 10.0, r: 1.2, fill: true }, Circle { cx: 15.0, cy: 10.0, r: 1.2, fill: true }, Path("M8 14.2C9.6 17 14.4 17 16 14.2")],
        }
    }

    /// The glyph as an SVG document (24 × 24, white strokes: the desktop tints it).
    pub fn svg(self) -> String {
        svg_of(&self.parts())
    }

    /// The glyph as a design's look draws it (core `look::Icons`): its stroke (dp at 24; 2 is
    /// n0te's line), and pixel icons (square ends on a pixel grid) or hand-drawn ones (each
    /// point a little off, the same every time for this glyph).
    pub fn svg_styled(self, stroke: f32, style: crate::look::IconStyle) -> String {
        svg_with(&self.parts(), crate::chrome::icon_units(stroke), style, crate::chrome::seed_of(&self.name()))
    }
}

/// A part of a glyph, in grid units (24 × 24, y down). Strokes are 1.7 units with round ends
/// and joins, as on Android.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    /// A polyline through x, y pairs.
    Line(&'static [f32]),
    /// One straight segment (computed points, the gear's teeth).
    Seg(f32, f32, f32, f32),
    Circle { cx: f32, cy: f32, r: f32, fill: bool },
    /// The oval in the box (x, y, w, h), optionally dashed (dash, gap).
    Oval { x: f32, y: f32, w: f32, h: f32, dash: Option<(f32, f32)> },
    /// An arc of the oval in the box, from `start` degrees through `sweep` (clockwise on screen,
    /// 0 = to the right), as Android's drawArc.
    Arc { x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32 },
    /// SVG path data (curves).
    Path(&'static str),
}

/// The stroke width in grid units.
pub const STROKE: f32 = 1.7;

fn num(v: f32) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    if r == r.trunc() { format!("{}", r as i64) } else { format!("{r}") }
}

fn svg_of(parts: &[Part]) -> String {
    svg_with(parts, STROKE, crate::look::IconStyle::Line, 0)
}

/// A point of a line as the style draws it: `i` counts the points of the glyph (the seed of a
/// hand-drawn point).
fn styled(x: f32, y: f32, style: crate::look::IconStyle, seed: u32, i: u32) -> (f32, f32) {
    use crate::chrome::{HAND_ICON, snap, wobble};
    match style {
        crate::look::IconStyle::Line => (x, y),
        crate::look::IconStyle::Pixel => (snap(x), snap(y)),
        crate::look::IconStyle::Hand => (x + HAND_ICON * wobble(seed, 2 * i), y + HAND_ICON * wobble(seed, 2 * i + 1)),
    }
}

fn svg_with(parts: &[Part], stroke: f32, style: crate::look::IconStyle, seed: u32) -> String {
    let mut body = String::new();
    let mut i = 0u32;
    let mut pt = |x: f32, y: f32| {
        i += 1;
        styled(x, y, style, seed, i)
    };
    for p in parts {
        match p {
            Part::Line(xy) => {
                let pts: Vec<String> = xy.chunks_exact(2).map(|c| pt(c[0], c[1])).map(|(x, y)| format!("{},{}", num(x), num(y))).collect();
                body.push_str(&format!(r#"<polyline points="{}"/>"#, pts.join(" ")));
            }
            Part::Seg(x0, y0, x1, y1) => {
                let (a, b) = pt(*x0, *y0);
                let (c, d) = pt(*x1, *y1);
                body.push_str(&format!(r#"<line x1="{}" y1="{}" x2="{}" y2="{}"/>"#, num(a), num(b), num(c), num(d)))
            }
            Part::Circle { cx, cy, r, fill } => {
                let paint = if *fill { r##" fill="#fff" stroke="none""## } else { "" };
                body.push_str(&format!(r#"<circle cx="{}" cy="{}" r="{}"{paint}/>"#, num(*cx), num(*cy), num(*r)));
            }
            Part::Oval { x, y, w, h, dash } => {
                let d = dash.map(|(a, b)| format!(r#" stroke-dasharray="{} {}""#, num(a), num(b))).unwrap_or_default();
                body.push_str(&format!(r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}"{d}/>"#, num(x + w / 2.0), num(y + h / 2.0), num(w / 2.0), num(h / 2.0)));
            }
            Part::Arc { x, y, w, h, start, sweep } => {
                let (cx, cy, rx, ry) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
                let at = |deg: f32| (cx + rx * deg.to_radians().cos(), cy + ry * deg.to_radians().sin());
                let (x0, y0) = at(*start);
                let (x1, y1) = at(start + sweep);
                let large = i32::from(sweep.abs() > 180.0);
                let dir = i32::from(*sweep > 0.0);
                body.push_str(&format!(r#"<path d="M{} {}A{} {} 0 {large} {dir} {} {}"/>"#, num(x0), num(y0), num(rx), num(ry), num(x1), num(y1)));
            }
            Part::Path(d) => body.push_str(&format!(r#"<path d="{d}"/>"#)),
        }
    }
    let (cap, join) = if style == crate::look::IconStyle::Pixel { ("square", "miter") } else { ("round", "round") };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><g fill="none" stroke="#fff" stroke-width="{}" stroke-linecap="{cap}" stroke-linejoin="{join}">{body}</g></svg>"##,
        num(stroke)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_has_parts_inside_the_grid_and_an_android_name() {
        let mut names = std::collections::HashSet::new();
        for g in Glyph::ALL {
            assert!(names.insert(g.name()), "{g:?} twice");
            let parts = g.parts();
            assert!(!parts.is_empty(), "{g:?}");
            for p in &parts {
                if let Part::Line(xy) = p {
                    assert!(xy.len() >= 4 && xy.len() % 2 == 0, "{g:?}");
                    assert!(xy.iter().all(|v| (0.0..=24.0).contains(v)), "{g:?} leaves the grid");
                }
            }
            let svg = g.svg();
            assert!(svg.starts_with("<svg") && svg.ends_with("</svg>") && !svg.contains("NaN"), "{g:?}");
        }
        assert_eq!(names.len(), Glyph::ALL.len());
        assert_eq!(Glyph::ArrowLeft.name(), "ARROW_LEFT");
        assert_eq!(Glyph::Pdf.name(), "PDF");
        assert_eq!(Glyph::ToText.name(), "TO_TEXT");
        assert_eq!(Glyph::RectSelect.name(), "RECT_SELECT");
    }

    #[test]
    fn arcs_go_the_way_android_draws_them() {
        // The lock's shackle: from the left (180°) over the top to the right.
        let svg = svg_of(&[Part::Arc { x: 8.5, y: 4.5, w: 7.0, h: 7.0, start: 180.0, sweep: 180.0 }]);
        assert!(svg.contains(r#"d="M8.5 8A3.5 3.5 0 0 1 15.5 8""#), "{svg}");
        // The lasso's dashes and the laser's filled dot.
        assert!(Glyph::Lasso.svg().contains(r#"stroke-dasharray="3 2.6""#));
        assert!(Glyph::Laser.svg().contains(r##"fill="#fff" stroke="none""##));
    }

    #[test]
    fn designs_restyle_the_icons() {
        use crate::look::IconStyle;
        // n0te's own line is exactly the classic glyph.
        assert_eq!(Glyph::Pen.svg_styled(2.0, IconStyle::Line), Glyph::Pen.svg());
        let bold = Glyph::Pen.svg_styled(3.0, IconStyle::Line);
        assert!(bold.contains(r#"stroke-width="2.55""#), "{bold}");
        let pixel = Glyph::Check.svg_styled(2.0, IconStyle::Pixel);
        assert!(pixel.contains(r#"stroke-linecap="square""#) && pixel.contains(r#"points="4.5,12 10.5,16.5 19.5,7.5""#), "{pixel}");
        let hand = Glyph::Check.svg_styled(2.0, IconStyle::Hand);
        assert_ne!(hand, Glyph::Check.svg());
        assert_eq!(hand, Glyph::Check.svg_styled(2.0, IconStyle::Hand), "the same every time");
    }
}
