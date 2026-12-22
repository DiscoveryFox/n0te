//! The bar in every world's own form (tablet mode: the bar with the writing tools).
//! With N0TE_LOOK_SHOTS=<dir> it leaves pictures.

mod harness;

use harness::Harness;
use iced::Size;
use n0te_core::store::Library;
use n0te_desktop::app::Message;
use n0te_desktop::{App, Mode, demo, theme};

/// The designs are app-wide: one test at a time.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn temp_root(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("n0te-looks-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)))
}

/// A library with the demo notebook in the folder "Uni".
fn library(tag: &str) -> Harness {
    let root = temp_root(tag);
    let lib = Library::open(&root).unwrap();
    let id = demo::save_into(&lib);
    let nb = lib.load_notebook(&id).unwrap();
    nb.set_folder("Uni").unwrap();
    lib.save_notebook(&nb).unwrap();
    let size = Size::new(1440.0, 900.0);
    let mut h = Harness::new(App::new(&root), "tiny-skia", size, 1.0).expect("tiny-skia renderer");
    h.message(Message::WindowSize(size));
    h.frame();
    h
}

fn wear(h: &mut Harness, id: &str) {
    let t = theme::all().into_iter().find(|t| t.id == id).unwrap_or_else(|| panic!("no design {id}"));
    h.message(Message::SetTheme(t.id.as_str()));
    h.frame();
}

fn shot(h: &mut Harness, name: &str) {
    h.frame();
    if let Ok(dir) = std::env::var("N0TE_LOOK_SHOTS") {
        let _ = std::fs::create_dir_all(&dir);
        h.screenshot(std::path::Path::new(&dir).join(format!("{name}.png")));
    }
}

/// Each world's own bar form: everywhere the bar can be (four edges, floating, two rows,
/// folded) and in the bar editor, its buttons still work.
#[test]
fn every_world_gives_the_bar_its_form_and_it_works_everywhere() {
    use n0te_core::bars::{Place, Rows};
    use n0te_desktop::tablet::Tool;
    use n0te_desktop::tablet::toolbar::tool_id;
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    assert!(n0te_desktop::set_mode(Mode::Tablet));
    let mut h = library("forms");
    let nb = h.app.lib.notebook_ids().unwrap().remove(0);
    h.message(Message::Open(nb));
    h.events(&[]);
    h.events(&[]);
    fn settle(h: &mut Harness) {
        h.events(&[]);
        h.events(&[]);
        h.frame();
    }
    fn click(h: &mut Harness, id: iced::widget::Id) {
        let at = h.bounds_of(id.clone()).unwrap_or_else(|| panic!("{id:?} not on screen")).center();
        h.click(at);
        settle(h);
    }
    let start = h.app.settings.bars.clone();
    for design in ["skizzenbuch", "werkbank", "morgenzeitung", "arcade", "aquarell", "terminal", "nothing"] {
        wear(&mut h, design);
        h.app.bar.fold = None;
        settle(&mut h);
        for (name, place, rows) in [("top", Place::Top, Rows::One), ("bottom", Place::Bottom, Rows::Auto), ("left", Place::Left, Rows::Auto), ("right", Place::Right, Rows::Auto), ("float", Place::Float, Rows::Auto), ("two", Place::Top, Rows::Two)] {
            h.app.settings.bars = start.clone();
            for d in &mut h.app.settings.bars.bars {
                (d.place, d.rows) = (place, rows);
            }
            settle(&mut h);
            shot(&mut h, &format!("bar-{design}-{name}"));
            click(&mut h, tool_id("eraser"));
            assert_eq!(h.app.tablet.tool, Tool::Eraser, "{design} {name}");
            click(&mut h, tool_id("pen"));
            assert_eq!(h.app.tablet.tool, Tool::Pen, "{design} {name}");
        }
        h.app.settings.bars = start.clone();
        for d in &mut h.app.settings.bars.bars {
            d.folded = true;
        }
        settle(&mut h);
        shot(&mut h, &format!("bar-{design}-folded"));
        click(&mut h, n0te_desktop::editor::id("fold"));
        assert!(h.bounds_of(tool_id("eraser")).is_some(), "{design}: unfolded");
        h.app.settings.bars = start.clone();
        h.message(Message::Bar(n0te_desktop::bar_editor::Msg::Open(true)));
        settle(&mut h);
        assert!(h.app.bar_edit.open);
        shot(&mut h, &format!("bar-{design}-editor"));
        h.message(Message::Bar(n0te_desktop::bar_editor::Msg::Open(false)));
        settle(&mut h);
    }
    wear(&mut h, "nothing");
}
