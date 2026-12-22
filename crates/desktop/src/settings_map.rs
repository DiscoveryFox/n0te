//! Where each setting of the index (core `settings_index`) lives in n0te Laptop and n0te
//! Tablet: its value as text ([`get`]), as people read it ([`shown`]), how it is set
//! ([`apply`], through the app's own messages, so everything a change does still happens) and
//! its value out of the box ([`default_of`], for "Zurücksetzen"). [`has`] says what shows on this
//! device right now. The settings screen (settings_ui.rs) builds its rows from the index and these.

use iced::Task;
use n0te_core::notebook::Background;
use n0te_core::settings_index::{self as idx, Entry, Kind, on};

use crate::app::{App, Message};
use crate::i18n::{Lang, lang, tr};
use crate::settings::Settings;
use crate::settings_ui::Msg;

/// This program's bit of core `settings_index::on`.
pub fn platform() -> u8 {
    if crate::ios::supported() {
        on::IPAD
    } else if crate::mode() == crate::Mode::Tablet {
        on::TABLET
    } else {
        on::LAPTOP
    }
}

pub fn en() -> bool {
    lang() == Lang::En
}

/// Whether `e` shows here now.
pub fn has(app: &App, e: &Entry) -> bool {
    if !e.exists_on(platform()) {
        return false;
    }
    let tablet = crate::mode() == crate::Mode::Tablet;
    match e.key {
        // Kept only by the Android app so far (the bucket's drag).
        "tool_fill" => false,
        "pen_test" | "pencil" | "pen_id" | "hold_menu" | "hold_tiles" => tablet,
        "web_desktop" => cfg!(target_os = "ios"),
        "formula_tex" => crate::latex::BUILTIN && !crate::ios::supported(),
        "update_auto" | "update_check" | "update_pre" => crate::updater::supported(),
        "web_block_off" => !app.settings.web_block_off.is_empty(),
        _ => true,
    }
}

fn b(v: bool) -> String {
    if v { "1".into() } else { "0".into() }
}

fn paper_key(p: Background) -> &'static str {
    match p {
        Background::Blank => "blank",
        Background::Lines => "lines",
        Background::Dots => "dots",
        Background::Cornell => "cornell",
        _ => "grid",
    }
}

fn paper_of(k: &str) -> Background {
    match k {
        "blank" => Background::Blank,
        "lines" => Background::Lines,
        "dots" => Background::Dots,
        "cornell" => Background::Cornell,
        _ => Background::Grid,
    }
}

/// The value of a setting kept in `st` (and the tablet's pen settings in `t`), as text.
fn value(st: &Settings, t: &crate::tablet::Tablet, key: &str) -> Option<String> {
    Some(match key {
        "person_name" => st.person_name.clone(),
        "guest_frames" => b(st.guest_frames),
        "share_view" => b(st.share_view),
        "remote_frame" => b(st.remote_frame),
        "plain_first" => b(st.plain_first),
        "sounds_on" => b(st.sounds_on),
        "folder_designs" => b(st.folder_designs),
        "day_night" => b(st.day_night),
        "night_design" => st.night_design.clone(),
        "night_when" => st.night_when.clone(),
        "decor_show" => b(st.decor),
        "decor_motion" => b(st.decor_motion),
        "bars_scope" => st.bars_scope.clone(),
        "gesture_two" => st.gesture_two.clone(),
        "gesture_three" => st.gesture_three.clone(),
        "gesture_pen" => st.gesture_pen.clone(),
        "left_handed" => b(st.left_handed),
        "pen_id" => st.pen_name.clone(),
        "pen_button" => t.barrel.to_string(),
        "pen_button2" => t.barrel2.to_string(),
        "pen_eraser_end" => t.eraser_end.to_string(),
        "finger_draws" => b(t.finger_draws),
        "write_flow" => b(t.write_flow),
        "pencil_opacity" => format!("{}", t.pencil_opacity),
        "hold_menu" => n0te_core::hold::Style::from_key(&st.hold_menu).key().to_string(),
        "momentum" => b(st.momentum),
        "formula_center" => b(st.formula_center),
        "formula_tex" => b(st.formula_tex),
        "paper" => paper_key(st.paper).into(),
        "spacing" => format!("{}", st.spacing_for(st.paper)),
        "pdf_chapters" => b(st.pdf_chapters),
        "page_gap_v" => format!("{}", st.row_gap),
        "page_gap_h" => format!("{}", st.side_gap),
        "snip_paper" => b(st.snip_paper),
        "picture_paper" => b(st.picture_paper),
        "page_scale" => st.page_scale.clone(),
        "jump_zoom" => format!("{}", st.jump_zoom),
        "many_panes" => b(st.many_panes),
        "web_engine" => st.web_engine.key().into(),
        "web_home" => st.web_home.clone(),
        "links_open" => if st.links_beside { "beside" } else { "here" }.into(),
        "web_desktop" => b(st.web_desktop),
        "web_dark" => b(st.web_dark),
        "web_restore" => b(st.web_restore),
        "web_guests_type" => b(st.web_guests_type),
        "web_block_ads" => b(st.web_block_ads),
        "web_block_cookies" => b(st.web_block_cookies),
        "web_sources" => b(st.web_sources),
        "web_cards" => b(st.web_cards),
        "web_mark_snap" => b(st.web_mark_snap),
        "web_mark_keep" => b(st.web_mark_keep),
        "video_ink_time" => b(st.video_ink_time),
        "video_pause_writing" => b(st.video_pause_writing),
        "video_back" => st.video_back.to_string(),
        "web_sync_marks" => b(st.web_sync_marks),
        "web_sync_history" => b(st.web_sync_history),
        "language" => st.language.clone(),
        "update_auto" => b(st.auto_update),
        "update_pre" => b(st.update_pre),
        _ => return None,
    })
}

