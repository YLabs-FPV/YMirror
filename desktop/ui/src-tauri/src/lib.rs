//! The Tauri front end for the YMirror sender: a tray icon and a small
//! window with display, Pi, encoder, bitrate, start/stop and the Pi's
//! status and notices, per `docs/DESKTOP_SENDER.md` §7. All the real work is
//! in the `ymirror_send` library; this crate only wires it to a GUI.
//!
//! Closing the window hides it; the tray icon and, if a stream is running,
//! the stream itself keep going. Quitting from the tray stops the sender
//! first so the capture/encoder child process doesn't leak.

mod sender_events;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::Deserialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

use sender_events::UiEvent;
use ymirror_send::{Encoder, RateControl, Settings};

/// A sender run in progress: `stop` ends it, `done` flips once its thread
/// has actually finished (so quitting can wait a bounded time for it).
struct Running {
    stop: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
}

#[derive(Default)]
struct AppState(Mutex<Option<Running>>);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartSettings {
    pi: String,
    display: u32,
    encoder: String,
    bitrate_mbps: f64,
    rate_control: String,
    fps: u16,
}

#[derive(serde::Serialize)]
struct EncoderStatus {
    name: &'static str,
    available: bool,
}

#[tauri::command]
fn list_encoders() -> Vec<EncoderStatus> {
    ymirror_send::encoders()
        .into_iter()
        .map(|(name, available)| EncoderStatus { name, available })
        .collect()
}

#[tauri::command]
fn is_sending(state: State<AppState>) -> bool {
    state.0.lock().unwrap().is_some()
}

#[tauri::command]
fn start_sending(
    app: AppHandle,
    state: State<AppState>,
    settings: StartSettings,
) -> Result<(), String> {
    let mut guard = state.0.lock().unwrap();
    if guard.is_some() {
        return Err("already sending".into());
    }

    let encoder = parse_encoder(&settings.encoder)?;
    let rate_control = parse_rate_control(&settings.rate_control)?;
    let run_settings = Settings {
        pi: settings.pi,
        name: host_name(),
        width: 1920,
        height: 1080,
        fps: settings.fps,
        bitrate_bps: (settings.bitrate_mbps * 1_000_000.0) as u32,
        rate_control,
        encoder,
        display: settings.display,
        play: None,
    };

    let stop = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    *guard = Some(Running {
        stop: Arc::clone(&stop),
        done: Arc::clone(&done),
    });
    drop(guard);

    let app_for_thread = app.clone();
    thread::spawn(move || {
        let (tx, rx) = mpsc::channel();
        let worker = thread::spawn(move || ymirror_send::run(run_settings, tx, stop));

        for event in rx {
            let _ = app_for_thread.emit("sender-event", UiEvent::from(&event));
        }

        if let Err(e) = worker.join().unwrap_or(Ok(())) {
            let _ = app_for_thread.emit(
                "sender-event",
                UiEvent::Notice {
                    level: sender_events::UiLevel::Fatal,
                    text: format!("{e:#}"),
                },
            );
        }

        done.store(true, Ordering::SeqCst);
        *app_for_thread.state::<AppState>().0.lock().unwrap() = None;
        let _ = app_for_thread.emit("sender-stopped", ());
    });

    Ok(())
}

#[tauri::command]
fn stop_sending(state: State<AppState>) -> Result<(), String> {
    match state.0.lock().unwrap().as_ref() {
        Some(running) => {
            running.stop.store(true, Ordering::SeqCst);
            Ok(())
        }
        None => Err("not sending".into()),
    }
}

fn parse_encoder(name: &str) -> Result<Encoder, String> {
    match name {
        "auto" => Ok(Encoder::Auto),
        "x264" => Ok(Encoder::X264),
        "nvenc" => Ok(Encoder::Nvenc),
        "qsv" => Ok(Encoder::Qsv),
        "videotoolbox" => Ok(Encoder::VideoToolbox),
        _ => Err(format!("unknown encoder '{name}'")),
    }
}

fn parse_rate_control(name: &str) -> Result<RateControl, String> {
    match name {
        "cbr" => Ok(RateControl::Cbr),
        "vbr" => Ok(RateControl::Vbr),
        _ => Err(format!("unknown rate control '{name}'")),
    }
}

fn host_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "ymirror-send".into())
}

/// Stops a run (if any) and waits up to a couple of seconds for its thread
/// to finish — long enough for the ffmpeg child to be killed on drop —
/// before the caller exits the app.
fn stop_and_wait_then(app: &AppHandle) {
    let running = app.state::<AppState>().0.lock().unwrap().take();
    match running {
        Some(running) => {
            running.stop.store(true, Ordering::SeqCst);
            let app = app.clone();
            thread::spawn(move || {
                let deadline = Duration::from_secs(3);
                let step = Duration::from_millis(50);
                let mut waited = Duration::ZERO;
                while !running.done.load(Ordering::SeqCst) && waited < deadline {
                    thread::sleep(step);
                    waited += step;
                }
                app.exit(0);
            });
        }
        None => app.exit(0),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            list_encoders,
            is_sending,
            start_sending,
            stop_sending
        ])
        .setup(|app| {
            let show = MenuItem::with_id(app, "show", "Show YMirror", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;

            TrayIconBuilder::new()
                .icon(app.default_window_icon().cloned().unwrap())
                .menu(&menu)
                .tooltip("YMirror")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                    "quit" => stop_and_wait_then(app),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let tauri::tray::TrayIconEvent::Click {
                        button: tauri::tray::MouseButton::Left,
                        button_state: tauri::tray::MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // Leave the tray icon (and any running stream) up; the
                // window is just hidden, not destroyed.
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
