//! A look for messages without the engine: the system wakes the app for a moment (Android about
//! every 15 minutes), and starting everything, connecting to all devices, would be a waste. Only
//! relays and what lies in friends' Drives; direct connections wait until n0te is open.

use std::sync::mpsc::channel;

use n0te_core::friends::Round;
use n0te_friends::OsRandom;
use n0te_friends_net::{FileNote, Host, Mode};

use super::*;

/// When it can't be done now (n0te has just been opened, say).
const LATER: u64 = 15 * 60;

struct Ears(Mutex<Sender<n0te_friends::Event>>);

impl Host for Ears {
    fn event(&self, e: n0te_friends::Event) {
        let _ = lock(&self.0).send(e);
    }
    fn file(&self, _: FileNote) {}
}

/// Asks the mailboxes once and sends what waits, for `budget` at most, for the library at
/// `root`. Only while no engine runs for it (else [`Engine::friends_round`]). Who never used
/// friends, or has nobody, costs one look at the disk.
pub fn friends_alone(root: &Path, opts: &FriendsOptions, budget: Duration) -> Round {
    let part = Part::new(root, opts.clone(), false);
    if !part.exists() {
        return Round::default();
    }
    let look = || -> Round {
        let Ok(friends) = Friends::open(&part.person(), Box::new(OsRandom)) else { return Round { again: LATER, ..Round::default() } };
        let config = opts.config(&part.dir, false);
        let clock = config.clock.clone();
        let friends = Arc::new(Mutex::new(friends));
        let again = api::wants(&friends, clock());
        if again == 0 {
            return Round::default();
        }
        let Ok(rt) = tokio::runtime::Builder::new_multi_thread().worker_threads(1).max_blocking_threads(2).enable_all().thread_name("n0te-friends-net").build() else { return Round { again, ..Round::default() } };
        let (tx, rx) = channel();
        let round = Net::start(friends.clone(), config, rt.handle().clone(), Arc::new(Ears(Mutex::new(tx)))).map(|net| {
            net.mode(Mode::Asleep);
            let r = net.round(budget);
            net.stop();
            r
        });
        rt.shutdown_timeout(Duration::from_secs(1));
        let f = lock(&friends);
        let muted = Notes::read(&part.dir.join("notes.json")).muted;
        // (What only matters while somebody looks is left out.)
        let news: Vec<News> = rx.try_iter().filter_map(|e| api::news(&f, &e)).filter(|n| !matches!(n, News::Chat { .. } | News::Typing { .. })).collect();
        let news = Vec::into_iter(news)
            .map(|mut n| {
                if let News::Message { chat, quiet, .. } = &mut n {
                    *quiet |= muted.contains(chat);
                }
                n
            })
            .collect();
        let round = round.unwrap_or_default();
        Round { news, waiting: round.waiting as u32, finished: round.finished, again }
    };
    // Whatever goes wrong, the system isn't told of a crash.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(look)).unwrap_or(Round { again: LATER, ..Round::default() })
}
