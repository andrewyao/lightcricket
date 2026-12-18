//! The browser: the canvas, keys and clicks, the frame loop, the HUD, and
//! sound.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use lightaudio::web::Mixer;
use lightaudio::{Tone, Wave, tone};
use lightrender::{Gpu, Instance};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{Document, HtmlCanvasElement, HtmlElement, KeyboardEvent, MouseEvent, PointerEvent};

use client::frame;
use client::nation::Nation;
use client::native;
use client::pull::Pull;
use client::saved::{self, Bests};
use client::session::{Batting, CENTRE, Hint, Input, Phase, Players, Session, Sound};
use game::difficulty::Difficulty;
use game::innings::Format;
use game::shot::Key;
use game::stance::Hand;

/// The frame callback, which asks for itself again.
type Frame = Closure<dyn FnMut()>;

struct App {
    gpu: Gpu,
    session: Session,
    clock: Clock,
    ground: Vec<Instance>,
    last: f64,
    /// The finger or mouse button pulling the bat back, by its pointer id.
    pull: Option<(i32, Pull)>,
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
    /// The choices and bests as last written to the browser.
    saved: String,
    /// Whether the app was last told to keep the screen awake.
    awake: bool,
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
        let t = self.clock.now();
        self.session.input(i, t);
    }

    /// Whether there is play to stop: a ball or its replay.
    fn pausable(&self) -> bool {
        matches!(self.session.phase, Phase::Ball | Phase::Replay { .. })
    }

    fn pause(&mut self) {
        if self.pausable() {
            self.pull = None;
            self.clock.pause();
        }
    }

    /// How far up the player holds the bat, if they are the one lifting it.
    fn held(&self) -> Option<f32> {
        (self.session.batting == Batting::Pull && !self.keyed)
            .then(|| self.pull.map_or(0.0, |(_, p)| p.lift()))
    }

    /// A press on the field when batting by pulling: in a replay it moves
    /// on, else it takes hold of the bat.
    fn press(&mut self, e: &PointerEvent) {
        if matches!(self.session.phase, Phase::Replay { .. }) {
            self.input(Input::Go);
        } else if self.session.phase == Phase::Ball && self.pull.is_none() {
            self.pull = Some((e.pointer_id(), Pull::new(place_of(e))));
        }
    }

    /// The pull `e` belongs to, moved to where it is now.
    fn pulling(&mut self, e: &PointerEvent) -> Option<Pull> {
        let (id, pull) = self.pull.as_mut()?;
        if *id != e.pointer_id() {
            return None;
        }
        pull.at = place_of(e);
        Some(*pull)
    }

    fn quit(&mut self) {
        self.clock.resume();
        self.input(Input::Back);
    }
}

fn place_of(e: &PointerEvent) -> [f32; 2] {
    [e.client_x() as f32, e.client_y() as f32]
}

fn storage() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

/// Where the browser keeps the choices and bests.
const SAVED: &str = "lightcricket.saved";

