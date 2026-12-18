//! The iPhone app around the page, if there is one. It listens for single
//! lines of text; `ios/LightCricket/Bridge.swift` reads them.

use js_sys::{Function, Reflect};
use wasm_bindgen::{JsCast, JsValue};

fn handler() -> Option<JsValue> {
    let mut at: JsValue = web_sys::window()?.into();
    for key in ["webkit", "messageHandlers", "cricket"] {
        at = Reflect::get(&at, &key.into()).ok()?;
        if at.is_undefined() {
            return None;
        }
    }
    Some(at)
}

pub fn present() -> bool {
    handler().is_some()
}

/// Tells the app `line`. In a browser there is nobody to tell.
pub fn tell(line: &str) {
    let Some(to) = handler() else { return };
    if let Some(post) = Reflect::get(&to, &"postMessage".into())
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
    {
        let _ = post.call1(&to, &line.into());
    }
}
