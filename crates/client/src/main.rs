//! The web shell: the page, the keys, the frame loop, and the speakers.

#[cfg(target_arch = "wasm32")]
mod link;
#[cfg(target_arch = "wasm32")]
mod watch;
#[cfg(target_arch = "wasm32")]
mod web;

fn main() {
    #[cfg(target_arch = "wasm32")]
    web::start();
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("lightcricket runs in the browser: `just serve`, then open http://127.0.0.1:8080");
}
