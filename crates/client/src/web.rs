//! The browser: the canvas, keys and clicks, the frame loop, the HUD, and
//! sound.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use glam::Vec3;
use lightaudio::web::Mixer;
use lightaudio::{Tone, Wave, tone};
use lightrender::{Gpu, Instance, View};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{Document, HtmlCanvasElement, HtmlElement, KeyboardEvent, MouseEvent, PointerEvent};

use client::board;
use client::camera::{self, Clear};
use client::cards;
use client::eye::{Poses, Seen, Stepping, Went};
use client::fixture::Play;
use client::frame;
use client::kept::Match;
use client::map;
use client::nation::Nation;
use client::native;
use client::phone::{self, Offset, Phone, Reading};
use client::pull::Pull;
use client::push::{Push, Swing};
use client::record::Recording;
use client::saved::{self, Bests};
use client::session::{
    Batting, CENTRE, Coach, Hint, Input, Person, Phase, Players, Progress, Running, Session, Sound,
};
use client::spell::{self, Spell, Stage};
use game::batter::{Batter, Build};
use game::difficulty::Difficulty;
use game::innings::Format;
use game::running::Judgement;
use game::shot::{Key, Shot, Stroke};
use game::stance::{ACROSS_MOST, FORWARD_RANGE, Hand};

use crate::link::{self, Link, Said};
use crate::watch::{self, Webcam};

/// Seconds between one drawing of the map and the next.
const MAP_EVERY: f64 = 0.05;

/// The frame callback, which asks for itself again.
type Frame = Closure<dyn FnMut()>;

/// What a finger or the mouse button held on the field is doing.
enum Held {
    Pull(Pull),
    Push(Push),
}

/// The bat as drawn over the field.
#[derive(Copy, Clone)]
struct Bat {
    /// Its grip, in CSS pixels.
    at: [f32; 2],
    /// Where it is aimed, in radians to the right of straight up.
    facing: f32,
    /// How far back it is drawn, in pixels.
    back: f32,
    /// Whether letting go would swing it.
    armed: bool,
}

/// A phone batting, and the way to it.
struct Paired {
    link: Link,
    phone: Phone,
    offset: Offset,
    /// Whether the phone is on the other end.
    joined: bool,
    /// Which loading of its page the phone is on.
    page: Option<f64>,
    /// When the phone was last pinged, on the page's clock.
    pinged: f64,
    /// Pings since the phone last answered one.
    unanswered: u32,
    /// Whether it last answered straight here, not by way of the relay.
    direct: bool,
    /// What the phone was last told to show.
    said: String,
    /// Whether it was last told to be tapped, not swung.
    tapping: bool,
    /// Until when it shows that the last swing was too hard.
    easy_until: f64,
    /// The QR code to the phone's page, drawn.
    qr: String,
}

/// Seconds between pings of the phone, to keep its clock against ours.
const PING_EVERY: f64 = 1.0;
/// Pings unanswered before the phone is taken to be asleep or put away: its
/// socket can stay open long after.
const QUIET: u32 = 3;
/// How long a phone swung too hard says so, in seconds.
const WARNED: f64 = 2.5;
/// The longest a phone's word is believed to have taken, in seconds.
const MOST_LATE: f64 = 0.35;

impl Paired {
    fn new() -> Paired {
        let link = Link::new();
        Paired {
            qr: phone::qr_svg(&link.bat_url()).unwrap_or_default(),
            link,
            phone: Phone::default(),
            offset: Offset::default(),
            joined: false,
            page: None,
            pinged: f64::NEG_INFINITY,
            unanswered: 0,
            direct: false,
            said: String::new(),
            tapping: false,
            easy_until: f64::NEG_INFINITY,
        }
    }

    /// Whether the phone is on the other end and answers.
    fn there(&self) -> bool {
        self.joined && self.unanswered < QUIET
    }

    /// Whether the phone can bat: there, aimed, and its clock known.
    fn ready(&self) -> bool {
        self.there() && self.phone.aimed() && self.offset.round_trip().is_some()
    }

    /// How the pairing stands, in a line.
    fn status(&self) -> String {
        match (self.link.open(), self.joined, self.phone.aimed()) {
            (false, _, _) if self.link.lost() => "Can't reach the relay: trying again…".to_owned(),
            (false, _, _) => "Reaching the relay…".to_owned(),
            (true, false, _) => "Scan the code with your phone's camera".to_owned(),
            (true, true, _) if !self.there() => {
                "The phone has gone quiet: wake it and keep its page open".to_owned()
            }
            (true, true, false) => {
                "Phone found: point its top at the screen and tap Aim".to_owned()
            }
            (true, true, true) => match self.offset.round_trip() {
                Some(trip) => {
                    let way = if self.direct {
                        "local"
                    } else {
                        "over the internet"
                    };
                    format!("Phone ready · {way} · {:.0} ms", trip * 1000.0)
                }
                None => "Phone ready".to_owned(),
            },
        }
    }
}

/// Whether the menu offers the camera: only in a build made with this set
/// (`just serve-camera`), which also brings the files it needs.
const CAMERA: bool = option_env!("LIGHTCRICKET_CAMERA").is_some();

/// A camera watching the player, and what it makes of them.
struct Eye {
    webcam: Webcam,
    poses: Poses,
    /// The player at the crease, once they have copied the poses.
    stepping: Option<Stepping>,
    /// When the player was last in the picture, and since when they have
    /// been, on the page's clock.
    seen: f64,
    since: Option<f64>,
    /// Whether play stopped because they had gone.
    stopped: bool,
    /// When each look of the last second came, and what the last made out.
    looks: VecDeque<f64>,
    last: Seen,
    /// Where the player's steps last put the batter.
    stood: (f32, f32),
}

/// How long the player is out of the picture before play stops, and back in
/// it before play goes on, in seconds.
const GONE: f64 = 1.0;
const RETURNED: f64 = 1.5;

impl Eye {
    fn new() -> Eye {
        Eye {
            webcam: Webcam::open(),
            poses: Poses::default(),
            stepping: None,
            seen: f64::NEG_INFINITY,
            since: None,
            stopped: false,
            looks: VecDeque::new(),
            last: Seen::default(),
            stood: (0.0, 0.0),
        }
    }

    /// What the camera makes of the player, for them to check.
    fn reads(&self) -> String {
        let speed = format!("{} looks a second", self.looks.len());
        let [l, r] = self.last.shoulders;
        let (Some(l), Some(r)) = (l, r) else {
            return format!("Can't see your shoulders · {speed}");
        };
        let hands = match self.last.wrists.iter().flatten().count() {
            2 => "both hands",
            1 => "one hand",
            _ => "no hands",
        };
        let place = match self.stepping.and_then(|s| s.off()) {
            Some(off) => off.words(),
            None => format!("about {:.1} m away", (l.z + r.z) / 2.0),
        };
        format!("{place} · {hands} · {speed}")
    }

    /// Whether the player is in the picture at page time `now`.
    fn there(&self, now: f64) -> bool {
        self.webcam.state() == watch::State::Open && now - self.seen < GONE
    }
}

/// How far to the side of the middle stump, in metres, a press is still one
/// to aim at the pitch.
const BESIDE: f32 = 2.2;

struct App {
    gpu: Gpu,
    /// The last picture drawn, to tell what was pressed in it.
    view: View,
    /// The finger or the mouse that is moving the spot to bowl at.
    picking: Option<i32>,
    session: Session,
    clock: Clock,
    ground: Vec<Instance>,
    last: f64,
    /// The finger or mouse button batting, by its pointer id.
    held: Option<(i32, Held)>,
    /// The mouse, when it is the bat. Pushing needs no button.
    mouse: Option<Push>,
    /// Whether Shift was down as the bat last moved.
    shift: bool,
    bat: Option<Bat>,
    /// Whether the last stroke came from the keyboard, where the batter
    /// lifts the bat.
    keyed: bool,
    mixer: Mixer,
    shown: Vec<(String, String)>,
    /// When each frame of the last second was drawn, for the corner readout.
    frames: VecDeque<f64>,
    /// When the readout last changed.
    perf_at: f64,
    bests: Bests,
    /// When the map was last drawn, by the game's clock.
    mapped: f64,
    /// The choices and bests as last written to the browser.
    saved: String,
    /// How the match stood when it was last written.
    progress: Option<Progress>,
    /// Whether how to play is up along the bottom.
    helped: bool,
    /// Whether the app was last told to keep the screen awake.
    awake: bool,
    /// The phone, when it is the bat.
    paired: Option<Paired>,
    /// The camera, when it moves the batter.
    eye: Option<Eye>,
    /// The player's swings, being recorded.
    recording: Option<Recording>,
}

fn window() -> web_sys::Window {
    web_sys::window().expect("a page has a window")
}

fn document() -> Document {
    window().document().expect("a window has a document")
}

/// The page's clock, in seconds.
fn wall() -> f64 {
    window().performance().map_or(0.0, |p| p.now()) / 1000.0
}

/// The longest an event is believed to have waited, in seconds.
const MOST_HELD_UP: f64 = 0.1;

/// The game's clock: the page's, less the time spent paused. It stands
/// still while paused, so a ball picks up where it stopped.
#[derive(Debug, Default)]
struct Clock {
    paused_at: Option<f64>,
    lost: f64,
}

impl Clock {
    fn now(&self) -> f64 {
        self.paused_at.unwrap_or_else(wall) - self.lost
    }

    /// When `e` happened, not when the page got round to it: a frame being
    /// drawn can hold an event up. Never later than now, nor long before.
    fn of(&self, e: &web_sys::Event) -> f64 {
        self.at(e.time_stamp() / 1000.0, MOST_HELD_UP)
    }

    /// The game's time for `happened` on the page's clock, believed no more
    /// than `most` seconds ago.
    fn at(&self, happened: f64, most: f64) -> f64 {
        let now = wall();
        self.now() - (now - happened.clamp(now - most, now))
    }

    fn paused(&self) -> bool {
        self.paused_at.is_some()
    }

    fn pause(&mut self) {
        self.paused_at.get_or_insert_with(wall);
    }

