//! What the import (and export) dialogs offer, the same on every device: the folder for a new notebook (the
//! ones used lately first, then all of them as a tree, searchable — a strip of tiles was lost
//! with many folders), where a PDF's pages go in a notebook (at the start, after a page, at the
//! end), and the PDFs to suggest (the ones taken in lately first, then the newest files).

use crate::notebook::{ExportOrder, Notebook, OutlineRow, folder_path};

/// A folder to choose: its path, its name, the path it lies in ("Uni › WS26", "" at the top)
/// and how deep it is (0 at the top).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderChoice {
    pub path: String,
    pub name: String,
    pub within: String,
    pub depth: usize,
}

impl FolderChoice {
    fn of(path: &str) -> FolderChoice {
        let parts: Vec<&str> = path.split('/').collect();
        let name = parts.last().copied().unwrap_or_default().to_string();
        FolderChoice { path: path.to_string(), name, within: parts[..parts.len().saturating_sub(1)].join(" › "), depth: parts.len().saturating_sub(1) }
    }
}

/// The folders to choose from: `recent` (used lately) and `all` (the rest of the list).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderChoices {
    pub recent: Vec<FolderChoice>,
    pub all: Vec<FolderChoice>,
}

/// The folders to offer. `folders`: every folder there is (paths; their parents count too).
/// `used`: the folders of the notebooks, the one changed last first (repeats and "" are fine;
/// the folder chosen last may go first) — the recent ones are the first `max_recent` of them.
/// Without a `query`: the recent ones, then every folder as a tree (parents before their
/// subfolders, by name; the recent ones again, in their place). With one: only the folders
/// whose path holds every word of it (any case), the recent ones first, each once.
pub fn folder_choices<'a>(folders: impl IntoIterator<Item = &'a str>, used: impl IntoIterator<Item = &'a str>, query: &str, max_recent: usize) -> FolderChoices {
    let mut every: Vec<String> = Vec::new();
    for f in folders {
        let f = folder_path(f);
        let parts: Vec<&str> = f.split('/').filter(|p| !p.is_empty()).collect();
        for i in 1..=parts.len() {
            let p = parts[..i].join("/");
            if !every.contains(&p) {
                every.push(p);
            }
        }
    }
    // A tree: compared part by part, so "Uni/WS26" follows "Uni" and comes before "Uni2".
    every.sort_by(|a, b| a.split('/').map(str::to_lowercase).cmp(b.split('/').map(str::to_lowercase)));
    let mut recent: Vec<String> = Vec::new();
    for f in used {
        let f = folder_path(f);
        if !f.is_empty() && !recent.contains(&f) && every.contains(&f) {
            recent.push(f);
        }
        if recent.len() >= max_recent {
            break;
        }
    }
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return FolderChoices { recent: recent.iter().map(|f| FolderChoice::of(f)).collect(), all: every.iter().map(|f| FolderChoice::of(f)).collect() };
    }
    let hits = |f: &String| {
        let l = f.to_lowercase();
        words.iter().all(|w| l.contains(w.as_str()))
    };
    let recent: Vec<String> = recent.into_iter().filter(hits).collect();
    let all = every.iter().filter(|f| hits(f) && !recent.contains(f)).map(|f| FolderChoice::of(f)).collect();
    FolderChoices { recent: recent.iter().map(|f| FolderChoice::of(f)).collect(), all }
}

/// Where a PDF's pages go in a notebook.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Place {
    /// Before the first page.
    Start,
    /// Right after this main page (its outline node), inside its group.
    After(String),
    /// After the last page.
    #[default]
    End,
}

impl Place {
    /// As a word ("start", "end", "after:<node>"), e.g. between the dialog and the notebook.
    pub fn key(&self) -> String {
        match self {
            Place::Start => "start".into(),
            Place::End => "end".into(),
            Place::After(n) => format!("after:{n}"),
        }
    }

    /// From [`Place::key`]; anything else (an older app's "") is the end.
    pub fn from_key(s: &str) -> Place {
        match s {
            "start" => Place::Start,
            s => s.strip_prefix("after:").filter(|n| !n.is_empty()).map(|n| Place::After(n.to_string())).unwrap_or(Place::End),
        }
    }
}

