//! A click on an invite link while n0te runs: the new start hands the link to the running n0te
//! of its kind (its join dialog opens, the window comes forward) and ends instead of opening a
//! second window. n0te Laptop and n0te Tablet each listen on their own local endpoint
//! (`n0te-laptop.sock` / `n0te-tablet.sock` in the runtime folder, or a pipe only this user can
//! open on Windows), carrying one invite link per connection. Nothing else is taken: a line that
//! isn't an invite link is dropped, and joining still takes a click.

use std::io::{BufRead, BufReader, Read, Write};
use std::sync::Mutex;

use iced::Subscription;
use iced::futures::channel::mpsc::UnboundedSender;
use n0te_platform::ipc::{Endpoint, Listener, Stream};

use crate::Mode;

/// Longest line read from a connection (an invite link is a few hundred characters).
const MAX_LINE: u64 = 16 * 1024;

fn endpoint(mode: Mode) -> Endpoint {
    Endpoint::named(match mode {
        Mode::Laptop => "n0te-laptop",
        Mode::Tablet => "n0te-tablet",
    })
}

/// True if a running n0te of `mode` took the invite link in `arg` (then this start ends).
pub fn hand_over(mode: Mode, arg: &str) -> bool {
    let Some(link) = crate::invite_in(arg) else { return false };
    let Ok(mut s) = Stream::connect(&endpoint(mode)) else { return false };
    s.write_all(format!("{link}\n").as_bytes()).and_then(|_| s.flush()).is_ok()
}

/// Where links go: the app's subscription once it runs, else they wait.
static SINK: Mutex<(Option<UnboundedSender<String>>, Vec<String>)> = Mutex::new((None, Vec::new()));

fn deliver(link: String) {
    let mut sink = SINK.lock().unwrap_or_else(|p| p.into_inner());
    let Some(tx) = sink.0.as_ref() else { return sink.1.push(link) };
    // The app's stream ended (it restarts): keep the link for the next one.
    if let Err(e) = tx.unbounded_send(link) {
        sink.0 = None;
        sink.1.push(e.into_inner());
    }
}

/// Starts listening for links from later starts (the program's start only: tests never call
/// it). Unix: a newer n0te of the same kind takes the socket over; Windows: the first keeps it.
pub fn listen(mode: Mode) {
    let Ok(listener) = Listener::bind(&endpoint(mode)) else { return };
    let _ = std::thread::Builder::new().name("n0te-links".into()).spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else {
                std::thread::sleep(std::time::Duration::from_millis(500));
                continue;
            };
            // Each on its own: a client that never writes holds up no one.
            let _ = std::thread::Builder::new().name("n0te-link".into()).spawn(move || {
                if let Some(link) = read_link(stream) {
                    deliver(link);
                }
            });
        }
    });
}

/// The invite link a connection sent (its first line, cut at [`MAX_LINE`]).
fn read_link(stream: impl Read) -> Option<String> {
    let mut line = String::new();
    BufReader::new(stream.take(MAX_LINE)).read_line(&mut line).ok()?;
    crate::invite_in(&line)
}

/// Links handed over by later starts.
pub fn subscription() -> Subscription<String> {
    Subscription::run(stream)
}

/// The links as a stream (what [`subscription`] runs; tests read it directly).
pub fn stream() -> iced::futures::stream::BoxStream<'static, String> {
    use iced::futures::StreamExt;
    let (tx, rx) = iced::futures::channel::mpsc::unbounded();
    let mut sink = SINK.lock().unwrap_or_else(|p| p.into_inner());
    for link in sink.1.drain(..) {
        let _ = tx.unbounded_send(link);
    }
    sink.0 = Some(tx);
    rx.boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_invite_link_is_taken_from_a_connection() {
        let code = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
        assert_eq!(read_link(format!("n0te://invite/{code}\n").as_bytes()), Some(format!("n0te://invite/{code}")));
        assert_eq!(read_link(format!("https://discoveryfox.github.io/n0te/j#{code}\n").as_bytes()), Some(format!("n0te://invite/{code}")));
        assert_eq!(read_link(&b"rm -rf /\n"[..]), None);
        assert_eq!(read_link(&b"n0te://other/x\n"[..]), None);
        // A huge line is cut, not read whole.
        let long = format!("n0te://invite/{}", "A".repeat(100_000));
        assert!(read_link(long.as_bytes()).is_some_and(|l| l.len() <= MAX_LINE as usize));
    }

    #[test]
    fn links_wait_until_the_app_listens() {
        use iced::futures::{FutureExt, StreamExt};
        deliver("n0te://invite/AAAA".into());
        let mut rx = stream();
        assert_eq!(rx.next().now_or_never().flatten().as_deref(), Some("n0te://invite/AAAA"));
        // Later ones go straight through.
        deliver("n0te://invite/BBBB".into());
        assert_eq!(rx.next().now_or_never().flatten().as_deref(), Some("n0te://invite/BBBB"));
    }
}