    fn resume(&mut self) {
        if let Some(at) = self.paused_at.take() {
            self.lost += wall() - at;
        }
    }
}

impl App {
    fn input(&mut self, i: Input) {
        self.input_at(i, self.clock.now());
    }

    /// The same, for what the player did at `t`.
    fn input_at(&mut self, i: Input, t: f64) {
        let unpaired = self.session.batting == Batting::Phone
            && !self.paired.as_ref().is_some_and(Paired::ready);
        let unwatched = self.session.batting == Batting::Camera
            && !self
                .eye
                .as_ref()
                .is_some_and(|e| e.webcam.state() == watch::State::Open);
        if (unpaired || unwatched)
            && self.session.phase == Phase::Menu
            && matches!(i, Input::Go | Input::New)
        {
            return;
        }
        if self.recording.is_some() {
            if i == Input::Back {
                self.recording = None;
            }
            return;
        }
        self.hold();
        self.session.input(i, t);
    }

    /// Whether there is play to stop: calibrating, practice, a ball or its
    /// replay.
    fn pausable(&self) -> bool {
        matches!(
            self.session.phase,
            Phase::Ball
                | Phase::Openers { .. }
                | Phase::NextBatter { .. }
                | Phase::Poses
                | Phase::Calibrate { .. }
                | Phase::Practice { .. }
                | Phase::Replay { .. }
        )
    }

    fn pause(&mut self) {
        if self.pausable() {
            self.held = None;
            self.mouse = None;
            self.clock.pause();
        }
    }

    /// The pull being made, if one is.
    fn pull(&self) -> Option<Pull> {
        match self.held {
            Some((_, Held::Pull(p))) => Some(p),
            _ => None,
        }
    }

    /// The bat to draw: in the hand, or once a shot is played, where it was
    /// swung from.
    fn bat(&mut self) -> Option<Bat> {
        let playing = self.session.phase == Phase::Ball && !self.clock.paused();
        let drawn = matches!(self.session.batting, Batting::Pull | Batting::Push);
        if !playing || self.keyed || !drawn {
            self.bat = None;
        } else if self.session.shot.is_none() {
            let pushed = |p: &Push| Bat {
                at: p.at(),
                facing: 0.0,
                back: 0.0,
                armed: false,
            };
            self.bat = match &self.held {
                Some((_, Held::Pull(p))) => Some(Bat {
                    at: p.at,
                    facing: p.facing(),
                    back: p.far(),
                    armed: p.key().is_some(),
                }),
                Some((_, Held::Push(p))) => Some(pushed(p)),
                None => self.mouse.as_ref().map(pushed),
            };
        }
        self.bat
    }

    /// Tells the session who lifts the bat, and how far up the player has it.
    fn hold(&mut self) {
        let by_hand = !self.keyed;
        let lift = match self.session.batting {
            Batting::Pull if by_hand => Some(self.pull().map_or(0.0, |p| p.lift())),
            Batting::Phone if by_hand => self.paired.as_ref().and_then(|p| p.phone.lift(wall())),
            _ => None,
        };
        self.session.by_hand = by_hand;
        self.session.pull(lift);
    }

    /// Aims the ball the player bowls at the place on the pitch under `e`, if
    /// it is on or near it.
    fn pick(&mut self, e: &PointerEvent) {
        let Some(stage) = element("stage").filter(|_| self.session.at_the_mark()) else {
            return;
        };
        let size = [stage.client_width(), stage.client_height()].map(|n| n.max(1) as f32);
        let [x, y] = place_of(e);
        let at = camera::on_the_ground(&self.view, [x / size[0], y / size[1]]);
        if let Some(at) = at.filter(|at| at.x.abs() < BESIDE && at.y > -1.5 && at.y < 13.0) {
            self.input_at(Input::Aim(at), self.clock.of(e));
        }
    }

    /// A press on the field when batting by pulling or pushing: in a replay
    /// it moves on, else it takes hold of the bat.
    fn press(&mut self, e: &PointerEvent) {
        if matches!(self.session.phase, Phase::Replay { .. }) {
            self.input(Input::Go);
        } else if self.session.phase == Phase::Ball && self.held.is_none() && !self.hovers(e) {
            let at = place_of(e);
            let held = if self.session.batting == Batting::Push {
                Held::Push(Push::new(at, self.clock.of(e)))
            } else {
                Held::Pull(Pull::new(at))
            };
            self.held = Some((e.pointer_id(), held));
        }
    }

    /// Whether `e` is the mouse batting by pushing.
    fn hovers(&self, e: &PointerEvent) -> bool {
        self.session.batting == Batting::Push && e.pointer_type() == "mouse"
    }

    /// Moves the bat with the mouse, no button down.
    fn hover(&mut self, e: &PointerEvent) {
        let (at, now) = (place_of(e), self.clock.of(e));
        if self.clock.paused() || self.session.phase != Phase::Ball {
            self.mouse = Some(Push::new(at, now));
            return;
        }
        let mouse = self.mouse.get_or_insert_with(|| Push::new(at, now));
        let swing = mouse.moved(at, now);
        self.shift = e.shift_key();
        self.swing(swing);
    }

    /// Plays `swing`, at the moment it was made.
    fn swing(&mut self, swing: Option<Swing>) {
        if let Some(Swing { key, at }) = swing {
            self.keyed = false;
            self.hold();
            let soft = self.shift;
            self.session.input(Input::Shot { key, soft }, at);
        }
    }

    /// Plays a sideways flick that has stopped short.
    fn settle(&mut self) {
        let now = self.clock.now();
        let swing = match &mut self.held {
            Some((_, Held::Push(p))) => p.settle(now),
            _ => self.mouse.as_mut().and_then(|p| p.settle(now)),
        };
        self.swing(swing);
    }

    /// Moves what is held to where `e` has it, or lets it go there. A pull
    /// hits as it is let go, a push as it is flicked.
    fn drag(&mut self, e: &PointerEvent) {
        let now = self.clock.of(e);
        if e.pointer_type() == "mouse" {
            self.mouse = Some(Push::new(place_of(e), now));
        }
        let Some((id, held)) = self.held.as_mut() else {
            return;
        };
        if *id != e.pointer_id() {
            return;
        }
        let kind = e.type_();
        if kind == "pointercancel" {
            self.held = None;
            return;
        }
        let up = kind == "pointerup";
        let swing = match held {
            Held::Pull(pull) => {
                pull.at = place_of(e);
                pull.key().filter(|_| up).map(|key| Swing { key, at: now })
            }
            Held::Push(push) => {
                let swing = push.moved(place_of(e), now);
                swing.or_else(|| up.then(|| push.swing()).flatten())
            }
        };
        if up {
            self.held = None;
            // Some browsers let sound start only as a finger lifts.
            self.mixer.wake();
        }
        self.shift = e.shift_key();
        self.swing(swing);
    }

    fn quit(&mut self) {
        self.clock.resume();
        self.input(Input::Back);
    }

