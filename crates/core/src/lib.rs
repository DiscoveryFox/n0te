//! n0te-core: the notebook model shared by the tablet, laptop and phone apps.
//!
//! A notebook is an *index* document (the tree of groups, sheets and side sheets) plus one
//! document per sheet (its objects: strokes, later text, images, …). Documents are Loro CRDTs,
//! so every device keeps a full copy and concurrent edits merge without conflicts.

pub mod arrows;
pub mod bar_layout;
pub mod bars;
pub mod blocker;
pub mod board;
pub mod chrome;
pub mod browser;
pub mod design;
pub mod design_pick;
pub mod error;
pub mod fill;
pub mod follow;
pub mod format;
pub mod friends;
pub mod cover;
pub mod glyphs;
// 1.0 pkg M: the hold menu (card, bar, ring) and its tiles.
pub mod hold;
pub mod ids;
pub mod import;
pub mod ink;
pub mod instruments;
pub mod inklines;
pub mod laser;
pub mod layout;
pub mod linkcard;
pub mod look;
pub mod lookup;
pub mod notebook;
pub mod outline_drop;
// 1.0: "Seiten teilen" as a map of the notebook.
pub mod page_map;
pub mod paper;
pub mod panes;
// 1.0 Einstellungen (pkg E): the pen display, versions of releases, the settings' index and log.
pub mod pen_picture;
pub mod release;
pub mod settings_index;
pub mod settings_log;
pub mod pens;
pub mod pictures;
pub mod plot;
pub mod present;
// pkg2 T: Schnellzugriff, notebook tabs, the browser's lists between own devices, downloads/uploads.
pub mod quick;
pub mod webfiles;
pub mod websync;
pub mod webtabs;
pub mod reader;
pub mod scribble;
pub mod search;
pub mod shapes;
pub mod sheet;
pub mod snap;
pub mod sounds;
pub mod speech;
pub mod store;
pub mod tape;
pub mod toolbar;
// pkg G: own devices working together (settings everywhere, where a device is, Weitermachen).
pub mod together;
pub mod turn;
pub mod versions;
pub mod video;
pub mod webpage;
pub mod webnotes;
pub mod webmark;
pub mod webshare;
pub mod websource;
pub mod workshop;
pub mod ytdlp;

pub use error::{Error, Result};