/// Where pages placed at `place` go in a notebook with this outline (all groups open):
/// (parent group, index in it). After a page: right behind it in its group; a page that isn't
/// there (deleted meanwhile): the end.
pub fn position(rows: &[OutlineRow], place: &Place) -> (Option<String>, usize) {
    let depth = |r: &OutlineRow| match r {
        OutlineRow::Group { depth, .. } | OutlineRow::Sheet { depth, .. } => *depth as usize,
    };
    let end = (None, rows.iter().filter(|r| depth(r) == 0).count());
    let node = match place {
        Place::Start => return (None, 0),
        Place::End => return end,
        Place::After(n) => n,
    };
    let mut stack: Vec<String> = Vec::new();
    let mut counts: std::collections::HashMap<Option<String>, usize> = std::collections::HashMap::new();
    for r in rows {
        stack.truncate(depth(r));
        let parent = stack.last().cloned();
        let i = *counts.entry(parent.clone()).or_default();
        counts.insert(parent.clone(), i + 1);
        match r {
            OutlineRow::Sheet { node: n, .. } if n == node => return (parent, i + 1),
            OutlineRow::Group { node: g, .. } => stack.push(g.clone()),
            _ => {}
        }
    }
    end
}

/// What an export will hold, in the PDF's order: the sheets (all, or the `selected` ones), side
/// sheets right after their page or all at the end (`order`) — the export's preview.
pub fn export_list(nb: &Notebook, selected: Option<&[String]>, order: ExportOrder) -> Vec<String> {
    let all = nb.sheet_order_by(order);
    match selected {
        None => all,
        // As listed (each once, only the notebook's own).
        Some(sel) if order == ExportOrder::AsListed => {
            let mut out: Vec<String> = Vec::with_capacity(sel.len());
            for id in sel {
                if all.contains(id) && !out.contains(id) {
                    out.push(id.clone());
                }
            }
            out
        }
        Some(sel) => all.into_iter().filter(|id| sel.contains(id)).collect(),
    }
}

/// A PDF to suggest: where it is and when it was changed or taken in last (ms since 1970).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentFile {
    pub path: String,
    pub at: u64,
    /// Taken into n0te before (else just found, e.g. in Downloads).
    pub used: bool,
}

/// The PDFs to suggest, at most `max`: the ones taken in lately (`used`: path and when, the
/// newest first) before the files found (`found`: path and when changed), each once, the
/// newest first in each part. A used one that is gone (`exists` says no) is left out.
pub fn recent_files(used: &[(String, u64)], found: &[(String, u64)], exists: impl Fn(&str) -> bool, max: usize) -> Vec<RecentFile> {
    let mut out: Vec<RecentFile> = Vec::new();
    let mut used: Vec<&(String, u64)> = used.iter().collect();
    used.sort_by_key(|u| std::cmp::Reverse(u.1));
    for (p, at) in used {
        if !out.iter().any(|r| r.path == *p) && exists(p) {
            out.push(RecentFile { path: p.clone(), at: *at, used: true });
        }
    }
    let mut found: Vec<&(String, u64)> = found.iter().collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.1));
    for (p, at) in found {
        if !out.iter().any(|r| r.path == *p) {
            out.push(RecentFile { path: p.clone(), at: *at, used: false });
        }
    }
    out.truncate(max);
    out
}