/// Writes the choices and bests to the browser, if they have changed.
fn keep(app: &mut App) {
    app.bests.record(&app.session);
    let line = saved::save(&app.session, &app.bests);
    if line != app.saved {
        if let Some(s) = storage() {
            let _ = s.set_item(SAVED, &line);
        }
        app.saved = line;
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
    let installed = art::ready().await.map_err(|e| format!("{e:?}"))?;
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
    let app = Rc::new(RefCell::new(App {
        gpu,
        session,
        clock: Clock::default(),
        ground: frame::ground(),
        last: wall(),
        pull: None,
        keyed: false,
        mixer: Mixer::new("lightcricket"),
        shown: Vec::new(),
        frames: VecDeque::new(),
        perf_at: f64::NEG_INFINITY,
        bests,
        saved,
        awake: false,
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

/// The way a mouse `button` hits at `level`: either button any way on
/// Easy, left and right on the others.
fn mouse_key(button: i16, level: Difficulty) -> Option<Key> {
    match (level, button) {
        (Difficulty::Easy, 0 | 2) => Some(Key::Any),
        (_, 0) => Some(Key::Left),
        (_, 2) => Some(Key::Right),
        _ => None,
    }
}

/// The input a key means while the session is in `phase` at `level`.
fn input(e: &KeyboardEvent, level: Difficulty, phase: &Phase) -> Option<Input> {
    let code = e.code();
    if *phase == Phase::Ball
        && let Some(key) = hit_key(&code, level)
    {
        return Some(Input::Shot {
            key,
            soft: e.shift_key(),
        });
    }
    match code.as_str() {
        "ArrowLeft" => Some(Input::Nudge(1, 0)),
        "ArrowRight" => Some(Input::Nudge(-1, 0)),
        "ArrowUp" => Some(Input::Nudge(0, 1)),
        "ArrowDown" => Some(Input::Nudge(0, -1)),
        "Space" | "Enter" => Some(Input::Go),
        "Escape" => Some(Input::Back),
        "Digit1" => Some(Input::Difficulty(Difficulty::Easy)),
        "Digit2" => Some(Input::Difficulty(Difficulty::Medium)),
        "Digit3" => Some(Input::Difficulty(Difficulty::Hard)),
        "KeyL" => Some(Input::Hand(Hand::Left)),
        "KeyR" => Some(Input::Hand(Hand::Right)),
        _ => None,
    }
}

/// The menu's table of how to hit at `level`.
fn controls(level: Difficulty, batting: Batting) -> String {
    let rows: &[[&str; 4]] = match (level, batting) {
        (Difficulty::Easy, Batting::Pull) => &[
            ["Keyboard", "<kbd>Space</kbd>", "", ""],
            ["Mouse, touch", "Pull down, let go", "", ""],
        ],
        (_, Batting::Pull) => &[
            ["", "Hit towards left", "Straight", "Hit towards right"],
            [
                "Keyboard",
                "<kbd>Q</kbd>",
                "<kbd>W</kbd> or <kbd>Space</kbd>",
                "<kbd>E</kbd>",
            ],
            [
                "Mouse, touch",
                "Pull down and right",
                "Pull down",
                "Pull down and left",
            ],
        ],
        (Difficulty::Easy, Batting::Click) => &[
            ["Keyboard", "<kbd>Space</kbd>", "", ""],
            ["Mouse", "Either button", "", ""],
            ["Mobile", "The Hit button", "", ""],
        ],
        (_, Batting::Click) => &[
            ["", "Hit towards left", "Straight", "Hit towards right"],
            [
                "Keyboard",
                "<kbd>Q</kbd>",
                "<kbd>W</kbd> or <kbd>Space</kbd>",
                "<kbd>E</kbd>",
            ],
            ["Mouse", "Left", "", "Right"],
            ["Mobile", "Left button", "", "Right button"],
        ],
    };
    // Easy has one way to hit, so no header row naming the ways.
    let (cols, head) = if level == Difficulty::Easy {
        (2, false)
    } else {
        (4, true)
    };
    let mut html = String::new();
    for (i, row) in rows.iter().enumerate() {
        for (j, cell) in row[..cols].iter().enumerate() {
            let class = match (i, j) {
                (0, _) if head => "head",
                (_, 0) => "what",
                _ => "",
            };
            html.push_str(&format!("<span class=\"{class}\">{cell}</span>"));
        }
    }
    html
}

/// The reminder of how to hit, under the play.
fn keys_hint(level: Difficulty, batting: Batting) -> &'static str {
    match (level, batting) {
        (Difficulty::Easy, Batting::Click) => "<kbd>Space</kbd> or click to hit",
        (Difficulty::Easy, Batting::Pull) => "<kbd>Space</kbd>, or pull down and let go",
        (_, Batting::Click) => {
            "<kbd>Q</kbd> left · <kbd>W</kbd> straight · <kbd>E</kbd> right, or click left · right"
        }
        (_, Batting::Pull) => {
            "<kbd>Q</kbd> left · <kbd>W</kbd> straight · <kbd>E</kbd> right, or pull back and let go"
        }
    }
}

/// The phone menu's one line on how to hit.
fn tip(level: Difficulty, batting: Batting) -> &'static str {
    match (level, batting) {
        (_, Batting::Click) => "Tap as the marker crosses the green.",
        (Difficulty::Easy, Batting::Pull) => "Pull down, let go on the green.",
        (_, Batting::Pull) => "Pull down, let go on the green. Pull left to hit right.",
    }
}

/// Whether `e` landed on the field itself, not on a button over it.
fn on_stage(e: &web_sys::Event) -> bool {
    e.target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        .is_some_and(|t| t.id() == "stage")
}

fn listen(app: &Rc<RefCell<App>>) {
    // The touch pad: where a finger lands picks the way to hit, and in a
    // replay a tap moves on. The arrows beside it step across.
    let a = app.clone();
    let taps = Closure::<dyn FnMut(PointerEvent)>::new(move |e: PointerEvent| {
        if e.pointer_type() == "touch" {
            let _ = document().body().map(|b| b.class_list().add_1("touch"));
        }
        if on_stage(&e) {
            let mut app = a.borrow_mut();
            if app.session.batting == Batting::Click || app.clock.paused() || e.button() != 0 {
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
            .and_then(|t| t.closest("[data-key], [data-nudge]").ok().flatten())
        else {
            return;
        };
        e.prevent_default();
        let mut app = a.borrow_mut();
        if app.clock.paused() {
            return;
        }
        app.mixer.wake();
        let i = match (
            el.get_attribute("data-key").as_deref(),
            el.get_attribute("data-nudge").as_deref(),
        ) {
            (_, Some("left")) => Input::Nudge(1, 0),
            (_, Some("right")) => Input::Nudge(-1, 0),
            (Some(_), _) if app.session.phase != Phase::Ball => Input::Go,
            (Some("left"), _) => Input::Shot {
                key: Key::Left,
                soft: false,
            },
            (Some("right"), _) => Input::Shot {
                key: Key::Right,
                soft: false,
            },
            (Some("any"), _) => Input::Shot {
                key: Key::Any,
                soft: false,
            },
            _ => return,
        };
        app.input(i);
    });
    document()
        .add_event_listener_with_callback("pointerdown", taps.as_ref().unchecked_ref())
        .expect("taps can be felt");
    taps.forget();

    // The pull, from there: it moves, and it is let go or lost.
    let a = app.clone();
    let pulls = Closure::<dyn FnMut(PointerEvent)>::new(move |e: PointerEvent| {
        let mut app = a.borrow_mut();
        let Some(pull) = app.pulling(&e) else {
            return;
        };
        match e.type_().as_str() {
            "pointerup" => {
                app.pull = None;
                // Some browsers let sound start only as a finger lifts.
                app.mixer.wake();
                if let Some(key) = pull.key(app.session.difficulty) {
                    let soft = e.shift_key();
                    app.input(Input::Shot { key, soft });
                }
            }
            "pointercancel" => app.pull = None,
            _ => {}
        }
    });
    for name in ["pointermove", "pointerup", "pointercancel"] {
        document()
            .add_event_listener_with_callback(name, pulls.as_ref().unchecked_ref())
            .expect("pulls can be felt");
    }
    pulls.forget();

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
        let Some(i) = input(&e, app.session.difficulty, &app.session.phase) else {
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
        if e.repeat() && !matches!(i, Input::Nudge(..)) {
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
        app.input(i);
    });
    window()
        .add_event_listener_with_callback("keydown", keys.as_ref().unchecked_ref())
        .expect("keys can be heard");
    keys.forget();

    // The mouse on the field: on Easy either button hits; above it the left
    // button hits left, the right button right, Shift softly. In a replay
    // either moves on. Any other button does nothing.
    let a = app.clone();
    let buttons = Closure::<dyn FnMut(MouseEvent)>::new(move |e: MouseEvent| {
        if !on_stage(&e) {
            return;
        }
        let mut app = a.borrow_mut();
        if app.session.batting == Batting::Pull || app.clock.paused() {
            return;
        }
        let Some(key) = mouse_key(e.button(), app.session.difficulty) else {
            return;
        };
        e.prevent_default();
        app.mixer.wake();
        let i = if app.session.phase == Phase::Ball {
            Input::Shot {
                key,
                soft: e.shift_key(),
            }
        } else if matches!(app.session.phase, Phase::Replay { .. }) {
            Input::Go
        } else {
            return;
        };
        app.input(i);
    });
    document()
        .add_event_listener_with_callback("mousedown", buttons.as_ref().unchecked_ref())
        .expect("the mouse can be heard");
    buttons.forget();
    // The right button is a stroke, not a menu.
    let menu = Closure::<dyn FnMut(MouseEvent)>::new(move |e: MouseEvent| {
        if on_stage(&e) {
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
        let hand = if value == "left" {
            Hand::Left
        } else {
            Hand::Right
        };
        let i = match (list.id().as_str(), Nation::from_slug(&value)) {
            ("hand", _) => Input::Hand(hand),
            ("hand2", _) => Input::Hand2(hand),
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
            "resume" => return a.borrow_mut().clock.resume(),
            "quit" => return a.borrow_mut().quit(),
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
        if let Some(batting) = el.get_attribute("data-batting") {
            let b = if batting == "pull" {
                Batting::Pull
            } else {
                Batting::Click
            };
            a.borrow_mut().input(Input::Batting(b));
            return;
        }
        let i = match (
            el.get_attribute("data-difficulty").as_deref(),
            el.id().as_str(),
        ) {
            (Some("easy"), _) => Input::Difficulty(Difficulty::Easy),
            (Some("medium"), _) => Input::Difficulty(Difficulty::Medium),
            (Some("hard"), _) => Input::Difficulty(Difficulty::Hard),
            (_, "play" | "again" | "next") => Input::Go,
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
            let held = app.held();
            app.session.pull(held);
            let sounds = app.session.tick(t);
            for s in sounds {
                play(&app.mixer, s);
            }
            let aspect = app.gpu.aspect();
            let App {
                session,
                ground,
                gpu,
                ..
            } = &mut *app;
            let (view, scene) = frame::build(session, ground, t, dt, aspect);
            gpu.draw(&view, &scene.draw());
            perf(&mut app, wall());
            keep(&mut app);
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

fn play(mixer: &Mixer, sound: Sound) {
    match sound {
        Sound::Bat(sweet) => native::tell(&format!("bat {sweet:.2}")),
        Sound::Pads => native::tell("pads"),
        Sound::Stumps => native::tell("stumps"),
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

/// The pull, drawn from where it began to the finger, gold once letting go
/// would swing, and an arrow the way it would hit if there is a choice.
fn draw_pull(pull: Option<Pull>, level: Difficulty) {
    let set = |id: &str, name: &str, value: String| {
        if let Some(e) = document().get_element_by_id(id) {
            let _ = e.set_attribute(name, &value);
        }
    };
    let Some(p) = pull else {
        return set("pull", "class", "hidden".to_owned());
    };
    let ([x, y], [to_x, to_y]) = (p.from, p.at);
    for (name, value) in [("x1", x), ("y1", y), ("x2", to_x), ("y2", to_y)] {
        set("pull-line", name, value.to_string());
    }
    let key = p.key(level);
    set(
        "pull",
        "class",
        if key.is_some() { "armed" } else { "" }.to_owned(),
    );
    let turn = match key {
        Some(Key::Left) => Some(-50),
        Some(Key::Straight) => Some(0),
        Some(Key::Right) => Some(50),
        Some(Key::Any) | None => None,
    };
    let arrow = turn.map_or("scale(0)".to_owned(), |turn| {
        format!("translate({x} {y}) rotate({turn})")
    });
    set("pull-arrow", "transform", arrow);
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
    let s = &app.session;
    let phase = s.phase.clone();
    let menu = matches!(phase, Phase::Menu);
    let over = matches!(phase, Phase::Over);
    let between = matches!(phase, Phase::Break);
    let two = s.players == Players::Two;
    let replay = matches!(phase, Phase::Replay { .. });
    let i = &s.innings;
    let score = format!("{}/{}", i.runs, i.wickets);
    let overs = format!("{}.{}/{} ov", i.balls / 6, i.balls % 6, i.format.overs);
    let left = i.balls_left();
    let need = match i.needed() {
        Some(0) => String::new(),
        Some(needed) => format!("{needed} off {left}"),
        None if left == 1 => "1 ball left".to_owned(),
        None => format!("{left} balls left"),
    };
    let aim = match i.target {
        Some(target) => format!("Target {target}"),
        None => "Setting the target".to_owned(),
    };
    let stakes = format!("{aim} · {} · {}", s.difficulty.name(), i.hand.name());
    let banner = if menu || over || between {
        String::new()
    } else {
        s.banner(now).unwrap_or_default()
    };
    let caption = s.caption(now).unwrap_or_default();
    let result = s.result();
    let (level_of, length) = if over {
        (i.difficulty, i.format.overs)
    } else {
        (s.difficulty, s.format.overs)
    };
    let best = match app.bests.get(level_of, length) {
        Some(runs) if !two => format!("Best on {}, {length} overs: {runs}", level_of.name()),
        _ => String::new(),
    };
    let break_result = match &s.first {
        Some(f) if between => format!(
            "{} (Player 1) made {}/{}. {} (Player 2) need {} off {} balls.",
            s.sides.batting.name(),
            f.runs,
            f.wickets,
            s.sides.fielding.name(),
            f.runs + 1,
            f.format.balls()
        ),
        _ => String::new(),
    };
    let ([hand, hand2], format, players) = (s.hands, s.format, s.players);
    let (difficulty, batting) = (s.difficulty, s.batting);
    let playing = phase == Phase::Ball;
    let mine = s.match_sides();
    let paused = app.clock.paused();
    let pausable = app.pausable();
    let awake = pausable && !paused;
    if awake != app.awake {
        app.awake = awake;
        native::tell(if awake { "awake" } else { "idle" });
    }
    meter(s.hint(now));
    draw_pull(app.pull.map(|(_, p)| p).filter(|_| playing), difficulty);
    if let Some(body) = document().body() {
        let _ = body
            .class_list()
            .toggle_with_force("pulling", batting == Batting::Pull);
    }
    show("menu", menu);
    show("over", over);
    show("break", between);
    show("scoreboard", !menu);
    show("replay-tag", replay);
    show("keys", !menu && !over && !between);
    show("pad", pausable && !paused && batting == Batting::Click);
    show("nudges", matches!(phase, Phase::Ball) && !paused);
    show("pause", pausable && !paused);
    show("paused", paused);
    put(app, "score", score);
    put(app, "need", need);
    put(app, "overs", overs);
    put(app, "banner", banner);
    put(app, "caption", caption);
    put(app, "result", result);
    put(app, "best", best.clone());
    put(app, "over-best", best);
    put(app, "break-result", break_result);
    put(app, "stakes", stakes);
    for (d, name) in [
        (Difficulty::Easy, "easy"),
        (Difficulty::Medium, "medium"),
        (Difficulty::Hard, "hard"),
    ] {
        mark("data-difficulty", name, d == difficulty);
    }
    for (id, h) in [("hand", hand), ("hand2", hand2)] {
        if let Some(list) =
            element(id).and_then(|e| e.dyn_into::<web_sys::HtmlSelectElement>().ok())
        {
            let value = if h == Hand::Left { "left" } else { "right" };
            if list.value() != value {
                list.set_value(value);
            }
        }
    }
    mark("data-batting", "click", batting == Batting::Click);
    mark("data-batting", "pull", batting == Batting::Pull);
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
            mine.batting,
            (players == Players::Two).then_some(mine.fielding),
        ),
        ("nation2", mine.fielding, Some(mine.batting)),
    ] {
        sync_list(id, side, other);
    }
    for id in ["pad", "controls"] {
        if let Some(e) = element(id) {
            let _ = e
                .class_list()
                .toggle_with_force("easy", difficulty == Difficulty::Easy);
        }
    }
    put_html(app, "controls", controls(difficulty, batting));
    put(app, "tip", tip(difficulty, batting).to_owned());
    put_html(app, "keys-hit", keys_hint(difficulty, batting).to_owned());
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
