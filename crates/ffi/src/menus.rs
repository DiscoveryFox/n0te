//! 1.0 pkg M: what the Android app's new menus need from the core — the hold menu's tiles (core
//! `hold`), what an invite link says before joining (sync `invite_facts`) and a QR code to show
//! an invite (the laptop draws it with iced's widget, the same `qrcode` crate).

use n0te_core::hold::{self, Spot, Style, Tile};

/// Where a finger is held (core `hold::Spot`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct FfiHoldSpot {
    pub read_only: bool,
    pub board: bool,
    pub text_page: bool,
    pub paste: bool,
    pub link: bool,
    pub loupe_open: bool,
    pub loupe: bool,
    pub space: bool,
    pub off_page: bool,
}

fn spot(s: FfiHoldSpot) -> Spot {
    Spot { read_only: s.read_only, board: s.board, text_page: s.text_page, paste: s.paste, link: s.link, loupe_open: s.loupe_open, loupe: s.loupe, space: s.space, text_on_boards: true, pictures_on_text: true, off_page: s.off_page }
}

/// What the hold menu shows at a spot, for the user's tiles (the setting's text): the tiles in
/// their order, what "Mehr" lists, whether the page's row shows, the ring's wedges ("" = Mehr).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiHoldMenu {
    pub tiles: Vec<String>,
    pub more: Vec<String>,
    pub page_row: bool,
    pub ring: Vec<String>,
    pub anything: bool,
}

#[uniffi::export]
pub fn hold_menu(setting: String, s: FfiHoldSpot) -> FfiHoldMenu {
    let mine = hold::parse(&setting);
    let s = spot(s);
    FfiHoldMenu {
        tiles: hold::shown(&mine, &s).iter().map(|t| t.key().to_string()).collect(),
        more: hold::more(&mine, &s).iter().map(|t| t.key().to_string()).collect(),
        page_row: hold::page_row(&s),
        ring: hold::ring(&mine, &s).iter().map(|t| t.map(|t| t.key()).unwrap_or("").to_string()).collect(),
        anything: hold::anything(&mine, &s),
    }
}

/// The user's tiles (keys, in order) from the setting's text.
#[uniffi::export]
pub fn hold_tiles(setting: String) -> Vec<String> {
    hold::parse(&setting).iter().map(|t| t.key().to_string()).collect()
}

/// The setting's text for tiles (keys) as the settings sort them.
#[uniffi::export]
pub fn hold_tiles_text(keys: Vec<String>) -> String {
    let tiles: Vec<Tile> = keys.iter().filter_map(|k| Tile::from_key(k)).collect();
    hold::text(&tiles)
}

/// Every tile's key, in the settings' order.
#[uniffi::export]
pub fn hold_all_tiles() -> Vec<String> {
    Tile::ALL.iter().map(|t| t.key().to_string()).collect()
}

/// A tile's name and its short name (the bar, the ring).
#[uniffi::export]
pub fn hold_tile_label(key: String, short: bool) -> String {
    Tile::from_key(&key).map(|t| if short { t.short() } else { t.label() }).unwrap_or_default().to_string()
}

/// The style a setting names ("card" for anything unknown).
#[uniffi::export]
pub fn hold_style(setting: String) -> String {
    Style::from_key(&setting).key().to_string()
}

/// The ring's wedge a drag points at from its middle (screen px, y down); -1 in the hole.
#[uniffi::export]
pub fn hold_ring_wedge(dx: f32, dy: f32, n: u32, dead: f32) -> i32 {
    hold::ring_wedge(dx, dy, n as usize, dead).map_or(-1, |i| i as i32)
}

/// What an invite link says before joining (sync `invite_facts`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiInviteFacts {
    pub title: String,
    pub owner_name: String,
    pub write: bool,
    pub expires: u64,
    pub pin: bool,
    pub approve: bool,
    pub person: bool,
}

/// The facts of the first invite link in `text`; None when there is none (or it was changed).
#[uniffi::export]
pub fn invite_facts(text: String) -> Option<FfiInviteFacts> {
    let f = n0te_sync::proto::invite_facts(&text).ok()?;
    Some(FfiInviteFacts { title: f.title, owner_name: f.owner_name, write: f.write, expires: f.expires, pin: f.pin, approve: f.approve, person: f.person })
}

/// A QR code: `size` modules across, row by row (true = dark).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiQr {
    pub size: u32,
    pub dark: Vec<bool>,
}

/// `text` as a QR code (error correction M, as iced's widget); None when it doesn't fit one.
#[uniffi::export]
pub fn qr_code(text: String) -> Option<FfiQr> {
    // A long text (a friend's code) with less spare data: larger squares read better off a screen
    // than spare ones, and nothing on a screen is torn or stained.
    let level = if text.len() > 300 { qrcode::EcLevel::L } else { qrcode::EcLevel::M };
    let code = qrcode::QrCode::with_error_correction_level(text.as_bytes(), level).ok()?;
    let size = code.width() as u32;
    let dark = code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
    Some(FfiQr { size, dark })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain() -> FfiHoldSpot {
        FfiHoldSpot { read_only: false, board: false, text_page: false, paste: false, link: false, loupe_open: false, loupe: true, space: true, off_page: false }
    }

    #[test]
    fn long_codes_get_larger_squares() {
        // As long as a friend's code.
        let link = format!("n0te://friend/{}", "aZ9_".repeat(183));
        assert_eq!(link.len(), 746);
        assert_eq!(qr_code(link).unwrap().size, 93);
        assert_eq!(qr_code("n0te://pair/abc".into()).unwrap().size, 25);
    }

    #[test]
    fn the_hold_menu_through_the_ffi() {
        let m = hold_menu(String::new(), plain());
        assert_eq!(m.tiles, vec!["select", "text", "picture", "graph", "space", "loupe", "web", "video"]);
        assert!(m.more.contains(&"pdf".to_string()) && !m.more.contains(&"link".to_string()));
        assert!(m.page_row && m.anything);
        assert_eq!(m.ring.len(), 8);
        assert_eq!(m.ring[7], "");
        let read = hold_menu("text,laser".into(), FfiHoldSpot { read_only: true, ..plain() });
        assert_eq!(read.tiles, vec!["laser"]);
        assert!(!read.page_row);
        assert_eq!(hold_tiles_text(vec!["laser".into(), "nope".into(), "text".into()]), "laser,text");
        assert_eq!(hold_tiles("none".into()), Vec::<String>::new());
        assert_eq!(hold_all_tiles().len(), 14);
        assert_eq!(hold_tile_label("select".into(), true), "Auswahl");
        assert_eq!(hold_style("ring".into()), "ring");
        assert_eq!(hold_style("?".into()), "card");
        assert_eq!(hold_ring_wedge(0.0, -90.0, 8, 30.0), 6);
        assert_eq!(hold_ring_wedge(1.0, 1.0, 8, 30.0), -1);
    }

    #[test]
    fn a_qr_code_and_no_facts_for_what_is_no_invite() {
        let q = qr_code("https://discoveryfox.github.io/n0te/j#ABC".into()).unwrap();
        assert!(q.size >= 21 && q.dark.len() == (q.size * q.size) as usize);
        // The finder pattern's corner is dark.
        assert!(q.dark[0]);
        assert_eq!(invite_facts("kein Link".into()), None);
    }
}
