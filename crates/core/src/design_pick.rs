//! Which design shows when (Einstellungen › Design): the one chosen, a design of its own for a
//! folder ("Eigenes Design je Ordner": the folder's notebooks and its library view open in it)
//! and "Tag und Nacht" (two designs, switching at sunrise and sunset or at fixed times).
//!
//! Lesbarkeits-Schutz: a design whose colours fail the checks ([`crate::design::legibility`]) is
//! never applied silently: [`pick`] falls back to the one chosen and says why.
//!
//! The apps keep the settings as strings (`folder_designs`, `day_design`, `night_design`,
//! `day_from`, `night_from`); this module reads and writes them and decides.

use crate::design::{self, Design, Problem};

/// When night begins and ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Schedule {
    /// At sunset and sunrise (worked out for the date, without a location: see [`sun_times`]).
    Sun,
    /// At fixed minutes after midnight: day from, night from.
    Fixed { day: u16, night: u16 },
}

impl Schedule {
    /// "sun" or "fixed:420-1140".
    pub fn to_text(self) -> String {
        match self {
            Schedule::Sun => "sun".into(),
            Schedule::Fixed { day, night } => format!("fixed:{day}-{night}"),
        }
    }

    pub fn from_text(s: &str) -> Schedule {
        let fixed = s.strip_prefix("fixed:").and_then(|r| r.split_once('-')).and_then(|(a, b)| Some((a.trim().parse::<u16>().ok()?, b.trim().parse::<u16>().ok()?)));
        match fixed {
            Some((day, night)) => Schedule::Fixed { day: day.min(1439), night: night.min(1439) },
            None => Schedule::Sun,
        }
    }
}

/// Day and night designs.
#[derive(Debug, Clone, PartialEq)]
pub struct DayNight {
    pub day: String,
    pub night: String,
    pub schedule: Schedule,
}

/// The moment to decide for, as the device's clock says it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Now {
    /// Minutes after local midnight (0 … 1439).
    pub minute: u16,
    /// Day of the year (1 … 366).
    pub day_of_year: u16,
    /// Local time minus UTC, in minutes (Berlin in winter: 60).
    pub utc_offset: i32,
}

/// Sunrise and sunset in local minutes after midnight for a day of the year at a latitude and
/// longitude (degrees; east positive). None near the poles (the sun doesn't rise or set).
/// NOAA's approximation, good to a few minutes.
pub fn sun_times(day_of_year: u16, lat: f32, lon: f32, utc_offset: i32) -> Option<(u16, u16)> {
    let g = 2.0 * std::f32::consts::PI / 365.0 * (day_of_year as f32 - 1.0);
    let eqtime = 229.18 * (0.000075 + 0.001868 * g.cos() - 0.032077 * g.sin() - 0.014615 * (2.0 * g).cos() - 0.040849 * (2.0 * g).sin());
    let decl = 0.006918 - 0.399912 * g.cos() + 0.070257 * g.sin() - 0.006758 * (2.0 * g).cos() + 0.000907 * (2.0 * g).sin() - 0.002697 * (3.0 * g).cos() + 0.00148 * (3.0 * g).sin();
    let phi = lat.to_radians();
    let cos_ha = (90.833_f32.to_radians().cos() / (phi.cos() * decl.cos())) - phi.tan() * decl.tan();
    if !(-1.0..=1.0).contains(&cos_ha) {
        return None;
    }
    let ha = cos_ha.acos().to_degrees();
    let noon = 720.0 - 4.0 * lon - eqtime + utc_offset as f32;
    let rise = (noon - 4.0 * ha).rem_euclid(1440.0);
    let set = (noon + 4.0 * ha).rem_euclid(1440.0);
    Some((rise.round() as u16 % 1440, set.round() as u16 % 1440))
}

/// Where n0te guesses it is without asking for the location: the middle of Germany's latitude,
/// the longitude of the time zone (15° per hour of offset, summer time taken off).
pub fn guess_place(utc_offset: i32, day_of_year: u16) -> (f32, f32) {
    // Central European summer time (end of March … end of October) is an hour ahead.
    let summer = (88..=300).contains(&day_of_year) && (90..=150).contains(&utc_offset);
    let zone = if summer { utc_offset - 60 } else { utc_offset };
    (51.0, zone as f32 / 4.0)
}

/// Whether it is night now.
pub fn is_night(dn: &DayNight, now: Now) -> bool {
    let (day, night) = match dn.schedule {
        Schedule::Fixed { day, night } => (day, night),
        Schedule::Sun => {
            let (lat, lon) = guess_place(now.utc_offset, now.day_of_year);
            sun_times(now.day_of_year, lat, lon, now.utc_offset).unwrap_or((420, 1140))
        }
    };
    let m = now.minute % 1440;
    if day <= night { !(day..night).contains(&m) } else { (night..day).contains(&m) }
}

