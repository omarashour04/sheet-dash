//! Pictures of the window, taken through WebView2's own developer protocol. Nothing leaves this PC.

use serde_json::{json, Value};
use std::sync::mpsc;
use std::time::Duration;
use tauri::WebviewWindow;
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use windows_core::HSTRING;

/// Runs one protocol method and waits for its answer. Not to be called on the window's own thread.
fn call(window: &WebviewWindow, method: &str, params: Value) -> Result<Value, String> {
    let (send, receive) = mpsc::channel::<Result<String, String>>();
    let method = HSTRING::from(method);
    let params = HSTRING::from(params.to_string());
    window
        .with_webview(move |webview| {
            let answered = send.clone();
            let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, answer| {
                let _ = answered.send(result.map(|()| answer).map_err(|e| e.to_string()));
                Ok(())
            }));
            // SAFETY: with_webview runs this on the thread that owns the webview.
            let started = unsafe { webview.controller().CoreWebView2().and_then(|core| core.CallDevToolsProtocolMethod(&method, &params, &handler)) };
            if let Err(e) = started {
                let _ = send.send(Err(e.to_string()));
            }
        })
        .map_err(|e| e.to_string())?;
    let answer = receive.recv_timeout(Duration::from_secs(60)).map_err(|e| e.to_string())??;
    serde_json::from_str(&answer).map_err(|e| e.to_string())
}

/// Lays the page out at a size and sharpness of our choosing, or with none goes back to the window's.
pub fn emulate(window: &WebviewWindow, size: Option<(u32, u32, f64)>) -> Result<(), String> {
    match size {
        Some((width, height, scale)) => call(
            window,
            "Emulation.setDeviceMetricsOverride",
            json!({ "width": width, "height": height.clamp(200, 12_000), "deviceScaleFactor": scale.clamp(1.0, 3.0), "mobile": false }),
        ),
        None => call(window, "Emulation.clearDeviceMetricsOverride", json!({})),
    }
    .map(drop)
}

/// One part of the page as a PNG or JPEG. The numbers are in CSS pixels.
pub fn picture(window: &WebviewWindow, [x, y, width, height]: [f64; 4], jpeg: bool) -> Result<Vec<u8>, String> {
    use base64::Engine;
    let mut params = json!({
        "format": if jpeg { "jpeg" } else { "png" },
        "clip": { "x": x, "y": y, "width": width, "height": height, "scale": 1 },
        "captureBeyondViewport": true,
    });
    if jpeg {
        params["quality"] = json!(92);
    }
    let answer = call(window, "Page.captureScreenshot", params)?;
    let data = answer["data"].as_str().ok_or("no picture came back")?;
    base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| e.to_string())
}

/// The size in pixels written in a PNG.
pub fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    let number = |at: usize| Some(u32::from_be_bytes(png.get(at..at + 4)?.try_into().ok()?));
    Some((number(16)?, number(20)?))
}
