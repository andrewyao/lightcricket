//! The page's end of the webcam (`watch.mjs`): opened when the player picks
//! it, and what it sees passed on. The picture stays in this browser.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use client::eye::Seen;
use glam::Vec3;
use js_sys::{Array, Function, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;

#[wasm_bindgen]
extern "C" {
    /// Defined in `index.html`. Says how to stop it, once it is open.
    #[wasm_bindgen(js_name = openEye, catch)]
    async fn open_eye(
        seen: &Closure<dyn FnMut(JsValue)>,
        lost: &Closure<dyn FnMut(JsValue)>,
    ) -> Result<JsValue, JsValue>;
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Opening,
    Open,
    /// It can't be used, and why, in words for the player.
    Shut(String),
}

struct Inside {
    state: RefCell<State>,
    seen: RefCell<Vec<Seen>>,
    stop: RefCell<Option<Function>>,
    /// Whether nobody wants it any more.
    done: Cell<bool>,
}

/// The webcam, open for as long as this is kept.
pub struct Webcam(Rc<Inside>);

fn point(of: &JsValue, name: &str) -> Option<Vec3> {
    let p = Reflect::get(of, &name.into()).ok()?;
    let p = Array::from(p.dyn_ref::<Array>()?);
    let at = |i| p.get(i).as_f64().map(|v| v as f32);
    Some(Vec3::new(at(0)?, at(1)?, at(2)?))
}

fn read(told: &JsValue) -> Option<Seen> {
    let at = Reflect::get(told, &"t".into()).ok()?.as_f64()? / 1000.0;
    let of = Reflect::get(told, &"seen".into()).ok()?;
    if of.is_null() {
        return Some(Seen {
            at,
            ..Seen::default()
        });
    }
    Some(Seen {
        at,
        shoulders: [point(&of, "leftShoulder"), point(&of, "rightShoulder")],
        wrists: [point(&of, "leftWrist"), point(&of, "rightWrist")],
    })
}

/// Why it can't be used, from the browser's own name for it.
fn why(e: &JsValue) -> String {
    let name = Reflect::get(e, &"name".into())
        .ok()
        .and_then(|n| n.as_string())
        .unwrap_or_default();
    match name.as_str() {
        "NotFoundError" | "OverconstrainedError" => "No webcam found on this computer",
        "NotAllowedError" => "The browser wasn't allowed to use the webcam",
        "NotReadableError" | "AbortError" => "Another app is using the webcam",
        _ => "The webcam can't be used here",
    }
    .to_owned()
}

impl Webcam {
    pub fn open() -> Webcam {
        let inside = Rc::new(Inside {
            state: RefCell::new(State::Opening),
            seen: RefCell::default(),
            stop: RefCell::default(),
            done: Cell::new(false),
        });
        spawn_local(run(Rc::downgrade(&inside)));
        Webcam(inside)
    }

    pub fn state(&self) -> State {
        self.0.state.borrow().clone()
    }

    /// What it has seen since last asked.
    pub fn take(&self) -> Vec<Seen> {
        std::mem::take(&mut *self.0.seen.borrow_mut())
    }
}

impl Drop for Webcam {
    fn drop(&mut self) {
        self.0.done.set(true);
        if let Some(stop) = self.0.stop.take() {
            let _ = stop.call0(&JsValue::NULL);
        }
    }
}

async fn run(inside: Weak<Inside>) {
    let to = inside.clone();
    let seen = Closure::<dyn FnMut(JsValue)>::new(move |told: JsValue| {
        if let (Some(i), Some(s)) = (to.upgrade(), read(&told)) {
            i.seen.borrow_mut().push(s);
        }
    });
    let to = inside.clone();
    let lost = Closure::<dyn FnMut(JsValue)>::new(move |_: JsValue| {
        if let Some(i) = to.upgrade() {
            i.stop.take();
            *i.state.borrow_mut() = State::Shut("The webcam stopped".to_owned());
        }
    });
    let opened = open_eye(&seen, &lost).await;
    // JavaScript holds these for as long as the page lasts: a late word from
    // a webcam being shut must find them there.
    seen.forget();
    lost.forget();
    let stop = opened.map(|s| s.dyn_into::<Function>().ok());
    match (inside.upgrade().filter(|i| !i.done.get()), stop) {
        (Some(i), Ok(stop)) => {
            *i.stop.borrow_mut() = stop;
            *i.state.borrow_mut() = State::Open;
        }
        (Some(i), Err(e)) => *i.state.borrow_mut() = State::Shut(why(&e)),
        // Given up on while it opened.
        (None, Ok(Some(stop))) => {
            let _ = stop.call0(&JsValue::NULL);
        }
        (None, _) => {}
    }
}