// --- folders ------------------------------------------------------------------------------------

/// The folders with a design of their own: "folder path\tdesign id" lines.
pub fn parse_folders(s: &str) -> Vec<(String, String)> {
    s.lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(f, d)| (crate::notebook::folder_path(f), d.trim().to_string()))
        .filter(|(f, d)| !f.is_empty() && !d.is_empty())
        .collect()
}

pub fn format_folders(rules: &[(String, String)]) -> String {
    rules
        .iter()
        .filter(|(f, d)| !f.is_empty() && !d.is_empty())
        .map(|(f, d)| format!("{}\t{}", f.replace(['\t', '\n', '\r'], " "), d.replace(['\t', '\n', '\r'], "")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `rules` with `folder`'s design set (None or "": it follows its parents again).
pub fn set_folder(rules: &[(String, String)], folder: &str, design: Option<&str>) -> Vec<(String, String)> {
    let folder = crate::notebook::folder_path(folder);
    let mut out: Vec<(String, String)> = rules.iter().filter(|(f, _)| *f != folder).cloned().collect();
    if let Some(d) = design.filter(|d| !d.is_empty()) {
        out.push((folder, d.to_string()));
        out.sort();
    }
    out
}

/// The design of `folder` or of the nearest folder above it that has one.
pub fn folder_design<'a>(rules: &'a [(String, String)], folder: &str) -> Option<&'a str> {
    let mut f = crate::notebook::folder_path(folder);
    loop {
        if let Some((_, d)) = rules.iter().find(|(r, _)| *r == f) {
            return Some(d);
        }
        match f.rfind('/') {
            Some(i) => f.truncate(i),
            None => return None,
        }
    }
}

// --- deciding ------------------------------------------------------------------------------------

/// What decides the design.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// The design chosen in Einstellungen.
    pub chosen: String,
    /// Folder designs (only when "Eigenes Design je Ordner" is on).
    pub folders: Option<Vec<(String, String)>>,
    /// Day and night (only when "Tag und Nacht" is on).
    pub day_night: Option<DayNight>,
}