/// `path` noted as taken in at `at` (ms) in the list of the ones taken in lately (newest
/// first, each once, at most `max`).
pub fn note_used(list: &[(String, u64)], path: &str, at: u64, max: usize) -> Vec<(String, u64)> {
    let mut out = vec![(path.to_string(), at)];
    out.extend(list.iter().filter(|(p, _)| p != path).cloned());
    out.truncate(max);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notebook::{Background, Notebook, SheetSpec};

    fn paths(v: &[FolderChoice]) -> Vec<&str> {
        v.iter().map(|c| c.path.as_str()).collect()
    }

    #[test]
    fn folders_come_as_a_tree_with_the_recent_ones_first() {
        let folders = ["Uni/WS26/Analysis", "Privat", "uni2", "Uni/SS25", "HM1/Klausurvorbereitung/Aufgaben"];
        let c = folder_choices(folders, ["", "Uni/SS25", "Privat", "Uni/SS25", "Gone"], "", 3);
        assert_eq!(paths(&c.recent), ["Uni/SS25", "Privat"], "each once, only folders that are there");
        assert_eq!(
            paths(&c.all),
            ["HM1", "HM1/Klausurvorbereitung", "HM1/Klausurvorbereitung/Aufgaben", "Privat", "Uni", "Uni/SS25", "Uni/WS26", "Uni/WS26/Analysis", "uni2"],
            "parents first (made up where only a subfolder names them), by name"
        );
        let a = &c.all[2];
        assert_eq!((a.name.as_str(), a.within.as_str(), a.depth), ("Aufgaben", "HM1 › Klausurvorbereitung", 2));
        assert_eq!((c.all[0].within.as_str(), c.all[0].depth), ("", 0));
        // At most `max_recent`.
        assert_eq!(folder_choices(folders, ["Privat", "Uni", "HM1"], "", 2).recent.len(), 2);
    }

    #[test]
    fn a_search_finds_folders_by_any_part_of_their_path() {
        let folders = ["Uni/WS26/Analysis", "Privat", "Uni/SS25", "HM1/Klausurvorbereitung"];
        let c = folder_choices(folders, ["Uni/SS25"], "uni", 4);
        assert_eq!(paths(&c.recent), ["Uni/SS25"]);
        assert_eq!(paths(&c.all), ["Uni", "Uni/WS26", "Uni/WS26/Analysis"], "the recent one not twice");
        let c = folder_choices(folders, ["Uni/SS25"], "ws ana", 4);
        assert!(c.recent.is_empty());
        assert_eq!(paths(&c.all), ["Uni/WS26/Analysis"], "every word");
        assert!(folder_choices(folders, std::iter::empty(), "xyz", 4).all.is_empty());
    }

    #[test]
    fn pages_go_at_the_start_after_a_page_or_at_the_end() {
        let nb = Notebook::create(1, "p").unwrap();
        let (a, _) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Blank)).unwrap();
        let g = nb.add_group(None, 1, "G").unwrap();
        let (b, _) = nb.add_sheet(Some(&g), 0, &SheetSpec::a4(Background::Blank)).unwrap();
        nb.add_sheet(Some(&g), 1, &SheetSpec::a4(Background::Blank)).unwrap();
        let rows = nb.outline(true);
        assert_eq!(position(&rows, &Place::Start), (None, 0));
        assert_eq!(position(&rows, &Place::After(a)), (None, 1));
        assert_eq!(position(&rows, &Place::After(b)), (Some(g), 1), "inside its group");
        assert_eq!(position(&rows, &Place::End), (None, 2));
        assert_eq!(position(&rows, &Place::After("gone".into())), (None, 2));
        for p in [Place::Start, Place::End, Place::After("n1".into())] {
            assert_eq!(Place::from_key(&p.key()), p);
        }
        assert_eq!((Place::from_key(""), Place::from_key("after:")), (Place::End, Place::End));
    }

    #[test]
    fn the_export_preview_lists_the_sheets_in_the_pdfs_order() {
        use crate::notebook::Side;
        let nb = Notebook::create(1, "p").unwrap();
        let (a, sa) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Blank)).unwrap();
        let (_, sb) = nb.add_sheet(None, 1, &SheetSpec::a4(Background::Blank)).unwrap();
        let (_, right) = nb.add_side_sheet(&a, Side::Right, 0, &SheetSpec::a4(Background::Blank)).unwrap();
        assert_eq!(export_list(&nb, None, ExportOrder::Inline), vec![sa.clone(), right.clone(), sb.clone()]);
        assert_eq!(export_list(&nb, None, ExportOrder::SidesAtEnd), vec![sa.clone(), sb.clone(), right.clone()]);
        assert_eq!(export_list(&nb, Some(&[right.clone(), sa.clone()]), ExportOrder::Inline), vec![sa.clone(), right.clone()], "the picked ones in the PDF's order");
        // As listed (dragged by hand): that order, each once, nothing foreign; none listed: as inline.
        assert_eq!(export_list(&nb, Some(&[right.clone(), sb.clone(), right.clone(), "x".into(), sa.clone()]), ExportOrder::AsListed), vec![right.clone(), sb.clone(), sa.clone()]);
        assert_eq!(export_list(&nb, None, ExportOrder::AsListed), vec![sa, right, sb]);
    }

    #[test]
    fn pdfs_taken_in_lately_come_before_the_newest_files() {
        let used = vec![("/d/Blatt.pdf".to_string(), 50), ("/d/Alt.pdf".to_string(), 10), ("/gone.pdf".to_string(), 60)];
        let found = vec![("/d/Neu.pdf".to_string(), 90), ("/d/Blatt.pdf".to_string(), 95), ("/d/Mitte.pdf".to_string(), 40)];
        let r = recent_files(&used, &found, |p| p != "/gone.pdf", 4);
        let got: Vec<(&str, bool)> = r.iter().map(|f| (f.path.as_str(), f.used)).collect();
        assert_eq!(got, [("/d/Blatt.pdf", true), ("/d/Alt.pdf", true), ("/d/Neu.pdf", false), ("/d/Mitte.pdf", false)]);
        let list = note_used(&used, "/d/Alt.pdf", 99, 2);
        assert_eq!(list, vec![("/d/Alt.pdf".to_string(), 99), ("/d/Blatt.pdf".to_string(), 50)]);
    }
}
