//! The game's end of batting with a phone: a room on the pairing relay
//! (`relay/`), the link the QR code carries to the phone (`bat.html`), and
//! what the phone says through it.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Array, JSON, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{MessageEvent, WebSocket};

/// Something the phone, or the relay of it, said.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// Where the phone pointed: (its time, alpha, beta, gamma), oldest
    /// first.
    Readings(Vec<(f64, [f32; 3])>),
    /// The answer to a ping `sent` at the page's time, made `at` the
    /// phone's.
    Pong {
        sent: f64,
        at: f64,
    },
    /// Which loading of the phone's page this is: another has another clock
    /// and may measure its turns from elsewhere.
    Page(f64),
    /// Take where the phone points now as straight at the screen.
    Aim,
    Joined,
    Left,
}

/// The longest wait between tries to reach the relay, in seconds.
const MOST_WAIT: f64 = 8.0;

type Inbox = Rc<RefCell<Vec<(Said, f64)>>>;

pub struct Link {
    room: String,
    /// The relay, given on the page's address, if not beside the page.
    relay: Option<String>,
    socket: Option<WebSocket>,
    inbox: Inbox,
    /// When to try the relay again, once the socket is closed.
    retry_at: f64,
    tries: u32,
    /// What hears the socket, kept as long as it is.
    heard: Option<Closure<dyn FnMut(MessageEvent)>>,
}

fn location() -> Option<web_sys::Location> {
    web_sys::window().map(|w| w.location())
}

/// The page's folder: its address up to the last slash.
fn folder() -> String {
    let href = location().and_then(|l| l.href().ok()).unwrap_or_default();
    let bare = href.split(['?', '#']).next().unwrap_or_default();
    match bare.rfind('/') {
        Some(i) => bare[..=i].to_owned(),
        None => bare.to_owned(),
    }
}

/// 16 random bytes, in hex: a room nobody guesses.
fn room() -> String {
    let mut bytes = [0u8; 16];
    let filled = web_sys::window()
        .and_then(|w| w.crypto().ok())
        .is_some_and(|c| c.get_random_values_with_u8_array(&mut bytes).is_ok());
    if !filled {
        for b in &mut bytes {
            *b = (js_sys::Math::random() * 256.0) as u8;
        }
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `?relay=` on the page's address, for a relay run by hand.
fn relay_given() -> Option<String> {
    let search = location()?.search().ok()?;
    let params = web_sys::UrlSearchParams::new_with_str(&search).ok()?;
    params.get("relay").filter(|r| !r.is_empty())
}

fn number(v: &JsValue, key: &str) -> Option<f64> {
    Reflect::get(v, &key.into()).ok()?.as_f64()
}

/// What `text` says, if it says anything this end understands.
fn parse(text: &str) -> Option<Said> {
    let v = JSON::parse(text).ok()?;
    if let Some(r) = Reflect::get(&v, &"r".into()).ok().filter(|r| r.is_array()) {
        let readings = Array::from(&r)
            .iter()
            .filter_map(|one| {
                let one = Array::from(&one);
                let turn = |i| one.get(i).as_f64().map(|a| a as f32);
                Some((one.get(0).as_f64()?, [turn(1)?, turn(2)?, turn(3)?]))
            })
            .collect();
        return Some(Said::Readings(readings));
    }
    if let (Some(sent), Some(at)) = (number(&v, "pong"), number(&v, "at")) {
        return Some(Said::Pong { sent, at });
    }
    if let Some(id) = number(&v, "page") {
        return Some(Said::Page(id));
    }
    if number(&v, "aim").is_some() {
        return Some(Said::Aim);
    }
    match Reflect::get(&v, &"peer".into()).ok()?.as_string()?.as_str() {
        "joined" => Some(Said::Joined),
        "left" => Some(Said::Left),
        _ => None,
    }
}

impl Link {
    pub fn new() -> Link {
        Link {
            room: room(),
            relay: relay_given(),
            socket: None,
            inbox: Rc::default(),
            retry_at: f64::NEG_INFINITY,
            tries: 0,
            heard: None,
        }
    }

    /// The relay's folder of rooms, as a WebSocket address.
    fn rooms(&self) -> String {
        let base = self
            .relay
            .clone()
            .unwrap_or_else(|| format!("{}pair/", folder()));
        let base = if base.ends_with('/') {
            base
        } else {
            format!("{base}/")
        };
        base.replacen("http", "ws", 1)
    }

    /// What the QR code takes the phone to.
    pub fn bat_url(&self) -> String {
        let mut url = format!("{}bat.html#room={}", folder(), self.room);
        if let Some(relay) = &self.relay {
            url.push_str("&relay=");
            url.push_str(&String::from(js_sys::encode_uri_component(relay)));
        }
        url
    }

    /// Whether the relay is reached.
    pub fn open(&self) -> bool {
        self.socket
            .as_ref()
            .is_some_and(|s| s.ready_state() == WebSocket::OPEN)
    }

    /// Whether the relay has been reached and then lost.
    pub fn lost(&self) -> bool {
        self.tries > 0
    }

    /// Reaches for the relay, if it isn't reached and it's time; and says
    /// what has been said since, and when each came, at page time `now`.
    pub fn poll(&mut self, now: f64) -> Vec<(Said, f64)> {
        let closed = self
            .socket
            .as_ref()
            .is_none_or(|s| s.ready_state() == WebSocket::CLOSED);
        if closed && now >= self.retry_at {
            if self.socket.is_some() {
                self.tries += 1;
                self.inbox.borrow_mut().push((Said::Left, now));
            }
            let wait = (0.5 * 2f64.powi(self.tries.min(5) as i32)).min(MOST_WAIT);
            self.retry_at = now + wait;
            self.connect();
        }
        if self.open() {
            self.tries = 0;
        }
        std::mem::take(&mut *self.inbox.borrow_mut())
    }

    fn connect(&mut self) {
        let url = format!("{}{}?role=game", self.rooms(), self.room);
        let Ok(socket) = WebSocket::new(&url) else {
            return;
        };
        let inbox = self.inbox.clone();
        let heard = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            let page = web_sys::window()
                .and_then(|w| w.performance())
                .map_or(0.0, |p| p.now() / 1000.0);
            if let Some(said) = e.data().as_string().as_deref().and_then(parse) {
                inbox.borrow_mut().push((said, page));
            }
        });
        socket.set_onmessage(Some(heard.as_ref().unchecked_ref()));
        self.socket = Some(socket);
        self.heard = Some(heard);
    }

    /// Tells the phone `message`, a line of JSON, if it can be told.
    pub fn send(&self, message: &str) {
        if let Some(s) = self.socket.as_ref().filter(|_| self.open()) {
            let _ = s.send_with_str(message);
        }
    }

    pub fn close(&mut self) {
        if let Some(s) = self.socket.take() {
            s.set_onmessage(None);
            let _ = s.close();
        }
        self.heard = None;
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.close();
    }
}

/// `text` as a JSON string, quotes and all.
pub fn quoted(text: &str) -> String {
    JSON::stringify(&text.into())
        .ok()
        .and_then(|s| s.as_string())
        .unwrap_or_else(|| "\"\"".to_owned())
}
