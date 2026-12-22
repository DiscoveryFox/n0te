//! Signing in through the cloud manager, as the settings do it: "connect google" answers the
//! sign-in page, the browser comes back to n0te's listener, the code is traded for tokens at a
//! fake token endpoint on 127.0.0.1 (never Google), the account appears, its vault is made, and
//! the account is offered to the user's other devices. A refused sign-in leaves nothing behind.
//! (One test in its own binary: it sets environment variables.)

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use n0te_cloud::backend::{Backend, Mem};
use n0te_cloud::backend::http::dec;
use n0te_cloud::{Cloud, CloudEvent};

/// Test mode may be on on this machine: what the tests log must not get into the user's record.
fn own_log() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| n0te_platform::diag::init(Some(std::env::temp_dir().join(format!("n0te-test-log-{}", std::process::id()))), "test"));
}

fn token_server() -> u16 {
    own_log();
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for conn in l.incoming().flatten() {
            let mut reader = BufReader::new(conn.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut len = 0;
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap() <= 2 {
                    break;
                }
                if let Some(v) = h.to_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; len];
            reader.read_exact(&mut body).unwrap();
            let form: HashMap<String, String> = String::from_utf8_lossy(&body).split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (dec(k), dec(v))).collect();
            let claims = data_encoding::BASE64URL_NOPAD.encode(br#"{"email":"anna@example.org"}"#);
            let reply = match form.get("code").map(String::as_str) {
                Some("good") => format!(r#"{{"access_token":"a","refresh_token":"r","expires_in":3600,"id_token":"h.{claims}.s"}}"#),
                _ => r#"{"error":"invalid_grant"}"#.to_string(),
            };
            let status = if reply.contains("error") { "400 Bad Request" } else { "200 OK" };
            let mut c = conn;
            let _ = write!(c, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len());
        }
    });
    port
}

fn param(url: &str, k: &str) -> String {
    url.split('?').nth(1).unwrap().split('&').find_map(|kv| kv.split_once('=').filter(|(a, _)| *a == k).map(|(_, v)| dec(v))).unwrap()
}

fn wait(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("timed out: {what}");
}

#[test]
fn connecting_google_through_the_manager() {
    let port = token_server();
    // SAFETY: the only test in this binary, before threads read the environment.
    unsafe {
        std::env::set_var("N0TE_GOOGLE_CLIENT_ID", "cid");
        std::env::set_var("N0TE_GOOGLE_CLIENT_SECRET", "sec");
        std::env::set_var("N0TE_OAUTH_TEST_ENDPOINTS", format!("http://127.0.0.1:{port}/auth|http://127.0.0.1:{port}/token"));
    }
    let root = std::env::temp_dir().join(format!("n0te-signin-{}", n0te_cloud::crypto::random_token(6)));
    let mem = Arc::new(Mem::new());
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    let m = mem.clone();
    let cloud = Cloud::open(&root, "laptop", "Laptop", Arc::new(move |e| ev.lock().unwrap().push(e)), Arc::new(move |_a, _t| Ok(m.clone() as Arc<dyn Backend>))).unwrap();
    let cmd = |args: &[&str]| cloud.command(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(cmd(&["status"]).unwrap()["providers"]["google"], true);

    // Refused: no account.
    let url = cmd(&["connect", "google"]).unwrap()["url"].as_str().unwrap().to_string();
    assert!(url.starts_with(&format!("http://127.0.0.1:{port}/auth?")), "{url}");
    assert_eq!(cmd(&["status"]).unwrap()["login"]["kind"], "google");
    let c = n0te_cloud::backend::http::client();
    let page = c.get(format!("{}?state={}&error=access_denied", param(&url, "redirect_uri"), param(&url, "state"))).send().unwrap();
    assert!(page.text().unwrap().contains("Nicht verbunden"));
    wait("the refused sign-in is over", || cmd(&["status"]).unwrap()["login"].is_null());
    assert!(cmd(&["status"]).unwrap()["accounts"].as_array().unwrap().is_empty());

    // Accepted: the account, its vault, and it is offered to the other devices.
    let url = cmd(&["connect", "google"]).unwrap()["url"].as_str().unwrap().to_string();
    let page = c.get(format!("{}?state={}&code=good", param(&url, "redirect_uri"), param(&url, "state"))).send().unwrap();
    assert!(page.text().unwrap().contains("Verbunden"));
    // The sign-in finishes on its own thread, which then queues opening the vault: the worker
    // (here: this test) picks that up whenever it comes.
    wait("the account is attached", || {
        cloud.work(1_800_000_000);
        cmd(&["status"]).unwrap()["accounts"][0]["state"] == "ok"
    });
    let s = cmd(&["status"]).unwrap();
    let a = &s["accounts"][0];
    assert_eq!((a["label"].as_str(), a["state"].as_str(), a["kind"].as_str()), (Some("anna@example.org"), Some("ok"), Some("google")), "{s}");
    assert_eq!((a["recovery_unconfirmed"].as_bool(), a["protected"].as_bool()), (Some(false), Some(false)), "protection is the user's choice later");
    assert!(s["login"].is_null());
    assert!(mem.paths().contains(&"vault.json".to_string()));
    let shared = events.lock().unwrap().iter().find_map(|e| match e {
        CloudEvent::Share(b) => Some(b.clone()),
        _ => None,
    });
    let shared: serde_json::Value = serde_json::from_slice(&shared.expect("offered to the other devices")).unwrap();
    assert_eq!(shared[0]["label"], "anna@example.org");
    assert_eq!(shared[0]["token"]["refresh"], "r");
    // Signing in again with the same account doesn't make a second one.
    let url = cmd(&["connect", "google"]).unwrap()["url"].as_str().unwrap().to_string();
    c.get(format!("{}?state={}&code=good", param(&url, "redirect_uri"), param(&url, "state"))).send().unwrap();
    wait("the second sign-in is over", || cmd(&["status"]).unwrap()["login"].is_null());
    assert_eq!(cmd(&["status"]).unwrap()["accounts"].as_array().unwrap().len(), 1);
    // A sign-in can be called off.
    cmd(&["connect", "google"]).unwrap();
    cmd(&["cancel-login"]).unwrap();
    assert!(cmd(&["status"]).unwrap()["login"].is_null());
    cloud.shutdown();
    let _ = std::fs::remove_dir_all(root);
}
