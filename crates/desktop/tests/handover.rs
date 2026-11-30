//! A second start with an invite link hands it to the running n0te over the real local socket
//! (in a runtime folder of its own), and only to the n0te of its kind.

use iced::futures::{FutureExt, StreamExt};
use n0te_desktop::{Mode, handover};

#[cfg(unix)]
#[test]
fn a_second_start_hands_its_link_to_the_running_n0te() {
    let dir = std::env::temp_dir().join(format!("n0te-handover-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // SAFETY: the only test in this binary; nothing else reads the environment meanwhile.
    unsafe { std::env::set_var("XDG_RUNTIME_DIR", &dir) };
    let code = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
    // Nothing runs: the start goes on itself.
    assert!(!handover::hand_over(Mode::Laptop, &format!("n0te://invite/{code}")));
    handover::listen(Mode::Laptop);
    assert!(dir.join("n0te-laptop.sock").exists());
    let mut links = handover::stream();
    // Not an invite link (a file to import): not handed over.
    assert!(!handover::hand_over(Mode::Laptop, "/home/me/Heft.n0te"));
    // n0te Tablet isn't running: its link isn't sent to n0te Laptop.
    assert!(!handover::hand_over(Mode::Tablet, &format!("n0te://invite/{code}")));
    // The web form arrives as the n0te:// link.
    assert!(handover::hand_over(Mode::Laptop, &format!("https://discoveryfox.github.io/n0te/j#{code}")));
    let got = (0..200).find_map(|_| {
        std::thread::sleep(std::time::Duration::from_millis(10));
        links.next().now_or_never().flatten()
    });
    assert_eq!(got, Some(format!("n0te://invite/{code}")));
    let _ = std::fs::remove_dir_all(&dir);
}
