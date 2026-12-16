/// Best-effort usage beacon to `/api/e`; failures are ignored, and builds off the web send nothing.
pub fn track(name: &'static str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window() {
        let body = format!(r#"{{"app":"cricket","name":"{name}"}}"#);
        let _ = window
            .navigator()
            .send_beacon_with_opt_str("/api/e", Some(&body));
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = name;
}