    /// Hears the phone, when it bats, and plays what it swings.
    fn phone(&mut self) {
        if self.session.batting != Batting::Phone || native::present() {
            self.paired = None;
            self.recording = None;
            return;
        }
        let page = wall();
        let hand = self.session.stance.hand;
        let paired = self.paired.get_or_insert_with(Paired::new);
        let mut struck = Vec::new();
        let mut taps = Vec::new();
        for (said, came) in paired.link.poll(page) {
            match said {
                Said::Joined => {
                    // A phone's clock can stop while it is gone.
                    if !paired.joined {
                        paired.offset = Offset::default();
                    }
                    paired.joined = true;
                    paired.pinged = f64::NEG_INFINITY;
                    paired.unanswered = 0;
                    paired.said.clear();
                }
                Said::Page(id) => {
                    if paired.page.replace(id) != Some(id) {
                        paired.phone = Phone::default();
                        paired.offset = Offset::default();
                        paired.link.renew();
                        paired.tapping = false;
                    }
                    let aimed = paired.phone.aimed();
                    paired.link.send(&format!(r#"{{"aimed":{aimed}}}"#));
                    paired.said.clear();
                }
                Said::Tap(at) => taps.extend(paired.offset.page(at)),
                Said::Left => paired.joined = false,
                Said::Answer(answer) => paired.link.answered(&answer),
                Said::Pong { sent, at, direct } => {
                    // A phone's clock can stop while it sleeps, and one way
                    // here takes longer than the other.
                    if paired.unanswered >= QUIET || paired.direct != direct {
                        paired.direct = direct;
                        paired.offset = Offset::default();
                    }
                    paired.unanswered = 0;
                    paired.offset.pong(sent, at, came);
                    paired.link.offer(page);
                }
                Said::Aim => {
                    let aimed = paired.phone.aim();
                    paired.link.send(&format!(r#"{{"aimed":{aimed}}}"#));
                    paired.said.clear();
                }
                Said::Readings(readings) => {
                    for (t, [alpha, beta, gamma]) in readings {
                        let Some(happened) = paired.offset.page(t) else {
                            continue;
                        };
                        if let Some(r) = &mut self.recording {
                            r.read(happened, came, [alpha, beta, gamma]);
                        }
                        let at = happened.clamp(page - MOST_LATE, page);
                        struck.extend(paired.phone.read(
                            Reading {
                                at,
                                alpha,
                                beta,
                                gamma,
                            },
                            hand,
                        ));
                    }
                }
            }
        }
        if paired.joined && page - paired.pinged >= PING_EVERY {
            paired.pinged = page;
            paired.unanswered += 1;
            // Try the relay before taking the phone to be asleep.
            if paired.unanswered == QUIET - 1 {
                paired.link.undirect();
            }
            paired.link.ping(page);
        }
        let ready = paired.ready();
        // Aimed first: a page opened again needs its Aim button.
        let tapping = ready && matches!(self.session.phase, Phase::Calibrate { .. });
        if paired.joined && paired.tapping != tapping {
            paired.tapping = tapping;
            let message = format!(r#"{{"calibrate":{tapping}}}"#);
            paired.link.send(&message);
        }
        if let Some(word) = paired.offset.one_way() {
            self.session.hears_after(word as f32);
        }
        if !ready {
            self.recording = None;
        } else if self
            .recording
            .as_ref()
            .is_some_and(|r| r.asks(page).is_none())
            && let Some(done) = self.recording.take()
        {
            download("lightcricket-swings.csv", done.text());
        }
        let now = self.clock.now();
        let words = match self.session.phase {
            Phase::Menu if self.recording.is_some() => self
                .recording
                .as_ref()
                .and_then(|r| r.asks(page))
                .map_or_else(String::new, |(words, n, of)| {
                    format!("{words} · {n} of {of}")
                }),
            Phase::Menu => "Ready: press Play on the screen".to_owned(),
            _ => self
                .session
                .banner(now)
                .filter(|b| !b.is_empty())
                .or_else(|| self.session.caption(now))
                .unwrap_or_default(),
        };
        if let Some(p) = self
            .paired
            .as_mut()
            .filter(|p| p.ready() && p.said != words && page >= p.easy_until)
        {
            p.link
                .send(&format!(r#"{{"say":{}}}"#, link::quoted(&words)));
            p.said = words;
        }
        if struck.iter().any(|s| s.too_hard)
            && let Some(p) = &mut self.paired
        {
            let easy = "Gently! A flick of the wrist is a full shot";
            p.link.send(&format!(r#"{{"say":{}}}"#, link::quoted(easy)));
            p.said = easy.to_owned();
            p.easy_until = page + WARNED;
        }
        if !self.clock.paused() {
            for tap in taps {
                let at = self.clock.at(tap, f64::INFINITY);
                self.session.input(Input::Tapped, at);
            }
        }
        let bats = matches!(self.session.phase, Phase::Ball | Phase::Practice { .. });
        if bats && !self.clock.paused() {
            for s in struck {
                self.keyed = false;
                self.hold();
                let key = s.swing.key;
                let at = self.clock.at(s.swing.at, f64::INFINITY);
                let swung = Input::Swung {
                    key,
                    soft: s.soft,
                    how: s.how,
                };
                self.session.input(swung, at);
            }
        }
        // A phone lost in play stops it.
        if !ready && self.pausable() && !self.clock.paused() {
            self.pause();
        }
    }

    /// Watches the player, when a camera moves the batter.
    fn watch(&mut self) {
        if !CAMERA || self.session.batting != Batting::Camera || native::present() {
            self.eye = None;
            return;
        }
        let page = wall();
        let eye = self.eye.get_or_insert_with(Eye::new);
        let posing = self.session.phase == Phase::Poses;
        // Begun afresh each time they are asked for.
        if posing && eye.stepping.take().is_some() {
            eye.poses = Poses::default();
        }
        let mut stand = None;
        for seen in eye.webcam.take() {
            eye.looks.push_back(page);
            eye.last = seen;
            if seen.shoulders.iter().all(Option::is_some) {
                eye.seen = page;
                eye.since.get_or_insert(page);
            }
            if let Some(stepping) = &mut eye.stepping {
                stand = stepping.look(&seen).or(stand);
            } else if posing && !self.clock.paused() {
                match eye.poses.look(&seen) {
                    Went::On => {}
                    Went::Next => play_tick(&self.mixer, 660.0),
                    Went::Done(fit) => {
                        play_tick(&self.mixer, 990.0);
                        eye.stepping = Some(Stepping::new(fit));
                    }
                }
            }
        }
        while eye.looks.front().is_some_and(|t| page - t > 1.0) {
            eye.looks.pop_front();
        }
        eye.stood = stand.unwrap_or(eye.stood);
        let there = eye.there(page);
        if !there {
            eye.since = None;
        }
        let back = eye.since.is_some_and(|since| page - since >= RETURNED);
        let shut = eye.webcam.state() != watch::State::Open;
        let done = posing && eye.stepping.is_some();
        // While they copy the poses they are told to step into the picture.
        let gone = if posing { shut } else { !there };
        if gone && self.pausable() && !self.clock.paused() {
            self.pause();
            if let Some(eye) = &mut self.eye {
                eye.stopped = true;
            }
        } else if let Some(eye) = &mut self.eye
            && eye.stopped
            && (back || !self.clock.paused())
        {
            eye.stopped = false;
            self.clock.resume();
        }
        if done {
            self.input(Input::Posed);
        }
        if let Some((across, forward)) = stand {
            self.input(Input::Stand(across, forward));
        }
    }

    /// Has the player copy the poses again.
    fn repose(&mut self) {
        self.clock.resume();
        self.input(Input::Repose);
    }

    /// Begins to record the player's swings, on the menu.
    fn record(&mut self) {
        let straight = self
            .paired
            .as_ref()
            .filter(|p| p.ready())
            .and_then(|p| p.phone.straight());
        if self.session.phase == Phase::Menu
            && let Some(straight) = straight
        {
            let hand = match self.session.openers[0][0].hand {
                Hand::Left => "left",
                Hand::Right => "right",
            };
            self.recording = Some(Recording::new(wall(), straight, hand));
        }
    }

    /// Tells the phone it felt the ball, if it bats.
    fn buzz(&self, sound: Sound) {
        let Some(p) = self.paired.as_ref().filter(|p| p.ready()) else {
            return;
        };
        match sound {
            Sound::Bat(sweet) => p
                .link
                .send(&format!(r#"{{"buzz":{:.0}}}"#, 20.0 + 40.0 * sweet)),
            Sound::Stumps => p.link.send(r#"{"buzz":[90,60,90]}"#),
            _ => {}
        }
    }
}

fn place_of(e: &PointerEvent) -> [f32; 2] {
    [e.client_x() as f32, e.client_y() as f32]
}

/// Saves `text` as `name` among the player's downloads.
fn download(name: &str, text: &str) {
    let parts = js_sys::Array::of1(&text.into());
    let Ok(blob) = web_sys::Blob::new_with_str_sequence(&parts) else {
        return;
    };
    let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else {
        return;
    };
    if let Some(a) = document()
        .create_element("a")
        .ok()
        .and_then(|a| a.dyn_into::<web_sys::HtmlAnchorElement>().ok())
    {
        a.set_href(&url);
        a.set_download(name);
        a.click();
    }
    // Let go of only once the browser has surely read it.
    let done = Closure::once_into_js(move || {
        let _ = web_sys::Url::revoke_object_url(&url);
    });
    let _ = window()
        .set_timeout_with_callback_and_timeout_and_arguments_0(done.unchecked_ref(), 60_000);
}

fn storage() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

/// Where the browser keeps the choices and bests.
const SAVED: &str = "lightcricket.saved";
/// And a match left unfinished.
const KEPT: &str = "lightcricket.match";

/// Writes the choices, the bests and the match to the browser, if they have
/// changed.
fn keep(app: &mut App, t: f64) {
    app.bests.record(&app.session);
    let line = saved::save(&app.session, &app.bests);
    if line != app.saved {
        if let Some(s) = storage() {
            let _ = s.set_item(SAVED, &line);
        }
        app.saved = line;
    }
    let progress = app.session.progress(t);
    if app.progress != Some(progress) {
        app.progress = Some(progress);
        let now = app.session.standing(t);
        let kept = now.as_ref().or(app.session.kept.as_ref());
        if let Some(s) = storage() {
            let _ = match kept {
                Some(m) => s.set_item(KEPT, &m.write()),
                None => s.remove_item(KEPT),
            };
        }
    }
}

pub fn start() {
    console_error_panic_hook::set_once();
    if native::present() {
        let _ = document().body().map(|b| b.class_list().add_1("native"));
    }
    art::fetch();
    wasm_bindgen_futures::spawn_local(async {
        if let Err(e) = run().await {
            set_text("loading", &format!("Could not start: {e}"));
        }
    });
}

async fn run() -> Result<(), String> {
    let canvas: HtmlCanvasElement = document()
        .get_element_by_id("stage")
        .ok_or("no canvas")?
        .dyn_into()
        .map_err(|_| "the stage is not a canvas")?;
    fit(&canvas);
    loaded(0.6);
    let installed = art::ready().await.map_err(|e| format!("{e:?}"))?;
    loaded(0.85);
    let gpu = Gpu::from_canvas(canvas.clone(), installed)
        .await
        .map_err(|e| e.to_string())?;
    show("loading", false);
    let seed = (js_sys::Math::random() * 1e15) as u64;
    let mut session = Session::new(seed);
    let saved = storage()
        .and_then(|s| s.get_item(SAVED).ok().flatten())
        .unwrap_or_default();
    let bests = saved::restore(&saved, &mut session);
    session.kept = storage()
        .and_then(|s| s.get_item(KEPT).ok().flatten())
        .and_then(|line| Match::read(&line));
    let app = Rc::new(RefCell::new(App {
        gpu,
        view: camera::behind(1.0),
        picking: None,
        session,
        clock: Clock::default(),
        ground: frame::ground(),
        last: wall(),
        held: None,
        mouse: None,
        shift: false,
        bat: None,
        keyed: false,
        mixer: Mixer::new("lightcricket"),
        shown: Vec::new(),
        frames: VecDeque::new(),
        perf_at: f64::NEG_INFINITY,
        mapped: f64::NEG_INFINITY,
        bests,
        saved,
        progress: None,
        helped: false,
        awake: false,
        paired: None,
        eye: None,
        recording: None,
    }));
    listen(&app);
    animate(app, canvas);
    Ok(())
}

/// The way a key hits at `level`, if it hits. Space hits on every
/// level: any way on Easy, straight on the others.
fn hit_key(code: &str, level: Difficulty) -> Option<Key> {
    Some(match (level, code) {
        (Difficulty::Easy, "Space") => Key::Any,
        (_, "Space") => Key::Straight,
        (Difficulty::Medium | Difficulty::Hard, "KeyQ") => Key::Left,
        (Difficulty::Medium | Difficulty::Hard, "KeyW") => Key::Straight,
        (Difficulty::Medium | Difficulty::Hard, "KeyE") => Key::Right,
        _ => return None,
    })
}

/// The way a press on the field hits at `level`: the left button to the left
/// and the right one to the right, wherever they are pressed. On Easy either
/// lets the batter pick the shot, and so does a finger, which on the other
/// levels has only the button to hit.
fn field_key(e: &PointerEvent, level: Difficulty) -> Option<Key> {
    let touch = e.pointer_type() == "touch";
    match (level, e.button()) {
        (Difficulty::Easy, 0 | 2) => Some(Key::Any),
        _ if touch => None,
        // On a Mac, a click with Control held is a right click.
        (_, 0) if !e.ctrl_key() => Some(Key::Left),
        (_, 0 | 2) => Some(Key::Right),
        _ => None,
    }
}

/// Seconds after the hit before what hits means run, so that pressing it more
/// in a hurry to hit does not count toward one.
const KEYS_RUN: f32 = 0.25;

/// What a press to hit means in `phase`, `hit` seconds after the ball was hit,
/// if it has been: to hit, then to run, and between balls to carry on.
fn hit_or_run(phase: &Phase, hit: Option<f32>, key: Key, soft: bool) -> Input {
    match phase {
        Phase::Ball if hit >= Some(KEYS_RUN) => Input::Run,
        Phase::Ball => Input::Shot { key, soft },
        _ => Input::Go,
    }
}

/// The input a key means to `s`, `hit`
/// seconds after the ball was hit, if it has been.
fn input(e: &KeyboardEvent, s: &Session, hit: Option<f32>) -> Option<Input> {
    let (code, level, phase) = (e.code(), s.difficulty, &s.phase);
    if matches!(phase, Phase::NextBatter { .. }) {
        let place = ["Digit1", "Digit2", "Digit3"]
            .iter()
            .position(|k| *k == code);
        if let Some(k) = place {
            return Some(Input::Batter(Batter::ALL[k]));
        }
        match code.as_str() {
            "KeyL" => return Some(Input::Hand(s.newest(), Hand::Left)),
            "KeyR" => return Some(Input::Hand(s.newest(), Hand::Right)),
            _ => {}
        }
    }
    if *phase == Phase::Ball {
        if let Some(key) = hit_key(&code, level) {
            return Some(hit_or_run(phase, hit, key, e.shift_key()));
        }
        // In play it does nothing.
        if code == "Enter" {
            return None;
        }
    }
    match code.as_str() {
        "ArrowLeft" => Some(Input::Nudge(1, 0)),
        "ArrowRight" => Some(Input::Nudge(-1, 0)),
        "ArrowUp" => Some(Input::Nudge(0, 1)),
        "ArrowDown" => Some(Input::Nudge(0, -1)),
        "Space" | "Enter" => Some(Input::Go),
        "Escape" => Some(Input::Back),
        _ => None,
    }
}

/// What the key `code` does as the player chooses who bowls.
fn bowler_key(code: &str) -> Option<Input> {
    Some(match code {
        "Space" | "Enter" => Input::Go,
        "Escape" => Input::Back,
        "KeyL" => Input::Arm(Hand::Left),
        "KeyR" => Input::Arm(Hand::Right),
        _ => Input::Bowler(spell::SHOWN[digit(code)?]),
    })
}

/// Which of the first five things the number key `code` is for.
fn digit(code: &str) -> Option<usize> {
    ["Digit1", "Digit2", "Digit3", "Digit4", "Digit5"]
        .iter()
        .position(|k| *k == code)
}

/// What the key `code` does as the player bowls with `spell`.
fn bowl_key(code: &str, spell: &Spell) -> Option<Input> {
    Some(match code {
        "Space" | "Enter" => Input::Bowl,
        "ArrowLeft" => Input::Nudge(1, 0),
        "ArrowRight" => Input::Nudge(-1, 0),
        "ArrowUp" => Input::Nudge(0, 1),
        "ArrowDown" => Input::Nudge(0, -1),
        "Escape" => Input::Back,
        "KeyS" => Input::Around(!spell.action.around),
        "KeyB" => Input::Rebowl,
        _ => Input::Grip(digit(code)?),
    })
}

/// How to run, on the button to. Space and a click run at every level.
const RUN_HOW: &str = "<span><span class=\"desktop-only\"><kbd>Space</kbd> / Click</span>\
     <span class=\"touch-only\">Tap</span></span><b>Run if appropriate</b>\
     <span><span class=\"desktop-only\">Double <kbd>Space</kbd> / Click</span>\
     <span class=\"touch-only\">Double tap</span></span><b>Run regardless</b>";

/// What the button to run says while the batters are between the wickets.
/// Before that it says how to run.
fn run_words(r: Running) -> String {
    match r.called {
        _ if r.ready => String::new(),
        1 => "1 run…".to_owned(),
        n => format!("{n} runs…"),
    }
}

/// The names of the lengths, and of the two sides, beside them in `view`, as the
/// player picks where on the pitch to land one.
fn lengths(s: &Session, view: &View, now: f64) -> String {
    // Not until they are as near as they come.
    if !s.at_the_mark() || s.zoomed(s.ball_time(now)) < 0.98 {
        return String::new();
    }
    let tall = window().inner_height().ok().and_then(|n| n.as_f64());
    // The least from one to the next, for them not to run together.
    let apart = 15.0 / tall.unwrap_or(800.0).max(1.0) as f32 * 100.0;
    let mut least = f32::NEG_INFINITY;
    let named = frame::lengths_named(&s.delivery, s.innings.hand()).into_iter();
    named
        .filter_map(|(class, name, at)| {
            let [x, mut y] = view.project(at, [100, 100])?;
            if class != "line" {
                y = y.max(least);
                least = y + apart;
            }
            Some(format!(
                "<span class=\"{class}\" style=\"left: {x:.1}%; top: {y:.1}%\">{name}</span>"
            ))
        })
        .collect()
}

/// Where the page is clear about its middle: under what is at the head of it,
/// over what is at the foot, and beside the choices if they are to one side.
fn clear() -> Clear {
    let wide = window().inner_width().ok().and_then(|n| n.as_f64());
    let tall = window().inner_height().ok().and_then(|n| n.as_f64());
    let (Some(wide), Some(tall)) = (wide, tall.filter(|n| *n > 0.0)) else {
        return Clear::default();
    };
    let shown = |id: &str| {
        let at = element(id)?.get_bounding_client_rect();
        (at.height() > 0.0).then_some(at)
    };
    // Where `id` starts and ends down the page, if it is near the middle.
    let over = |id: &str| {
        let at = shown(id).filter(|at| at.left() < 0.6 * wide && at.right() > 0.4 * wide)?;
        Some((at.top(), at.bottom()))
    };
    const ROOM: f64 = 10.0;
    let top = over("vital").map_or(0.0, |(_, bottom)| bottom);
    let foot = ["choose", "pad"].into_iter().filter_map(over);
    let bottom = foot.fold(tall, |least, (top, _)| least.min(top));
    let beside = shown("choose").filter(|at| at.left() >= 0.6 * wide);
    let middle = beside.map_or(wide / 2.0, |at| {
        let map = shown("map").map_or(0.0, |map| map.right());
        (map + at.left()) / 2.0
    });
    let share = |n: f64, of: f64| (n / of).clamp(0.0, 1.0) as f32;
    Clear {
        top: share(top + ROOM, tall),
        bottom: share(bottom - ROOM, tall),
        middle: share(middle, wide),
    }
}

/// The other batter's answer, over their head at `partner` in `view`.
fn call(app: &mut App, now: f64, view: &View, partner: Vec3) {
    let says = app.session.running(now).and_then(|r| r.says);
    let (words, class) = match says.filter(|_| !app.clock.paused()) {
        Some(Judgement::Yes) => ("Yes!", "yes"),
        Some(Judgement::Wait) => ("Wait", "wait"),
        Some(Judgement::No) => ("No!", "no"),
        None => ("", ""),
    };
    put(app, "call", words.to_owned());
    if let Some(e) = element("call").filter(|_| !words.is_empty()) {
        let ([x, y], there) = camera::words_over(view, partner);
        e.set_class_name(class);
        let _ = e.class_list().toggle_with_force("aside", !there);
        let style = e.style();
        let _ = style.set_property("left", &format!("{:.2}%", x * 100.0));
        let _ = style.set_property("--over", &format!("{:.2}%", y * 100.0));
    }
}

/// Whether `e` landed on the field itself, not on a button over it.
fn on_stage(e: &web_sys::Event) -> bool {
    e.target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        .is_some_and(|t| t.id() == "stage")
}

fn listen(app: &Rc<RefCell<App>>) {
    // The touch pad: how far across it a finger lands guides the ball that
    // far round, and in a replay a tap moves on. The arrows move the stance.
    let a = app.clone();
    let taps = Closure::<dyn FnMut(PointerEvent)>::new(move |e: PointerEvent| {
        if e.pointer_type() == "touch" {
            let _ = document().body().map(|b| b.class_list().add_1("touch"));
        }
        if on_stage(&e) {
            let mut app = a.borrow_mut();
            // The next batter is chosen on the card, not by a tap beside it.
            let choosing = matches!(
                app.session.phase,
                Phase::Openers { .. } | Phase::NextBatter { .. }
            ) || app.session.choosing();
            if app.clock.paused() || !app.pausable() || choosing {
                return;
            }
            if app.session.bowling() && app.session.phase == Phase::Ball {
                let at = app.clock.of(&e);
                e.prevent_default();
                app.mixer.wake();
                // At the mark it is where the ball is to land.
                if app.session.at_the_mark() {
                    app.picking = Some(e.pointer_id());
                    app.pick(&e);
                } else {
                    app.input_at(Input::Bowl, at);
                }
                return;
            }
            // Time a shot at finger-down, before WebKit synthesizes a mouse
            // press on release. The same event handles a real mouse, and
            // stands in for the phone when it bats.
            if matches!(
                app.session.batting,
                Batting::Click | Batting::Phone | Batting::Camera
            ) {
                let at = app.clock.of(&e);
                let hit = app.session.since_the_hit(at);
                let i = match field_key(&e, app.session.difficulty) {
                    Some(key) => hit_or_run(&app.session.phase, hit, key, e.shift_key()),
                    // A tap still moves on from a replay.
                    None if e.button() == 0 && app.session.phase != Phase::Ball => Input::Go,
                    None => return,
                };
                e.prevent_default();
                app.mixer.wake();
                app.input_at(i, at);
                return;
            }
            if e.button() != 0 {
                return;
            }
            // Else the browser follows a touch with a mouse press of its own.
            e.prevent_default();
            // A mouse let go outside the window is still let go.
            if let Some(stage) = element("stage") {
                let _ = stage.set_pointer_capture(e.pointer_id());
            }
            app.mixer.wake();
            app.keyed = false;
            app.press(&e);
            return;
        }
        let Some(el) = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .and_then(|t| t.closest("[data-key], [data-nudge], #run").ok().flatten())
        else {
            return;
        };
        e.prevent_default();
        let mut app = a.borrow_mut();
        if app.clock.paused() {
            return;
        }
        app.mixer.wake();
        // At once, as the finger or the button goes down.
        if el.id() == "run" {
            app.input(Input::Run);
            return;
        }
        let i = match (
            el.get_attribute("data-key").as_deref(),
            el.get_attribute("data-nudge").as_deref(),
        ) {
            (_, Some("left")) => Input::Nudge(1, 0),
            (_, Some("right")) => Input::Nudge(-1, 0),
            (_, Some("up")) => Input::Nudge(0, 1),
            (_, Some("down")) => Input::Nudge(0, -1),
            (Some(_), _) if app.session.phase != Phase::Ball => Input::Go,
            (Some(_), _) if app.session.bowling() => Input::Bowl,
            (Some(_), _) => {
                let place = el.get_bounding_client_rect();
                let x = f64::from(e.client_x()) - place.left();
                let across = (x / place.width().max(1.0)).clamp(0.0, 1.0) as f32;
                let _ = el.set_attribute("style", &format!("--at: {:.0}%", across * 100.0));
                let key = match app.session.difficulty {
                    Difficulty::Easy => Key::Any,
                    _ => Key::guided(across * 2.0 - 1.0, app.session.stance.hand),
                };
                Input::Shot { key, soft: false }
            }
            _ => return,
        };
        let at = app.clock.of(&e);
        app.input_at(i, at);
    });
    document()
        .add_event_listener_with_callback("pointerdown", taps.as_ref().unchecked_ref())
        .expect("taps can be felt");
    taps.forget();

    // The pull or push, from there: it moves, and it is let go or lost.
    let a = app.clone();
    let drags = Closure::<dyn FnMut(PointerEvent)>::new(move |e: PointerEvent| {
        let mut app = a.borrow_mut();
        if app.picking == Some(e.pointer_id()) {
            if e.type_() == "pointermove" {
                app.pick(&e);
            } else {
                app.picking = None;
            }
        } else if app.hovers(&e) {
            app.hover(&e);
        } else {
            app.drag(&e);
        }
    });
    for name in ["pointermove", "pointerup", "pointercancel"] {
        document()
            .add_event_listener_with_callback(name, drags.as_ref().unchecked_ref())
            .expect("drags can be felt");
    }
    drags.forget();

    let a = app.clone();
    let keys = Closure::<dyn FnMut(KeyboardEvent)>::new(move |e: KeyboardEvent| {
        let mut app = a.borrow_mut();
        if app.clock.paused() {
            match e.code().as_str() {
                "Escape" | "Space" | "Enter" if !e.repeat() => app.clock.resume(),
                "KeyQ" if !e.repeat() => app.quit(),
                _ => return,
            }
            e.prevent_default();
            return;
        }
        if e.code() == "Slash" && app.pausable() {
            e.prevent_default();
            if !e.repeat() {
                app.helped = !app.helped;
            }
            return;
        }
        // On the result's own buttons a key is theirs.
        let on_one = || {
            let at = e.target()?.dyn_into::<web_sys::Element>().ok()?;
            at.closest("#ends button").ok()?
        };
        let over = app.session.phase == Phase::Over;
        if over && matches!(e.code().as_str(), "Space" | "Enter") && on_one().is_some() {
            return;
        }
        let hit = app.session.since_the_hit(app.clock.of(&e));
        let i = if app.session.choosing() {
            bowler_key(&e.code())
        } else if app.session.bowling() && app.session.phase == Phase::Ball {
            bowl_key(&e.code(), &app.session.spell)
        } else {
            input(&e, &app.session, hit)
        };
        let Some(i) = i else {
            return;
        };
        // Keys go to the page, not to the country list.
        if e.target()
            .and_then(|t| t.dyn_into::<web_sys::HtmlSelectElement>().ok())
            .is_some()
            && matches!(i, Input::Nudge(..))
        {
            return;
        }
        e.prevent_default();
        if e.repeat() && (!matches!(i, Input::Nudge(..)) || app.session.stepping()) {
            return;
        }
        // Escape in play stops it; the paused card offers the way out.
        if i == Input::Back && app.pausable() {
            app.pause();
            return;
        }
        app.mixer.wake();
        if matches!(i, Input::Shot { .. }) {
            app.keyed = true;
        }
        let at = app.clock.of(&e);
        app.input_at(i, at);
    });
    window()
        .add_event_listener_with_callback("keydown", keys.as_ref().unchecked_ref())
        .expect("keys can be heard");
    keys.forget();

    // The right button is a stroke, not a menu. An app has no use for the
    // browser's menu anywhere.
    let a = app.clone();
    let menu = Closure::<dyn FnMut(MouseEvent)>::new(move |e: MouseEvent| {
        let playing = a.borrow().pausable();
        if native::present() || playing || on_stage(&e) {
            e.prevent_default();
        }
    });
    document()
        .add_event_listener_with_callback("contextmenu", menu.as_ref().unchecked_ref())
        .expect("the menu can be held back");
    menu.forget();

    let a = app.clone();
    let picked = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
        let Some(list) = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::HtmlSelectElement>().ok())
        else {
            return;
        };
        let value = list.value();
        let i = match (list.id().as_str(), Nation::from_slug(&value)) {
            ("nation", Some(n)) => Input::Nation(n),
            ("nation2", Some(n)) => Input::Rival(n),
            _ => return,
        };
        a.borrow_mut().input(i);
    });
    document()
        .add_event_listener_with_callback("change", picked.as_ref().unchecked_ref())
        .expect("the menu lists can be heard");
    picked.forget();

    let a = app.clone();
    let clicks = Closure::<dyn FnMut(MouseEvent)>::new(move |e: MouseEvent| {
        if let Some(input) = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
            .filter(|i| i.id() == "running")
        {
            let mut app = a.borrow_mut();
            app.input(Input::Running(input.checked()));
            return;
        }
        // A click on a key cap inside a button is the button's.
        let Some(el) = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .and_then(|t| t.closest("button").ok().flatten())
        else {
            return;
        };
        match el.id().as_str() {
            "pause" => return a.borrow_mut().pause(),
            "help" => {
                let mut app = a.borrow_mut();
                app.helped = !app.helped;
                // Else Space, to hit, would press it again.
                if let Some(b) = element("help") {
                    let _ = b.blur();
                }
                return;
            }
            "resume" => return a.borrow_mut().clock.resume(),
            "quit" => return a.borrow_mut().quit(),
            "record" => return a.borrow_mut().record(),
            "repose" => return a.borrow_mut().repose(),
            "record-stop" => return a.borrow_mut().input(Input::Back),
            _ => {}
        }
        if let Some(n) = el.get_attribute("data-overs").and_then(|n| n.parse().ok()) {
            let mut app = a.borrow_mut();
            app.input(Input::Overs(n));
            return;
        }
        if let Some(players) = el.get_attribute("data-players") {
            let p = if players == "2" {
                Players::Two
            } else {
                Players::One
            };
            a.borrow_mut().input(Input::Players(p));
            return;
        }
        if let Some(person) = el.get_attribute("data-view") {
            let p = match person.as_str() {
                "third" => Person::Third,
                _ => Person::First,
            };
            a.borrow_mut().input(Input::Person(p));
            return;
        }
        if let Some(batting) = el.get_attribute("data-batting") {
            let b = match batting.as_str() {
                "pull" => Batting::Pull,
                "push" => Batting::Push,
                "phone" => Batting::Phone,
                "camera" if CAMERA => Batting::Camera,
                _ => Batting::Click,
            };
            let mut app = a.borrow_mut();
            let shut = |e: &Eye| matches!(e.webcam.state(), watch::State::Shut(_));
            // Picked again, it is worth another try.
            if app.eye.as_ref().is_some_and(shut) {
                app.eye = None;
            }
            app.input(Input::Batting(b));
            return;
        }
        let chosen = |name: &str| el.get_attribute(name);
        let number = |name: &str| chosen(name).and_then(|n| n.parse().ok());
        // A place in the batting order, then what is chosen for it.
        let placed = |name: &str| {
            let value = chosen(name)?;
            let word = value.find(|c: char| !c.is_ascii_digit())?;
            Some((value[..word].parse().ok()?, value[word..].to_owned()))
        };
        let chosen_now = [
            chosen("data-play").map(|play| {
                Input::Play(match play.as_str() {
                    "bowl" => Play::Bowl,
                    "both" => Play::Both,
                    _ => Play::Bat,
                })
            }),
            chosen("data-first").map(|first| Input::BatFirst(first == "bat")),
            number("data-bowler").map(Input::Bowler),
            number("data-grip").map(Input::Grip),
            chosen("data-arm").map(|arm| {
                Input::Arm(if arm == "left" {
                    Hand::Left
                } else {
                    Hand::Right
                })
            }),
            number("data-batter")
                .and_then(|k: usize| Batter::ALL.get(k))
                .map(|&b| Input::Batter(b)),
            placed("data-hand")
                .map(|(k, h)| Input::Hand(k, if h == "left" { Hand::Left } else { Hand::Right })),
            chosen("data-side-of").map(|who| {
                Input::Side(if who == "female" {
                    Build::Woman
                } else {
                    Build::Man
                })
            }),
            chosen("data-side").map(|side| Input::Around(side == "around")),
        ];
        if let Some(i) = chosen_now.into_iter().flatten().next() {
            let mut app = a.borrow_mut();
            app.mixer.wake();
            app.input(i);
            return;
        }
        let i = match (
            el.get_attribute("data-difficulty").as_deref(),
            el.id().as_str(),
        ) {
            (Some("easy"), _) => Input::Difficulty(Difficulty::Easy),
            (Some("medium"), _) => Input::Difficulty(Difficulty::Medium),
            (Some("hard"), _) => Input::Difficulty(Difficulty::Hard),
            (_, "play") => Input::New,
            (_, "go-back" | "finish") => Input::Back,
            (_, "again") => Input::Again,
            (_, "go-on" | "next" | "guard" | "open" | "tossed" | "bowler") => Input::Go,
            (_, "recalibrate") => Input::Lag(None),
            (_, "run-in") => Input::Bowl,
            (_, "rebowl") => Input::Rebowl,
            _ => return,
        };
        let mut app = a.borrow_mut();
        app.mixer.wake();
        app.input(i);
    });
    document()
        .add_event_listener_with_callback("click", clicks.as_ref().unchecked_ref())
        .expect("clicks can be heard");
    clicks.forget();

    // Leaving the tab, or locking the phone, stops play.
    let a = app.clone();
    let hidden = Closure::<dyn FnMut()>::new(move || {
        if document().hidden() {
            a.borrow_mut().pause();
        }
    });
    document()
        .add_event_listener_with_callback("visibilitychange", hidden.as_ref().unchecked_ref())
        .expect("the page's visibility can be heard");
    hidden.forget();
}

/// Whether the player asks their device for less motion.
fn still() -> bool {
    window()
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches())
}

/// The canvas's backing store sized to its box at the screen's density.
fn fit(canvas: &HtmlCanvasElement) -> bool {
    let dpr = window().device_pixel_ratio().min(2.0);
    let w = (f64::from(canvas.client_width()) * dpr) as u32;
    let h = (f64::from(canvas.client_height()) * dpr) as u32;
    if w > 0 && h > 0 && (canvas.width() != w || canvas.height() != h) {
        canvas.set_width(w);
        canvas.set_height(h);
        return true;
    }
    false
}

fn animate(app: Rc<RefCell<App>>, canvas: HtmlCanvasElement) {
    let tick: Rc<RefCell<Option<Frame>>> = Rc::new(RefCell::new(None));
    let again = tick.clone();
    *tick.borrow_mut() = Some(Closure::new(move || {
        {
            let mut app = app.borrow_mut();
            if fit(&canvas) {
                app.gpu.resize(canvas.width(), canvas.height());
            }
            let t = app.clock.now();
            let dt = ((t - app.last) as f32).clamp(0.0, 0.1);
            app.last = t;
            app.settle();
            app.phone();
            app.watch();
            app.hold();
            app.session.touch = document()
                .body()
                .is_some_and(|b| b.class_list().contains("touch"));
            app.session.still = still();
            let sounds = app.session.tick(t);
            for s in sounds {
                app.buzz(s);
                play(&app.mixer, s);
            }
            let aspect = app.gpu.aspect();
            if app.session.at_the_mark() {
                app.session.clear = clear();
            }
            let App {
                session,
                ground,
                gpu,
                ..
            } = &mut *app;
            let (view, mut scene) = frame::build(session, ground, t, dt, aspect);
            let covered = board::covered(session.person, aspect);
            scene.instances.extend(board::letters(session, t, covered));
            gpu.draw(&view, &scene.draw());
            app.view = view;
            call(&mut app, t, &view, scene.partner);
            let named = lengths(&app.session, &view, t);
            put_html(&mut app, "lengths", named);
            if t - app.mapped >= MAP_EVERY || t < app.mapped {
                app.mapped = t;
                let ball_time = app.session.ball_time(t);
                let shows = matches!(app.session.phase, Phase::Ball | Phase::Replay { .. });
                let hit = app.session.phase == Phase::Ball
                    && app
                        .session
                        .played
                        .as_ref()
                        .and_then(|p| p.bat)
                        .is_some_and(|bat| ball_time >= bat);
                let map = if shows {
                    map::svg(&scene, hit, app.session.bowling())
                } else {
                    String::new()
                };
                put_html(&mut app, "map", map);
                show("map", shows);
            }
            perf(&mut app, wall());
            keep(&mut app, t);
            hud(&mut app, t);
        }
        if let Some(f) = again.borrow().as_ref() {
            let _ = window().request_animation_frame(f.as_ref().unchecked_ref());
        }
    }));
    if let Some(f) = tick.borrow().as_ref() {
        let _ = window().request_animation_frame(f.as_ref().unchecked_ref());
    }
}

/// A pose taken: a short note at `pitch`, heard from across the room.
fn play_tick(mixer: &Mixer, pitch: f32) {
    mixer.play(&[tone(Wave::Sine, pitch, pitch, 0.0, 0.18, 0.5)], 1.0);
}

fn play(mixer: &Mixer, sound: Sound) {
    match sound {
        Sound::Bat(sweet) => native::tell(&format!("bat {sweet:.2}")),
        Sound::Pads => native::tell("pads"),
        Sound::Stumps => native::tell("stumps"),
        Sound::Boundary { six: true } => native::tell("six"),
        Sound::Boundary { six: false } => native::tell("four"),
        Sound::Crowd(_) => {}
    }
    let tones: Vec<Tone> = match sound {
        // Leather on willow: a sharp crack, a short dull knock, and two
        // fixed resonances of the blade that are not a chord, all gone in
        // a few hundredths of a second. Off the middle it is thinner and
        // higher, with no knock.
        Sound::Bat(sweet) => {
            let thin = 1.0 - sweet;
            vec![
                tone(Wave::Noise, 0.0, 0.0, 0.0, 0.012, 0.9)
                    .attack(0.0005)
                    .lowpass(5000.0 + 2500.0 * thin),
                tone(Wave::Noise, 0.0, 0.0, 0.0, 0.04, 0.65 * sweet)
                    .attack(0.001)
                    .lowpass(1700.0),
                tone(
                    Wave::Sine,
                    1050.0 + 600.0 * thin,
                    1050.0 + 600.0 * thin,
                    0.0,
                    0.045,
                    0.4,
                )
                .attack(0.001),
                tone(
                    Wave::Sine,
                    2700.0 + 900.0 * thin,
                    2700.0 + 900.0 * thin,
                    0.0,
                    0.025,
                    0.18,
                )
                .attack(0.001),
                tone(Wave::Sine, 320.0, 320.0, 0.0, 0.05, 0.3 * sweet).attack(0.002),
            ]
        }
        Sound::Pads => vec![tone(Wave::Noise, 0.0, 0.0, 0.0, 0.1, 0.5).lowpass(700.0)],
        Sound::Stumps => vec![
            tone(Wave::Noise, 0.0, 0.0, 0.0, 0.08, 0.6).lowpass(3000.0),
            tone(Wave::Triangle, 980.0, 760.0, 0.0, 0.18, 0.35),
            tone(Wave::Triangle, 1300.0, 1100.0, 0.06, 0.14, 0.25),
        ],
        Sound::Boundary { .. } => return,
        // A distant murmur, swelling and gone: never a hiss.
        Sound::Crowd(loud) => vec![
            tone(Wave::Noise, 0.0, 0.0, 0.0, 1.3, 0.1 * loud)
                .lowpass(500.0)
                .attack(0.4),
        ],
    };
    mixer.play(&tones, 1.0);
}

/// Seconds between changes to the readout.
const PERF_EVERY: f64 = 0.25;

/// Counts the frame drawn at `now` and, now and then, shows frames a
/// second and the triangles a frame in the corner.
fn perf(app: &mut App, now: f64) {
    app.frames.push_back(now);
    while app.frames.front().is_some_and(|t| now - t > 1.0) {
        app.frames.pop_front();
    }
    if now - app.perf_at >= PERF_EVERY {
        app.perf_at = now;
        set_text("perf", &perf_line(app.frames.len(), app.gpu.triangles()));
    }
}

/// `fps` frames a second, drawing `triangles` each, as the corner shows it.
fn perf_line(fps: usize, triangles: u64) -> String {
    let tris = match triangles {
        0..1_000 => triangles.to_string(),
        1_000..1_000_000 => format!("{:.1}k", triangles as f64 / 1e3),
        _ => format!("{:.2}M", triangles as f64 / 1e6),
    };
    format!("{fps} fps · {tris} triangles")
}

fn element(id: &str) -> Option<HtmlElement> {
    document()
        .get_element_by_id(id)
        .and_then(|e| e.dyn_into().ok())
}

fn set_text(id: &str, text: &str) {
    if let Some(e) = element(id) {
        e.set_text_content(Some(text));
    }
}

/// Moves the loading bar to `share` of its length. `loading.mjs` moves it up
/// to a half, as the game itself downloads.
fn loaded(share: f32) {
    if let Some(e) = element("loading-bar") {
        let _ = e.style().set_property("--loaded", &share.to_string());
    }
}

fn show(id: &str, on: bool) {
    if let Some(e) = element(id) {
        let _ = e.class_list().toggle_with_force("hidden", !on);
    }
}

fn place(id: &str, top: f32, height: Option<f32>) {
    if let Some(e) = element(id) {
        let style = e.style();
        let _ = style.set_property("top", &format!("{:.2}%", top * 100.0));
        if let Some(h) = height {
            let _ = style.set_property("height", &format!("{:.2}%", h * 100.0));
        }
    }
}

const YELLOW: &str = "rgba(242, 200, 60, 0.85)";
const GREEN: &str = "rgba(60, 220, 100, 0.95)";

/// The timing slider: the band to press in, the marker running down to
/// it, and where the press came.
fn meter(hint: Option<Hint>) {
    show("meter", hint.is_some());
    let Some(h) = hint else { return };
    // The band, cut off at the slider's ends.
    let top = (CENTRE - h.early).max(0.0);
    let bottom = (CENTRE + h.late).min(1.0);
    place("meter-band", top, Some(bottom - top));
    place("meter-centre", CENTRE, None);
    // Yellow at its edges, green on the centre line, which need not be
    // the band's middle: it forgives more early than late.
    if let Some(e) = element("meter-band") {
        let centre = 100.0 * (CENTRE - top) / (bottom - top).max(1e-4);
        let _ = e.style().set_property(
            "background",
            &format!(
                "linear-gradient(to bottom, {YELLOW} 0%, {GREEN} {centre:.1}%, {YELLOW} 100%)"
            ),
        );
    }
    place("meter-mark", h.marker, None);
    show("meter-press", h.pressed.is_some());
    if let Some((at, good)) = h.pressed {
        place("meter-press", at, None);
        if let Some(e) = element("meter-press") {
            let _ = e.class_list().toggle_with_force("good", good);
        }
    }
}

/// Moves what is along the bottom up clear of how to play, if it is there.
fn lift(helped: bool) {
    let Some(root) = document()
        .document_element()
        .and_then(|e| e.dyn_into::<HtmlElement>().ok())
    else {
        return;
    };
    let tall = element("how")
        .filter(|_| helped)
        .map_or(0, |e| e.offset_height());
    let up = format!("{tall}px");
    let style = root.style();
    if style.get_property_value("--how").ok().as_ref() != Some(&up) {
        let _ = style.set_property("--how", &up);
    }
}

/// The bat in the player's hand, hanging upright and leaning a little the
/// way a pull aims it, then played as `swung`: upright through a drive,
/// leaning out to one square of the wicket, flat across a pull.
fn draw_bat(bat: Option<Bat>, swung: Option<(Shot, Stroke)>) {
    show("bat", bat.is_some());
    if let Some(body) = document().body() {
        let _ = body
            .class_list()
            .toggle_with_force("holding", bat.is_some() && swung.is_none());
    }
    let (Some(b), Some(whole), Some(blade)) = (bat, element("bat"), element("bat-blade")) else {
        return;
    };
    let set = |name: &str, value: String| {
        let _ = blade.style().set_property(name, &value);
    };
    let [x, y] = b.at;
    let _ = whole
        .style()
        .set_property("transform", &format!("translate({x}px, {y}px)"));
    // The blade hangs, so it leans right by turning left.
    let lean = |share: f32, facing: f32| format!("{:.0}deg", -share * facing.to_degrees());
    set("--aim", lean(0.25, b.facing));
    let mut pulls = false;
    if let Some((shot, stroke)) = swung
        && let Key::Toward { left, long } = shot.key
    {
        let way = -f32::from(left).to_radians();
        let share = match stroke {
            Stroke::SquareDrive => 0.6,
            Stroke::SquareCut => 0.85,
            _ => 0.3,
        };
        let on = if long { b.back + 80.0 } else { 45.0 };
        pulls = stroke.pulls();
        // A cut over the top ends high.
        let up = if long && stroke == Stroke::SquareCut {
            60.0
        } else {
            0.0
        };
        set("--lean", lean(share, way));
        set("--right", format!("{:.0}px", on * way.sin()));
        set("--down", format!("{:.0}px", -on * way.cos() - up));
        set("--side", if left > 0 { "1" } else { "-1" }.to_owned());
    }
    for (class, on) in [
        ("armed", b.armed && swung.is_none()),
        ("swung", swung.is_some()),
        ("pulls", pulls),
    ] {
        let _ = whole.class_list().toggle_with_force(class, on);
    }
}

fn mark(selector_attr: &str, value: &str, on: bool) {
    if let Ok(list) = document().query_selector_all(&format!("[{selector_attr}=\"{value}\"]")) {
        for i in 0..list.length() {
            if let Some(e) = list
                .item(i)
                .and_then(|n| n.dyn_into::<web_sys::Element>().ok())
            {
                let _ = e.class_list().toggle_with_force("on", on);
            }
        }
    }
}

/// Writes `text` into `id` unless it is there already.
fn put(app: &mut App, id: &str, text: String) {
    if let Some(slot) = app.shown.iter_mut().find(|(k, _)| k == id) {
        if slot.1 == text {
            return;
        }
        slot.1 = text.clone();
    } else {
        app.shown.push((id.to_owned(), text.clone()));
    }
    set_text(id, &text);
    show(id, !text.is_empty());
}

/// Writes `html` into `id` unless it is there already.
fn put_html(app: &mut App, id: &str, html: String) {
    let key = format!("{id}#html");
    if app.shown.iter().any(|(k, v)| *k == key && *v == html) {
        return;
    }
    app.shown.retain(|(k, _)| *k != key);
    if let Some(e) = element(id) {
        e.set_inner_html(&html);
    }
    app.shown.push((key, html));
}

/// Sets the country list `id` to `side`, with `taken` greyed out.
fn sync_list(id: &str, side: Nation, taken: Option<Nation>) {
    let Some(list) = document()
        .get_element_by_id(id)
        .and_then(|e| e.dyn_into::<web_sys::HtmlSelectElement>().ok())
    else {
        return;
    };
    if list.value() != side.slug() {
        list.set_value(side.slug());
    }
    let Ok(options) = list.query_selector_all("option") else {
        return;
    };
    for k in 0..options.length() {
        if let Some(o) = options
            .item(k)
            .and_then(|o| o.dyn_into::<web_sys::Element>().ok())
        {
            let off = taken.is_some_and(|t| o.get_attribute("value").as_deref() == Some(t.slug()));
            if o.has_attribute("disabled") != off {
                let _ = o.toggle_attribute_with_force("disabled", off);
            }
        }
    }
}

fn hud(app: &mut App, now: f64) {
    let bat = app.bat();
    let s = &app.session;
    let phase = s.phase.clone();
    let menu = matches!(phase, Phase::Menu);
    let over = matches!(phase, Phase::Over);
    let between = matches!(phase, Phase::Break);
    let replay = matches!(phase, Phase::Replay { .. });
    let next = matches!(phase, Phase::NextBatter { .. });
    let opening = matches!(phase, Phase::Openers { .. });
    let tossing = matches!(phase, Phase::Toss { .. });
    let paused = app.clock.paused();
    let vital = cards::vital(s, now);
    let facing = cards::facing(s, now);
    let toss = cards::toss(s);
    let theirs = s.computer_bats().is_some();
    let (openers, openers_title) = if opening {
        let whose = match s.players {
            Players::One => format!("Your openers{}", cards::small(&cards::tie(s))),
            Players::Two => format!("{}, your openers", s.called(s.player())),
        };
        (cards::openers(s), whose)
    } else {
        Default::default()
    };
    let (picks, next_title) = if next {
        (cards::next_batter(s), cards::next_title(s))
    } else {
        Default::default()
    };
    let scorecards = if paused || between || over {
        cards::scorecards(s, now)
    } else {
        String::new()
    };
    let next_go = cards::carry_on(s);
    let round = s.cup.map(|c| format!(" · {}", c.name()));
    let stakes = format!(
        "{vital} <small>{}{}</small>",
        s.difficulty.name(),
        round.unwrap_or_default()
    );
    let banner = if menu || over || between || next || opening || tossing {
        String::new()
    } else {
        s.banner(now).unwrap_or_default()
    };
    let caption = s.caption_by_board(now).unwrap_or_default();
    let left = match phase {
        Phase::Practice { until, .. } => Some((until - now).ceil().max(0.0)),
        _ => None,
    };
    let practice = left.is_some();
    let calibrating = matches!(phase, Phase::Calibrate { .. });
    let posing = phase == Phase::Poses;
    let score = if menu || tossing || practice || calibrating || posing {
        String::new()
    } else {
        board::Words::of(s, now).spoken()
    };
    let lag = s.lag;
    // Practice says it in the middle, not under a score there isn't yet.
    let (did, caption) = if practice {
        (caption, String::new())
    } else {
        (String::new(), caption)
    };
    let result = s.result();
    let told = app.bests.told(s);
    let (over_title, go_again) = (cards::over_title(s), cards::again(s));
    let bracket = s.cup.map(|c| cards::bracket(&c)).unwrap_or_default();
    let early = !s.sunk_in(now);
    let break_result = cards::standing(s);
    let (format, players) = (s.format, s.players);
    let (difficulty, batting, person) = (s.difficulty, s.batting, s.person);
    let coach = s.coaching();
    let running = s.running(now);
    let hit = s.since_the_hit(now);
    let teams = s.teams;
    let pausable = app.pausable();
    let awake = pausable && !paused;
    if awake != app.awake {
        app.awake = awake;
        native::tell(if awake { "awake" } else { "idle" });
    }
    // Nothing more to do with this ball but run.
    let bowling = s.bowling();
    let let_go = bowling && matches!(s.spell.stage, Stage::LetGo(_));
    let done = hit.is_some() || s.banner(now).is_some() || let_go;
    // Long enough after the press to see how it was timed.
    let timed = if bowling {
        s.ball_time(now) < 0.9 && !s.at_the_mark() && !s.choosing()
    } else {
        hit.is_none_or(|since| since < 0.9) && s.banner(now).is_none()
    };
    // Out of the way of a ball that has been hit.
    let who = s.choosing();
    let bowls = bowling && phase == Phase::Ball && !paused && !who && hit.is_none();
    let holding = bowls && !let_go;
    let at_the_mark = s.at_the_mark();
    let (bowlers, bowler_title) = if who {
        (cards::bowlers(s), cards::bowler_title(s))
    } else {
        Default::default()
    };
    let choices = if holding {
        cards::ball_choices(s)
    } else {
        String::new()
    };
    let (play, build) = (s.play, s.build);
    let kept = s.kept.as_ref().map(Match::score);
    let anew = s.anew;
    let press = match (bowling && phase == Phase::Ball, s.at_the_mark()) {
        (false, _) => "Hit",
        (true, true) => "Run in",
        (true, false) => "Let go",
    };
    meter(s.hint(now).filter(|_| timed));
    draw_bat(bat, s.stroke());
    if let Some(body) = document().body() {
        let _ = body
            .class_list()
            .toggle_with_force("dragging", matches!(batting, Batting::Pull | Batting::Push));
    }
    let asks = app.recording.as_ref().and_then(|r| r.asks(wall()));
    if let Some(body) = document().body() {
        let _ = body.class_list().toggle_with_force("bowling", bowling);
        let _ = body
            .class_list()
            .toggle_with_force("aiming", at_the_mark && !paused);
        let crosses = at_the_mark && s.spell.crossing() && !s.still;
        let _ = body.class_list().toggle_with_force("crossing", crosses);
    }
    show("choose", holding);
    show("lengths", at_the_mark && !paused);
    show("who-bowls", who && !paused);
    put_html(app, "bowler-title", bowler_title);
    put_html(app, "bowlers", bowlers);
    put_html(app, "choose", choices);
    mark("data-side-of", "male", build == Build::Man);
    mark("data-side-of", "female", build == Build::Woman);
    mark("data-play", "bat", play == Play::Bat);
    mark("data-play", "bowl", play == Play::Bowl);
    mark("data-play", "both", play == Play::Both);
    if let Some(pad) = element("pad-hit")
        && pad.get_attribute("aria-label").as_deref() != Some(press)
    {
        let _ = pad.set_attribute("aria-label", press);
    }
    put(app, "pad-word", press.to_owned());
    let back = kept.is_some() && !anew;
    let fresh = if back {
        "New game"
    } else {
        "Start <kbd>Space</kbd>"
    };
    if let Some(card) = element("menu") {
        let _ = card.class_list().toggle_with_force("kept", back);
    }
    show("go-back", kept.is_some() && anew);
    put_html(app, "play", fresh.to_owned());
    show("go-on", back);
    put(app, "kept", kept.unwrap_or_default());
    show("menu", menu && asks.is_none());
    show("batting", CAMERA);
    show("recording", asks.is_some());
    if let Some((words, n, of)) = asks {
        put(app, "record-asks", words.to_owned());
        put(app, "record-count", format!("{n} of {of}"));
    }
    show("over", over);
    show("break", between);
    show("next-batter", next && !paused);
    show("toss", tossing);
    show("tossed", theirs);
    show("openers", opening && !paused);
    put_html(app, "toss-words", toss);
    put_html(app, "openers-title", openers_title);
    put_html(app, "opening", openers);
    put_html(app, "next-title", next_title);
    put_html(app, "picks", picks);
    for id in ["paused-card", "break-card", "over-card"] {
        put_html(app, id, scorecards.clone());
    }
    put(app, "next", next_go);
    // Nor is the score up while somebody is chosen.
    let scored = !paused && !next && !who;
    show("vital", !vital.is_empty() && scored);
    put_html(app, "vital", vital);
    show("facing", !facing.is_empty() && scored);
    put_html(app, "facing", facing);
    show("replay-tag", replay);
    let helped = app.helped && pausable && !paused && !next && !opening && !who;
    show("how", helped);
    put_html(app, "how", cards::how_to(bowling, difficulty, batting));
    lift(helped);
    show("skip-calibrate", calibrating && !paused);
    show("calibrated", lag.is_some());
    if let Some(lag) = lag {
        put(app, "lag", format!("Your timing: {:+.0} ms", lag * 1000.0));
    }
    show("practice", practice && !paused);
    let clicks = matches!(batting, Batting::Click | Batting::Camera);
    // To run takes the place of to hit, once it is hit.
    let pads = clicks || bowling;
    show(
        "pad",
        pausable && !paused && !posing && !next && !opening && !who && pads && !done,
    );
    // Not before a press means it.
    let runs = running.filter(|_| hit >= Some(KEYS_RUN));
    show("run", runs.is_some() && !paused);
    if let Some(r) = running {
        put_html(app, "run-words", run_words(r));
        put_html(app, "run-how", RUN_HOW.to_owned());
        if let Some(e) = element("run") {
            let list = e.class_list();
            let _ = list.toggle_with_force("goes", !r.ready);
            let _ = list.toggle_with_force("pressed", r.ready && r.pressed);
        }
    }
    show(
        "nudges",
        phase == Phase::Ball && !bowling && !paused && !done,
    );
    show(
        "drag",
        matches!(coach, Some(Coach::Drag | Coach::Flick)) && !paused,
    );
    if let Some(arrow) = element("drag") {
        let _ = arrow
            .class_list()
            .toggle_with_force("up", coach == Some(Coach::Flick));
    }
    show("pause", pausable && !paused);
    show(
        "help",
        pausable && !paused && !next && !opening && !posing && !who,
    );
    mark("id", "help", helped);
    show("paused", paused);
    pairing(app, menu, paused);
    watching(app, menu, phase == Phase::Poses, paused);
    put(app, "score", score);
    put(app, "banner", banner);
    put(app, "caption", caption);
    if let Some(left) = left {
        put(app, "practice-left", format!("{left:.0}"));
        put(app, "practice-did", did);
    }
    put(app, "result", result);
    show("best", !told.is_empty());
    put(app, "best", told);
    put(app, "over-title", over_title.to_owned());
    for id in ["openers-draw", "toss-draw", "over-draw"] {
        put_html(app, id, bracket.clone());
    }
    // A tap meant for the last ball is not for what came up under it.
    if let Some(ends) = element("ends") {
        let _ = ends.class_list().toggle_with_force("early", early);
    }
    put_html(app, "again", format!("{go_again} <kbd>Space</kbd>"));
    put(app, "break-result", break_result);
    put_html(app, "stakes", stakes);
    for (d, name) in [
        (Difficulty::Easy, "easy"),
        (Difficulty::Medium, "medium"),
        (Difficulty::Hard, "hard"),
    ] {
        mark("data-difficulty", name, d == difficulty);
    }
    mark("data-view", "first", person == Person::First);
    mark("data-view", "third", person == Person::Third);
    mark("data-batting", "click", batting == Batting::Click);
    mark("data-batting", "pull", batting == Batting::Pull);
    mark("data-batting", "push", batting == Batting::Push);
    mark("data-batting", "phone", batting == Batting::Phone);
    mark("data-batting", "camera", batting == Batting::Camera);
    mark("data-players", "1", players == Players::One);
    mark("data-players", "2", players == Players::Two);
    if let Some(e) = element("menu") {
        let _ = e
            .class_list()
            .toggle_with_force("two", players == Players::Two);
    }
    // Each list shows its player's side and can't pick the other's.
    for (id, side, other) in [
        (
            "nation",
            teams[0],
            (players == Players::Two).then_some(teams[1]),
        ),
        ("nation2", teams[1], Some(teams[0])),
    ] {
        sync_list(id, side, other);
    }
    if let Some(e) = element("pad") {
        let easy = difficulty == Difficulty::Easy || bowling;
        let _ = e.class_list().toggle_with_force("easy", easy);
    }
    for n in Format::OVERS {
        mark("data-overs", &n.to_string(), n == format.overs);
    }
    if let Some(box_) = document()
        .get_element_by_id("running")
        .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok())
        && box_.checked() != format.running
    {
        box_.set_checked(format.running);
    }
}

/// How the camera stands, on the menu; the pose to copy; and on the paused
/// card, why play stopped.
fn watching(app: &mut App, menu: bool, posing: bool, paused: bool) {
    let Some(eye) = &app.eye else {
        show("sight", false);
        show("eye", false);
        show("poses", false);
        show("repose", false);
        show("eye-lost", false);
        return;
    };
    let (status, open) = match eye.webcam.state() {
        watch::State::Opening => ("Opening the webcam…".to_owned(), false),
        watch::State::Open if eye.there(wall()) => ("The webcam can see you".to_owned(), true),
        watch::State::Open => ("The webcam is on: step into the picture".to_owned(), true),
        watch::State::Shut(why) => (why, false),
    };
    let pose = eye.poses.pose();
    let (n, of) = eye.poses.count();
    let advice = eye.poses.advice().unwrap_or("Hold it there");
    let held = eye.poses.progress();
    let stopped = eye.stopped;
    let reads = eye.reads();
    let (measured, (across, forward)) = (eye.stepping.is_some(), eye.stood);
    show("sight", open);
    show("floor", measured);
    if let Some(dot) = element("floor-dot") {
        let (back, on) = FORWARD_RANGE;
        let down = if forward < 0.0 {
            -(forward / back)
        } else {
            forward / on
        };
        let place = format!("--x: {:.2}; --y: {:.2}", -across / ACROSS_MOST, -down);
        let _ = dot.set_attribute("style", &place);
    }
    show("eye", menu);
    show("poses", posing && !paused);
    show("repose", paused && !posing);
    show("eye-lost", paused && stopped);
    may_play(open);
    if let Some(card) = element("poses") {
        let _ = card.set_attribute("data-pose", pose.name());
    }
    if let Some(bar) = element("pose-held") {
        let _ = bar.set_attribute("style", &format!("--held: {held:.2}"));
    }
    if let Some(body) = document().body() {
        let _ = body
            .class_list()
            .toggle_with_force("posing", posing && !paused);
    }
    put(app, "sight-reads", reads);
    put(app, "pose-count", format!("{n} of {of}"));
    put(app, "pose-asks", pose.asks().to_owned());
    put(app, "pose-advice", advice.to_owned());
    let lost = if open {
        "You left the picture. Step back in and play goes on.".to_owned()
    } else {
        format!("{status}. Quit to the menu to choose it again.")
    };
    put(app, "eye-lost", lost);
    put(app, "eye-status", status);
}

/// Whether the buttons that start play can be pressed.
fn may_play(can: bool) {
    for button in ["play", "go-on"].into_iter().filter_map(element) {
        let _ = button.toggle_attribute_with_force("disabled", !can);
    }
}

/// Why play stopped, when the phone has gone.
const LOST: &str = "The phone has lost the game: it is reconnecting. Keep its page open.";

/// The QR code and how the phone stands, on the menu; and on the paused
/// card, why play stopped.
fn pairing(app: &mut App, menu: bool, paused: bool) {
    let Some(p) = app.paired.as_ref() else {
        show("pairing", false);
        show("phone-lost", false);
        may_play(true);
        return;
    };
    let (status, ready, url, qr) = (p.status(), p.ready(), p.link.bat_url(), p.qr.clone());
    let joined = p.joined;
    show("pairing", menu);
    show("phone-lost", paused && !ready);
    may_play(ready);
    show("record", ready);
    put(app, "pair-status", status.clone());
    put(
        app,
        "phone-lost",
        if joined { status } else { LOST.to_owned() },
    );
    put(app, "pair-url", url.clone());
    put_html(app, "pair-qr", qr);
}