/// The design to show and, when one that was asked for couldn't be used, why (to tell the
/// person once). A folder's design wins over day and night; with day and night on, the chosen
/// design gives way to the day's design. `user` are the imported designs.
pub fn pick(plan: &Plan, folder: Option<&str>, now: Now, user: &[Design]) -> (String, Option<Problem>) {
    let exists = |id: &str| design::builtins().iter().chain(user.iter()).find(|d| d.id == id);
    let mut wanted: Vec<(String, &'static str, &'static str)> = Vec::new();
    if let (Some(rules), Some(f)) = (&plan.folders, folder) {
        if let Some(d) = folder_design(rules, f) {
            wanted.push((d.to_string(), "Design des Ordners", "the folder's design"));
        }
    }
    if let Some(dn) = &plan.day_night {
        if is_night(dn, now) {
            wanted.push((dn.night.clone(), "Nacht-Design", "night design"));
        } else {
            wanted.push((dn.day.clone(), "Tag-Design", "day design"));
        }
    }
    let mut why = None;
    for (id, de, en) in wanted {
        match exists(&id) {
            None => {
                why.get_or_insert(Problem::new("", format!("{de} „{id}“ gibt es nicht mehr"), format!("{en} \"{id}\" no longer exists")));
            }
            Some(d) => {
                let (errors, _) = design::legibility(&d.colors);
                if errors.is_empty() {
                    return (id, why);
                }
                why.get_or_insert(Problem::new("", format!("{de} „{}“ ist schwer lesbar ({}): n0te zeigt es nicht", d.name, errors[0].de), format!("{en} \"{}\" is hard to read ({}): n0te doesn't show it", d.name, errors[0].en)));
            }
        }
    }
    (plan.chosen.clone(), why)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(minute: u16, day: u16) -> Now {
        Now { minute, day_of_year: day, utc_offset: 60 }
    }

    #[test]
    fn the_sun_rises_and_sets_about_when_it_does_in_germany() {
        // Kassel (51.3 N, 9.5 E) on 21 June (CEST, +120): sunrise ~05:00, sunset ~21:40.
        let (rise, set) = sun_times(172, 51.3, 9.5, 120).unwrap();
        assert!((280..=320).contains(&rise), "rise {rise}");
        assert!((1280..=1320).contains(&set), "set {set}");
        // On 21 December (CET, +60): ~08:20 and ~16:20.
        let (rise, set) = sun_times(355, 51.3, 9.5, 60).unwrap();
        assert!((480..=520).contains(&rise) && (960..=1000).contains(&set), "{rise} {set}");
        // Without a location, from the time zone alone: within the hour.
        let (lat, lon) = guess_place(60, 355);
        let (r2, _) = sun_times(355, lat, lon, 60).unwrap();
        assert!((r2 as i32 - rise as i32).abs() < 60);
        assert!(sun_times(172, 80.0, 0.0, 0).is_none(), "midnight sun");
    }

    #[test]
    fn night_by_the_sun_or_by_the_clock() {
        let dn = DayNight { day: "light".into(), night: "night".into(), schedule: Schedule::Sun };
        assert!(is_night(&dn, at(23 * 60, 355)));
        assert!(!is_night(&dn, at(12 * 60, 355)));
        assert!(is_night(&dn, at(17 * 60 + 30, 355)), "winter evenings are dark");
        assert!(!is_night(&dn, at(17 * 60 + 30, 172)), "summer evenings aren't");
        let fixed = DayNight { schedule: Schedule::Fixed { day: 7 * 60, night: 19 * 60 }, ..dn.clone() };
        assert!(!is_night(&fixed, at(7 * 60, 1)) && is_night(&fixed, at(19 * 60, 1)) && is_night(&fixed, at(3 * 60, 1)));
        // Night shift: day from 20:00, night from 06:00.
        let odd = DayNight { schedule: Schedule::Fixed { day: 20 * 60, night: 6 * 60 }, ..dn };
        assert!(is_night(&odd, at(12 * 60, 1)) && !is_night(&odd, at(22 * 60, 1)));
        assert_eq!(Schedule::from_text(&Schedule::Fixed { day: 420, night: 1140 }.to_text()), Schedule::Fixed { day: 420, night: 1140 });
        assert_eq!(Schedule::from_text("sun"), Schedule::Sun);
        assert_eq!(Schedule::from_text("fixed:x"), Schedule::Sun);
    }

    #[test]
    fn folders_pass_their_design_down() {
        let rules = parse_folders("Uni\tmorgenzeitung\nUni/Analysis\tarcade\n\tbroken\nPrivat\t");
        assert_eq!(rules.len(), 2);
        assert_eq!(folder_design(&rules, "Uni/Analysis/Übungen"), Some("arcade"));
        assert_eq!(folder_design(&rules, "Uni/Physik"), Some("morgenzeitung"));
        assert_eq!(folder_design(&rules, "Privat"), None);
        assert_eq!(folder_design(&rules, ""), None);
        assert_eq!(parse_folders(&format_folders(&rules)), rules);
        let r = set_folder(&rules, "Uni/Analysis", None);
        assert_eq!(folder_design(&r, "Uni/Analysis"), Some("morgenzeitung"));
        let r = set_folder(&r, " Privat / Kochen ", Some("aquarell"));
        assert_eq!(folder_design(&r, "Privat/Kochen"), Some("aquarell"));
    }

    #[test]
    fn pick_prefers_the_folder_then_day_and_night_and_never_shows_an_unreadable_design() {
        let plan = Plan {
            chosen: "nothing".into(),
            folders: Some(vec![("Uni".into(), "morgenzeitung".into())]),
            day_night: Some(DayNight { day: "light".into(), night: "night".into(), schedule: Schedule::Fixed { day: 420, night: 1140 } }),
        };
        assert_eq!(pick(&plan, Some("Uni/Analysis"), at(1300, 10), &[]).0, "morgenzeitung");
        assert_eq!(pick(&plan, Some("Privat"), at(1300, 10), &[]).0, "night");
        assert_eq!(pick(&plan, None, at(600, 10), &[]).0, "light");
        let off = Plan { folders: None, day_night: None, ..plan.clone() };
        assert_eq!(pick(&off, Some("Uni"), at(600, 10), &[]), ("nothing".to_string(), None));
        // A design that is gone, or unreadable (an imported one edited by hand): the chosen one, and why.
        let gone = Plan { folders: Some(vec![("Uni".into(), "weg".into())]), day_night: None, ..plan.clone() };
        let (id, why) = pick(&gone, Some("Uni"), at(600, 10), &[]);
        assert_eq!(id, "nothing");
        assert!(why.unwrap().de.contains("gibt es nicht mehr"));
        let mut bad = design::builtins()[1].clone();
        bad.id = "grau".into();
        bad.colors.text = bad.colors.background;
        let grey = Plan { folders: Some(vec![("Uni".into(), "grau".into())]), day_night: None, ..plan };
        let (id, why) = pick(&grey, Some("Uni"), at(600, 10), &[bad]);
        assert_eq!(id, "nothing");
        assert!(why.unwrap().de.contains("schwer lesbar"));
    }
}
