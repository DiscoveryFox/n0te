//! A scripted walk through the app for checks without hands (`N0TE_TOUR=1`): the iPad
//! simulator in CI (.github/workflows, scripts/ios-sim-tour.sh) can't be tapped or drawn on,
//! so the app does it itself while the runner takes screenshots: the library (with the demo
//! notebook when it is empty), a notebook opened, strokes drawn through the same path the pen
//! takes (`App::on_pen`), the marker, the settings, an invite link, then the import list and
//! a PDF imported from it (CI puts one into the app's Documents: pdfium works). One step every
//! [`step`]; the log says which step runs when ("n0te tour: …"), so the screenshots can be
//! matched up.

use std::time::Duration;

use iced::Subscription;
use iced::futures::StreamExt;

use crate::app::{App, Message};
use crate::tablet::pen::{PenEvent, Phase, Sample};

/// The time between two steps (the simulator in CI is slow to start and to draw):
/// `N0TE_TOUR_STEP` seconds, else 6.
pub fn step() -> Duration {
    let secs = std::env::var("N0TE_TOUR_STEP").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(6);
    Duration::from_secs(secs.clamp(1, 120))
}

/// Whether the tour runs (`N0TE_TOUR=1`).
pub fn enabled() -> bool {
    std::env::var_os("N0TE_TOUR").is_some_and(|v| v == "1")
}

/// Step numbers, one every [`step`] (none unless [`enabled`]).
pub fn subscription() -> Subscription<usize> {
    if !enabled() {
        return Subscription::none();
    }
    Subscription::run(|| {
        let (tx, rx) = iced::futures::channel::mpsc::unbounded();
        std::thread::spawn(move || {
            let wait = step();
            for step in 0.. {
                std::thread::sleep(wait);
                if tx.unbounded_send(step).is_err() {
                    return;
                }
            }
        });
        rx.boxed()
    })
}

/// A wavy line of pen samples across `r` (window px), as a hand would write it.
fn wave(r: iced::Rectangle, row: f32, pressure: f32) -> Vec<Sample> {
    let (x0, w) = (r.x + r.width * 0.15, r.width * 0.6);
    let y0 = r.y + r.height * row;
    (0..120)
        .map(|i| {
            let t = i as f32 / 119.0;
            Sample { x: x0 + w * t, y: y0 + (t * 18.0).sin() * 14.0, pressure: pressure * (0.7 + 0.3 * (t * 9.0).sin().abs()), tilt: (20.0, -10.0), t_ms: i * 4 }
        })
        .collect()
}