/// The value of `key` here, as text ("1"/"0" for switches, a choice's value, a number).
pub fn get(app: &App, key: &str) -> Option<String> {
    if key == "display_name" {
        return Some(app.me.device_now.clone());
    }
    value(&app.settings, &app.tablet, key)
}

/// What `key` is out of the box (None: nothing to reset).
pub fn default_of(key: &str) -> Option<String> {
    if matches!(key, "person_name" | "display_name" | "pen_id" | "web_home" | "language") {
        return None;
    }
    value(&Settings::default(), &crate::tablet::Tablet::default(), key)
}

fn num(v: &str) -> f32 {
    v.trim().parse().unwrap_or(0.0)
}

/// `raw` as people read it ("An", "Radieren", "30 mm", "75 %").
pub fn shown(e: &Entry, raw: &str) -> String {
    let en = en();
    match e.kind {
        Kind::Switch => if raw == "1" { tr("An") } else { tr("Aus") }.to_string(),
        Kind::Select | Kind::Segments => e.choice(raw, en).map(str::to_string).unwrap_or_else(|| raw.to_string()),
        Kind::Counter | Kind::Slider => match e.unit {
            "%" => format!("{} %", crate::i18n::number(num(raw) * 100.0, 0)),
            // Page points as millimetres.
            "mm" => format!("{} mm", crate::i18n::number(num(raw) * 0.3528, if e.key == "spacing" { 1 } else { 0 })),
            u => format!("{raw} {u}"),
        },
        Kind::Text => match e.key {
            "pen_id" if raw.is_empty() => tr("Mein Stift").to_string(),
            _ => raw.to_string(),
        },
        _ => raw.to_string(),
    }
}

/// The slider's value in its own units for a raw value (sliders keep points and shares).
pub fn slider_value(e: &Entry, raw: &str) -> f32 {
    let v = num(raw);
    match e.key {
        "spacing" | "page_gap_v" | "page_gap_h" => v,
        _ => v,
    }
}

/// The range of a slider in the setting's own units: (lo, hi, step).
pub fn slider_range(e: &Entry) -> (f32, f32, f32) {
    match e.key {
        // The index has mm for people; the app keeps points.
        "spacing" => (8.0, 40.0, 0.5),
        "page_gap_v" | "page_gap_h" => (8.0, 120.0, 1.0),
        "pencil_opacity" => (0.15, 1.0, 0.05),
        _ => e.range,
    }
}

