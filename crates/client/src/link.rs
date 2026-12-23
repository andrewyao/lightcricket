//! The game's end of batting with a phone: a room on the pairing relay
//! (`relay/`), the link the QR code carries to the phone (`bat.html`), and
//! what the phone says through it. Once both are there they try to talk
//! straight to each other, over the network they share: far quicker than
//! by way of the relay, which carries on if they can't.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Array, JSON, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    MessageEvent, RtcDataChannel, RtcDataChannelInit, RtcDataChannelState, RtcIceGatheringState,
    RtcPeerConnection, RtcSdpType, RtcSessionDescriptionInit, WebSocket,
};

/// Something the phone, or the relay of it, said.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// Where the phone pointed: (its time, alpha, beta, gamma), oldest
    /// first.
    Readings(Vec<(f64, [f32; 3])>),
    /// The answer to a ping `sent` at the page's time, made `at` the
    /// phone's, and whether it came straight here.
    Pong {
        sent: f64,
        at: f64,
        direct: bool,
    },
    /// The phone's answer to an offer to talk straight to it.
    Answer(String),
    /// Which loading of the phone's page this is: another has another clock
    /// and may measure its turns from elsewhere.
    Page(f64),
    /// Take where the phone points now as straight at the screen.
    Aim,
    /// The phone's screen was tapped, at its time.
    Tap(f64),
    Joined,
    Left,
}

/// The longest wait between tries to reach the relay, in seconds.
const MOST_WAIT: f64 = 8.0;
/// How long between offers to talk straight to the phone, in seconds, and
/// how many it is worth making.
const OFFER_EVERY: f64 = 10.0;
const OFFERS: u32 = 3;

type Inbox = Rc<RefCell<Vec<(Said, f64)>>>;

/// A way straight to the phone, once it has opened.
struct Direct {
    peer: RtcPeerConnection,
    channel: RtcDataChannel,
    _heard: Closure<dyn FnMut(MessageEvent)>,
    _gathered: Closure<dyn FnMut()>,
}

impl Drop for Direct {
    fn drop(&mut self) {
        self.channel.set_onmessage(None);
        self.peer.set_onicegatheringstatechange(None);
        self.peer.close();
    }
}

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
    direct: Option<Direct>,
    offered_at: f64,
    offers: u32,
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
fn parse(text: &str, direct: bool) -> Option<Said> {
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
        return Some(Said::Pong { sent, at, direct });
    }
    if let Some(answer) = Reflect::get(&v, &"answer".into())
        .ok()
        .and_then(|a| a.as_string())
    {
        return Some(Said::Answer(answer));
    }
    if let Some(id) = number(&v, "page") {
        return Some(Said::Page(id));
    }
    if let Some(at) = number(&v, "tap") {
        return Some(Said::Tap(at));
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
            direct: None,
            offered_at: f64::NEG_INFINITY,
            offers: 0,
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
        let heard = self.hearing(false);
        socket.set_onmessage(Some(heard.as_ref().unchecked_ref()));
        self.socket = Some(socket);
        self.heard = Some(heard);
    }

    /// Puts what comes, straight here or not, in the inbox.
    fn hearing(&self, direct: bool) -> Closure<dyn FnMut(MessageEvent)> {
        let inbox = self.inbox.clone();
        Closure::new(move |e: MessageEvent| {
            let page = web_sys::window()
                .and_then(|w| w.performance())
                .map_or(0.0, |p| p.now() / 1000.0);
            let text = e.data().as_string();
            if let Some(said) = text.and_then(|t| parse(&t, direct)) {
                inbox.borrow_mut().push((said, page));
            }
        })
    }

    /// Whether the phone is talked to straight.
    pub fn direct(&self) -> bool {
        self.direct
            .as_ref()
            .is_some_and(|d| d.channel.ready_state() == RtcDataChannelState::Open)
    }

    /// Offers, at page time `now`, to talk straight to the phone, if they
    /// don't and it is worth another try. No server beyond the relay is
    /// asked, so it only opens on a network they share.
    pub fn offer(&mut self, now: f64) {
        if self.direct() {
            // It can be done, so it is worth doing again if it is lost.
            self.offers = 0;
            return;
        }
        if self.offers >= OFFERS || now < self.offered_at + OFFER_EVERY {
            return;
        }
        self.offered_at = now;
        self.offers += 1;
        self.direct = None;
        let (Some(socket), Ok(peer)) = (self.socket.clone(), RtcPeerConnection::new()) else {
            return;
        };
        // A reading lost is not worth waiting for: the next is on its way.
        let how = RtcDataChannelInit::new();
        how.set_ordered(false);
        how.set_max_retransmits(0);
        let channel = peer.create_data_channel_with_data_channel_dict("bat", &how);
        let heard = self.hearing(true);
        channel.set_onmessage(Some(heard.as_ref().unchecked_ref()));
        // The offer goes once it says every way here.
        let found = peer.clone();
        let gathered = Closure::<dyn FnMut()>::new(move || {
            if found.ice_gathering_state() == RtcIceGatheringState::Complete
                && let Some(offer) = found.local_description()
            {
                let _ = socket.send_with_str(&format!(r#"{{"offer":{}}}"#, quoted(&offer.sdp())));
            }
        });
        peer.set_onicegatheringstatechange(Some(gathered.as_ref().unchecked_ref()));
        let offering = peer.clone();
        spawn_local(async move {
            if let Ok(offer) = JsFuture::from(offering.create_offer()).await {
                let _ = JsFuture::from(offering.set_local_description(offer.unchecked_ref())).await;
            }
        });
        self.direct = Some(Direct {
            peer,
            channel,
            _heard: heard,
            _gathered: gathered,
        });
    }

    /// Takes the phone's `answer` to an offer.
    pub fn answered(&self, answer: &str) {
        let Some(d) = &self.direct else { return };
        let answer_is = RtcSessionDescriptionInit::new(RtcSdpType::Answer);
        answer_is.set_sdp(answer);
        let set = d.peer.set_remote_description(&answer_is);
        spawn_local(async move {
            let _ = JsFuture::from(set).await;
        });
    }

    /// Goes back to the relay: the phone's page has gone or changed, or the
    /// straight way has fallen silent.
    pub fn undirect(&mut self) {
        if self.direct.take().is_some() {
            self.send(r#"{"undirect":1}"#);
        }
    }

    /// Lets a phone's new page be offered to afresh.
    pub fn renew(&mut self) {
        self.undirect();
        self.offered_at = f64::NEG_INFINITY;
        self.offers = 0;
    }

    /// Pings the phone at page time `now`, the quickest way there is.
    pub fn ping(&self, now: f64) {
        let message = format!(r#"{{"ping":{now}}}"#);
        match self.direct.as_ref().filter(|_| self.direct()) {
            Some(d) => {
                let _ = d.channel.send_with_str(&message);
            }
            None => self.send(&message),
        }
    }

    /// Tells the phone `message`, a line of JSON, if it can be told.
    pub fn send(&self, message: &str) {
        if let Some(s) = self.socket.as_ref().filter(|_| self.open()) {
            let _ = s.send_with_str(message);
        }
    }

    pub fn close(&mut self) {
        self.direct = None;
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
