/// Best-effort usage beacon to `/api/e`; failures are ignored. Builds off the web and the iPhone
/// app send nothing: the App Store listing says the app collects no data.
pub fn track(name: &'static str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window().filter(|_| !crate::native::present()) {
        let body = format!(r#"{{"app":"cricket","name":"{name}"}}"#);
        let _ = window
            .navigator()
            .send_beacon_with_opt_str("/api/e", Some(&body));
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = name;
}