/// Sets `key` to `raw` through the app's own messages.
pub fn apply(app: &mut App, key: &str, raw: &str) -> Task<Message> {
    let on = raw == "1";
    use crate::tablet::Msg as T;
    let msg = match key {
        "person_name" => {
            app.me.field = raw.to_string();
            Message::Me(crate::me::Msg::Save)
        }
        "display_name" => {
            app.me.device = raw.to_string();
            Message::Me(crate::me::Msg::DeviceSave)
        }
        "guest_frames" => Message::GuestFrames(on),
        "share_view" => Message::ShareView(on),
        "remote_frame" => Message::RemoteFrame(on),
        "plain_first" => {
            app.settings.plain_first = on;
            crate::theme::set_plain(on);
            save(app);
            app.reopen();
            return Task::none();
        }
        "decor_show" => Message::DecorShow(on),
        "decor_motion" => Message::DecorMotion(on),
        "sounds_on" => {
            app.settings.sounds_on = on;
            crate::looks::set_sounds(on);
            crate::looks::sound(n0te_core::sounds::Cue::Toggle);
            save(app);
            return Task::none();
        }
        "folder_designs" | "day_night" | "night_design" | "night_when" => {
            match key {
                "folder_designs" => app.settings.folder_designs = on,
                "day_night" => app.settings.day_night = on,
                "night_design" => app.settings.night_design = raw.to_string(),
                _ => app.settings.night_when = raw.to_string(),
            }
            save(app);
            return Task::done(Message::DesignPick);
        }
        "pen_id" => {
            app.settings.pen_name = raw.trim().chars().filter(|c| !c.is_control()).take(40).collect();
            save(app);
            return Task::none();
        }
        "pen_button" | "pen_button2" | "pen_eraser_end" => {
            let Some(k) = crate::tablet::BARREL.iter().find(|(k, _)| *k == raw).map(|(k, _)| *k) else { return Task::none() };
            Message::Tablet(match key {
                "pen_button" => T::Barrel(k),
                "pen_button2" => T::Barrel2(k),
                _ => T::EraserEnd(k),
            })
        }
        "finger_draws" => Message::Tablet(T::FingerDraws(on)),
        "write_flow" => Message::Tablet(T::WriteFlow(on)),
        "pencil_opacity" => {
            app.tablet.pencil_opacity = num(raw).clamp(0.15, 1.0);
            app.tablet.save();
            return Task::none();
        }
        "hold_menu" => Message::Hold(crate::hold::Msg::Style(n0te_core::hold::Style::from_key(raw))),
        "momentum" => Message::Momentum(on),
        "formula_center" => Message::FormulaCenter(on),
        "formula_tex" => Message::SettingsUi(Msg::FormulaTex(on)),
        "paper" => Message::SettingsUi(Msg::Paper(paper_of(raw))),
        "spacing" => Message::SettingsUi(Msg::Spacing(num(raw))),
        "pdf_chapters" => Message::PdfChapters(on),
        "page_gap_v" => Message::SetRowGap(num(raw)),
        "page_gap_h" => Message::SetSideGap(num(raw)),
        "snip_paper" => Message::SettingsUi(Msg::SnipPaper(on)),
        "picture_paper" => Message::SettingsUi(Msg::PicturePaper(on)),
        "page_scale" => {
            let Some(v) = ["width", "page", "75", "100", "150"].into_iter().find(|v| *v == raw) else { return Task::none() };
            Message::SettingsUi(Msg::PageScale(v))
        }
        "jump_zoom" => Message::SettingsUi(Msg::JumpZoom(num(raw))),
        "many_panes" => Message::ManyPanes(on),
        "web_engine" => Message::SettingsUi(Msg::WebEngine(n0te_core::browser::Engine::from_key(raw))),
        "web_home" => {
            if raw.trim().is_empty() {
                Message::SettingsUi(Msg::WebHomeOwn(false))
            } else {
                app.settings_page.web_home = Some(raw.to_string());
                Message::SettingsUi(Msg::WebHomeSave)
            }
        }
        "links_open" => Message::LinksBeside(raw == "beside"),
        "web_desktop" => Message::SettingsUi(Msg::WebDesktop(on)),
        "web_dark" => Message::SettingsUi(Msg::WebDark(on)),
        "web_restore" => Message::SettingsUi(Msg::WebRestore(on)),
        "web_guests_type" => Message::SettingsUi(Msg::WebGuestsType(on)),
        "web_block_ads" => Message::SettingsUi(Msg::WebBlockAds(on)),
        "web_block_cookies" => Message::SettingsUi(Msg::WebBlockCookies(on)),
        "web_sources" => Message::SettingsUi(Msg::WebSources(on)),
        "web_cards" => Message::SettingsUi(Msg::WebCards(on)),
        "web_mark_snap" => Message::SettingsUi(Msg::WebMarkSnap(on)),
        "web_mark_keep" => Message::SettingsUi(Msg::WebMarkKeep(on)),
        "video_ink_time" => Message::SettingsUi(Msg::VideoInkTime(on)),
        "video_pause_writing" => Message::SettingsUi(Msg::VideoPauseWriting(on)),
        "video_back" => Message::SettingsUi(Msg::VideoBack(raw.parse().unwrap_or(2))),
        "web_sync_marks" => Message::SettingsUi(Msg::WebSyncMarks(on)),
        "web_sync_history" => Message::SettingsUi(Msg::WebSyncHistory(on)),
        "bars_scope" | "gesture_two" | "gesture_three" | "gesture_pen" | "left_handed" => Message::Bar(crate::bar_editor::Msg::Set(key_of(key), raw.to_string())),
        "language" => Message::Language(if matches!(raw, "de" | "en") { raw.to_string() } else { "auto".into() }),
        "update_auto" => Message::AutoUpdate(on),
        "update_pre" => {
            app.settings.update_pre = on;
            crate::updater::set_prerelease(on);
            save(app);
            // Look again: what is offered changed.
            return if on && app.settings.auto_update { Task::done(Message::CheckUpdate) } else { Task::none() };
        }
        _ => return Task::none(),
    };
    app.handle(msg)
}

