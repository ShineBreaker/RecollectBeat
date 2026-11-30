//! Synchronized renderer diagnostics and wgpu error callbacks.

use std::sync::{Arc, Mutex};

use wasm_bindgen::JsValue;

#[derive(Clone)]
pub(super) struct DiagnosticsHandle {
    state: Arc<Mutex<Diagnostics>>,
}

#[derive(Debug, Default)]
struct Diagnostics {
    render_errors: u32,
    last_surface_error: Option<String>,
    uncaptured_errors: u32,
    last_uncaptured_error: Option<String>,
    device_lost: bool,
    device_lost_message: Option<String>,
}

impl DiagnosticsHandle {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let state = Arc::new(Mutex::new(Diagnostics::default()));

        let uncaptured_state = Arc::clone(&state);
        device.on_uncaptured_error(Arc::new(move |error| {
            if let Ok(mut diagnostics) = uncaptured_state.lock() {
                diagnostics.uncaptured_errors = diagnostics.uncaptured_errors.saturating_add(1);
                diagnostics.last_uncaptured_error = Some(error.to_string());
            }
            web_sys::console::error_1(&JsValue::from_str(&format!(
                "wgpu uncaptured error: {error}"
            )));
        }));

        let lost_state = Arc::clone(&state);
        device.set_device_lost_callback(move |reason, message| {
            if let Ok(mut diagnostics) = lost_state.lock() {
                diagnostics.device_lost = true;
                diagnostics.device_lost_message = Some(format!("{reason:?}: {message}"));
            }
            web_sys::console::error_1(&JsValue::from_str(&format!(
                "wgpu device lost ({reason:?}): {message}"
            )));
        });

        Self { state }
    }

    pub(super) fn record_surface_error(&self, message: &str) {
        let mut should_log = false;
        if let Ok(mut diagnostics) = self.state.lock() {
            should_log = diagnostics.last_surface_error.as_deref() != Some(message);
            diagnostics.render_errors = diagnostics.render_errors.saturating_add(1);
            diagnostics.last_surface_error = Some(message.to_owned());
        }
        if should_log {
            web_sys::console::warn_1(&JsValue::from_str(&format!("wgpu surface: {message}")));
        }
    }

    pub(super) fn json(&self) -> String {
        let Ok(diagnostics) = self.state.lock() else {
            return serde_json::json!({"error": "diagnostics lock poisoned"}).to_string();
        };
        serde_json::json!({
            "render_errors": diagnostics.render_errors,
            "last_surface_error": diagnostics.last_surface_error,
            "uncaptured_errors": diagnostics.uncaptured_errors,
            "last_uncaptured_error": diagnostics.last_uncaptured_error,
            "device_lost": diagnostics.device_lost,
            "device_lost_message": diagnostics.device_lost_message,
        })
        .to_string()
    }
}
