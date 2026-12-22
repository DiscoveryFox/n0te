//! This device's end of all connections ([`Endpoint`]), opened in the background. Opening asks
//! the system about its networks, which takes five seconds on some machines (Windows, when it is
//! slow to say what the default route is). Starting n0te never waits for that: the id is known
//! from the key, and whoever wants to connect waits until the endpoint is there.

use super::*;

pub(super) struct Line {
    id: EndpointId,
    ep: tokio::sync::watch::Sender<Option<Endpoint>>,
    alpns: Mutex<Vec<Vec<u8>>>,
}

impl Line {
    pub fn new(id: EndpointId) -> Line {
        Line { id, ep: tokio::sync::watch::Sender::new(None), alpns: Mutex::new(vec![ALPN.to_vec()]) }
    }

    /// Opens it, again and again until it works (another program may hold what it needs);
    /// `failed` hears of the first failure only.
    pub async fn open(self: Arc<Self>, key: SecretKey, local_only: bool, slow: Duration, mut fail: u32, failed: impl Fn(String)) {
        tokio::time::sleep(slow).await;
        let mut wait = 2;
        let ep = loop {
            let ep = if fail > 0 { Err(Error::Net("Test".into())) } else { bind(key.clone(), local_only).await };
            fail = fail.saturating_sub(1);
            match ep {
                Ok(ep) => break ep,
                Err(e) if wait == 2 => failed(e.to_string()),
                Err(_) => {}
            }
            tokio::time::sleep(Duration::from_secs(wait)).await;
            wait = (wait * 2).min(60);
        };
        let alpns = self.alpns.lock().expect("alpns");
        ep.set_alpns(alpns.clone());
        self.ep.send_replace(Some(ep));
    }

    pub fn id(&self) -> EndpointId {
        self.id
    }

    /// The endpoint, once it is open.
    pub async fn ready(&self) -> Endpoint {
        let mut rx = self.ep.subscribe();
        // (The sender is `self`: it can't be gone.)
        let ep = rx.wait_for(Option::is_some).await.expect("open line").clone();
        ep.expect("checked")
    }
    pub fn is_open(&self) -> bool {
        self.ep.borrow().is_some()
    }
    fn now(&self) -> Option<Endpoint> {
        self.ep.borrow().clone()
    }

    /// Where this device is, as far as known.
    pub fn addr(&self) -> EndpointAddr {
        self.now().map_or_else(|| EndpointAddr::new(self.id), |ep| ep.addr())
    }
    /// What is answered to.
    pub fn set_alpns(&self, alpns: Vec<Vec<u8>>) {
        let mut mine = self.alpns.lock().expect("alpns");
        if let Some(ep) = self.now() {
            ep.set_alpns(alpns.clone());
        }
        *mine = alpns;
    }
    /// Connected to a relay: reachable from everywhere.
    pub async fn online(&self) {
        self.ready().await.online().await;
    }
    pub async fn network_change(&self) {
        if let Some(ep) = self.now() {
            ep.network_change().await;
        }
    }
    pub async fn close(&self) {
        if let Some(ep) = self.now() {
            ep.close().await;
        }
    }
}