/// A key of the bars' settings, kept as the index has it.
fn key_of(key: &str) -> &'static str {
    idx::ENTRIES.iter().find(|e| e.key == key).map_or("", |e| e.key)
}

fn save(app: &App) {
    if app.persist_settings {
        app.settings.save();
    }
}

/// What a Knopf (button row) says and does here; None: it doesn't show.
pub fn action(app: &App, key: &str) -> Option<(String, Option<Message>, bool)> {
    use crate::settings_ui::WebClear;
    Some(match key {
        "bar_share" => (tr("Teilen").into(), Some(Message::Bar(crate::bar_editor::Msg::Share)), false),
        "bar_load" => (tr("Laden").into(), Some(Message::Bar(crate::bar_editor::Msg::Load)), false),
        "web_block_off" => (tr("Alle wieder blockieren").into(), Some(Message::SettingsUi(Msg::WebBlockEverywhere)), false),
        "web_marks_clear" => (tr("Löschen").into(), Some(Message::SettingsUi(Msg::WebClear(Some(WebClear::Marks)))), true),
        "web_history_clear" => (tr("Löschen").into(), Some(Message::SettingsUi(Msg::WebClear(Some(WebClear::History)))), true),
        "web_cookies_clear" => (tr("Löschen").into(), Some(Message::SettingsUi(Msg::WebClear(Some(WebClear::Cookies)))), true),
        "workshop" => (tr("Öffnen").into(), Some(Message::Workshop(crate::workshop::Msg::Open)), false),
        "update_check" => {
            let busy = app.update == crate::updater::Status::Checking;
            (if busy { tr("Sucht …") } else { tr("Jetzt suchen") }.into(), (!busy).then_some(Message::CheckUpdate), false)
        }
        _ => return None,
    })
}

/// The second line of a Knopf's row, where it says something ("Aus auf 3 Seiten", "1.0.0 · aktuell").
pub fn action_note(app: &App, key: &str) -> Option<String> {
    use crate::i18n::trf;
    match key {
        "bar_share" => Some(app.settings.bars.active().name.clone()),
        "web_block_off" => Some(trf("Aus auf {} Seiten", &[&app.settings.web_block_off.len()])),
        "web_history_clear" => Some(trf("{} Seiten", &[&app.settings.web_history.len()])),
        _ => None,
    }
}