impl App {
    /// Does tour step `step`.
    pub(crate) fn tour(&mut self, step: usize) -> iced::Task<Message> {
        let say = |what: &str| eprintln!("n0te tour: step {step}: {what}");
        match step {
            0 => {
                if self.entries.is_empty() {
                    say("demo notebook into the empty library");
                    let _ = crate::demo::save_into(&self.lib);
                } else {
                    say("library");
                }
                self.handle(Message::Refresh)
            }
            1 => match self.entries.first().map(|e| e.id.clone()) {
                Some(id) => {
                    say("open the first notebook");
                    self.handle(Message::Open(id))
                }
                None => {
                    say("no notebook to open");
                    iced::Task::none()
                }
            },
            2 | 3 => {
                let Some(area) = self.ink_areas().into_iter().max_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height))) else {
                    say("no canvas to draw on");
                    return iced::Task::none();
                };
                if step == 3 {
                    say("highlighter");
                    let _ = self.on_tablet(crate::tablet::Msg::Tool(crate::tablet::Tool::Marker));
                } else {
                    say("pen strokes");
                }
                let mut tasks = Vec::new();
                for (k, row) in [0.3f32, 0.42, 0.54].into_iter().enumerate() {
                    let mut s = wave(area, row + step as f32 * 0.01, 0.35 + k as f32 * 0.2);
                    let first = s.remove(0);
                    let last = s.pop().unwrap_or(first);
                    for (phase, samples) in [(Phase::Down, vec![first]), (Phase::Move, s), (Phase::Up, vec![last])] {
                        tasks.push(self.on_pen(PenEvent { phase, samples, eraser: false, barrel: false, button2: false, real: true }));
                    }
                }
                iced::Task::batch(tasks)
            }
            4 => {
                say("settings");
                self.handle(Message::ShowSettings(true))
            }
            5 => {
                say("back to the notebook, pen again");
                let _ = self.on_tablet(crate::tablet::Msg::Tool(crate::tablet::Tool::Pen));
                self.handle(Message::ShowSettings(false))
            }
            6 => {
                say("an invite link as if opened from outside");
                self.handle(Message::HandedOver("n0te://invite/AAECAwQF-_x9".into()))
            }
            7 => {
                say("back to the library, the import list");
                let _ = self.handle(Message::CancelJoin);
                let _ = self.handle(Message::Back);
                self.handle(Message::ShowImports(true))
            }
            8 => match self.pdfs.first().map(|(p, _)| p.clone()) {
                Some(pdf) => {
                    eprintln!("n0te tour: step {step}: import {}", pdf.display());
                    let _ = self.handle(Message::ShowImports(false));
                    self.handle(Message::ImportPdf(pdf))
                }
                None => {
                    say("no PDF to import");
                    self.handle(Message::ShowImports(false))
                }
            },
            9 => {
                // The iPad: the app opens an invite link itself, which iOS hands to the app
                // delegate as any link opened with n0te (from outside it asks first).
                if crate::ios::supported() {
                    say("an invite link through iOS (the app delegate)");
                    let _ = crate::ios::open(std::ffi::OsStr::new("n0te://invite/AAECAwQF-ipad"));
                } else {
                    say("done");
                }
                iced::Task::none()
            }
            10 if crate::ios::supported() => {
                // Block letters "HI" (page points) through the handwriting reader (Vision).
                let line = |x0: f32, y0: f32, x1: f32, y1: f32| -> Vec<n0te_core::ink::InkPoint> {
                    (0..=20).map(|i| i as f32 / 20.0).map(|t| n0te_core::ink::InkPoint { x: x0 + (x1 - x0) * t, y: y0 + (y1 - y0) * t, pressure: 0.6, t_ms: (t * 200.0) as u32 }).collect()
                };
                // "HALLO" in block capitals, 40 pt high, as a hand prints them.
                let o = |cx: f32| -> Vec<n0te_core::ink::InkPoint> {
                    (0..=40).map(|i| i as f32 / 40.0 * std::f32::consts::TAU).map(|a| n0te_core::ink::InkPoint { x: cx + 12.0 * a.sin(), y: 20.0 - 20.0 * a.cos(), pressure: 0.6, t_ms: (a * 40.0) as u32 }).collect()
                };
                let strokes = [
                    line(0.0, 0.0, 0.0, 40.0),
                    line(24.0, 0.0, 24.0, 40.0),
                    line(0.0, 20.0, 24.0, 20.0),
                    line(34.0, 40.0, 46.0, 0.0),
                    line(46.0, 0.0, 58.0, 40.0),
                    line(38.0, 26.0, 54.0, 26.0),
                    line(68.0, 0.0, 68.0, 40.0),
                    line(68.0, 40.0, 88.0, 40.0),
                    line(98.0, 0.0, 98.0, 40.0),
                    line(98.0, 40.0, 118.0, 40.0),
                    o(140.0),
                ];
                let refs: Vec<&[n0te_core::ink::InkPoint]> = strokes.iter().map(|s| s.as_slice()).collect();
                let read = crate::tablet::recognize::read_line(&refs);
                eprintln!("n0te tour: step {step}: handwriting read by Vision: {read:?}");
                iced::Task::none()
            }
            11 if crate::ios::supported() => {
                // iPadOS's on-screen keyboard (no hardware keyboard in the simulator): the
                // search field takes the focus, the keyboard comes up, the view moves clear.
                say("the on-screen keyboard for the search field");
                let _ = self.handle(Message::CancelJoin);
                iced::widget::operation::focus(crate::shelf::search_id())
            }
            12 if crate::ios::supported() => {
                say("the QR scanner (the camera)");
                // The search field lets go of the focus (the keyboard goes down).
                let unfocus: iced::Task<Message> = iced::advanced::widget::operate(iced::advanced::widget::operation::focusable::unfocus());
                let scan = self.handle(Message::Scan(crate::webcam::Msg::Open(crate::webcam::Purpose::Pair)));
                return iced::Task::batch([unfocus, scan]);
            }
            13 if crate::ios::supported() => {
                let _ = self.handle(Message::Scan(crate::webcam::Msg::Close));
                // CI hands a pair code of a second device (an n0te-sync on the Mac): pair with
                // it the way the settings do, so the notebooks sync between the two.
                match std::env::var("N0TE_TOUR_PAIR").ok().filter(|c| !c.trim().is_empty()) {
                    Some(code) => {
                        say("pairing with the other device");
                        std::thread::spawn(move || {
                            let r = crate::live::request_within(&["accept", code.trim()], Duration::from_secs(120));
                            eprintln!("n0te tour: paired: {r:?}");
                        });
                    }
                    None => say("no other device to pair with"),
                }
                iced::Task::none()
            }
            14 if crate::ios::supported() => match self.pdfs.first().map(|(p, _)| p.clone()) {
                Some(pdf) => {
                    say("the share sheet for a file");
                    if let Err(e) = crate::ios::open(pdf.as_os_str()) {
                        eprintln!("n0te tour: share sheet: {e}");
                    }
                    iced::Task::none()
                }
                None => {
                    say("no file to share");
                    iced::Task::none()
                }
            },
            15 if crate::ios::supported() => {
                say("the Files picker");
                crate::ios::pick_files();
                iced::Task::none()
            }
            10..=16 => {
                say("done");
                iced::Task::none()
            }
            _ => iced::Task::none(),
        }
    }
}