/// The value a Weiter row shows ("Rau, weich", "Rot, kurze Spur", "A4 hoch").
pub fn next_value(app: &App, key: &str) -> String {
    match key {
        "pencil" => format!("{} %", crate::i18n::number(app.tablet.pencil_opacity * 100.0, 0)),
        "laser" => laser_summary(app.settings.laser),
        "format" => {
            let (w, h) = (app.settings.new_w, app.settings.new_h);
            let name = n0te_core::format::find(w, h).map(|(f, _)| tr(f.name).to_string()).unwrap_or_else(|| format!("{:.0} × {:.0} mm", n0te_core::format::pt_to_mm(w), n0te_core::format::pt_to_mm(h)));
            if (w - h).abs() < 1.0 { name } else if w > h { format!("{name} {}", tr("quer")) } else { format!("{name} {}", tr("hoch")) }
        }
        "web_quick" => {
            let n = app.settings.web_quick.len();
            if n == 0 { tr("Noch keine").into() } else { n.to_string() }
        }
        "news" => crate::settings_ui::changes().first().map(|c| c.version.clone()).unwrap_or_default(),
        "hold_tiles" => String::new(),
        "folder_design_list" => {
            let n = n0te_core::design_pick::parse_folders(&app.settings.folder_rules).len();
            if n == 0 { tr("Noch keine").into() } else { n.to_string() }
        }
        _ => String::new(),
    }
}

/// The laser's look in words: "Rot, kurze Spur".
pub fn laser_summary(l: n0te_core::laser::Pointer) -> String {
    use n0te_core::laser::{COLOURS, Trail};
    const NAMES: [&str; 6] = ["Rot", "Grün", "Blau", "Gelb", "Magenta", "Weiß"];
    let colour = COLOURS.iter().position(|c| *c == l.colour).map_or(tr("Eigene Farbe"), |i| tr(NAMES[i]));
    let trail = match l.trail {
        Trail::Dot => tr("nur Punkt"),
        Trail::Short => tr("kurze Spur"),
        Trail::Long => tr("lange Spur"),
        Trail::Keep => tr("ganzer Weg"),
        Trail::Hover => tr("bleibt beim Stift"),
        Trail::Hold => tr("bleibt bis Taste"),
    };
    format!("{colour}, {trail}")
}

/// Every key whose row shows here (for the search's `hidden` and "Oft gebraucht").
pub fn shown_here(app: &App, e: &Entry) -> bool {
    has(app, e) && (matches!(e.kind, Kind::Block | Kind::Next | Kind::Button) || get(app, e.key).is_some())
}

/// The entries "Zurücksetzen" resets in `area` (rows with a default that differs).
pub fn resettable(app: &App, area: idx::Area) -> Vec<&'static Entry> {
    idx::ENTRIES
        .iter()
        .filter(|e| e.area == area && has(app, e) && !matches!(e.kind, Kind::Block | Kind::Next | Kind::Button | Kind::Text))
        .filter(|e| default_of(e.key).is_some_and(|d| get(app, e.key).is_some_and(|v| v != d)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_of_the_laptop_has_a_value_and_a_default() {
        let t = crate::tablet::Tablet::default();
        let st = Settings::default();
        for e in idx::ENTRIES.iter().filter(|e| e.exists_on(on::LAPTOP | on::TABLET) && matches!(e.kind, Kind::Switch | Kind::Segments | Kind::Select | Kind::Counter | Kind::Slider)) {
            if matches!(e.key, "tool_fill" | "web_desktop") {
                continue;
            }
            let v = value(&st, &t, e.key).unwrap_or_else(|| panic!("{}: no value here", e.key));
            if matches!(e.kind, Kind::Select | Kind::Segments) {
                assert!(e.choice(&v, false).is_some(), "{}: {v} is one of its choices", e.key);
            }
            if !matches!(e.key, "language") {
                assert!(default_of(e.key).is_some(), "{}: a default", e.key);
            }
        }
    }

    #[test]
    fn values_read_as_people_say_them() {
        let e = |k| idx::entry(k).unwrap();
        assert_eq!(shown(e("pen_button"), "mark"), "Markieren");
        assert_eq!(shown(e("jump_zoom"), "0.75"), "75 %");
        assert_eq!(shown(e("page_gap_v"), "36"), "13 mm");
        assert_eq!(shown(e("pen_id"), ""), "Mein Stift");
        assert_eq!(shown(e("web_dark"), "1"), "An");
        assert_eq!(paper_of(paper_key(Background::Dots)), Background::Dots);
    }
}
