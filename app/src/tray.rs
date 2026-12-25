//! Recorder process: tray icon, hotkeys, capture/encode, IPC server.

use std::process::{Child, Command};
use std::sync::{Arc, Mutex};

use outburst_recorder::lang::tr;
use outburst_recorder::{Recorder, Settings};
use serde_json::json;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent};

use crate::ipc::{self, Request};
use crate::system;

struct State {
    recorder: Arc<Recorder>,
    ui: Mutex<Option<Child>>,
    popout: Mutex<Option<Child>>,
    /// The UI polls this; the window may already be open.
    requested: Mutex<Option<&'static str>>,
}

/// Toggle the small tray popout, anchored at the tray icon (physical px).
fn toggle_popout(handle: &AppHandle, x: f64, y: f64) {
    let state = handle.state::<State>();
    let mut popout = state.popout.lock().unwrap();
    if let Some(mut child) = popout.take() {
        if matches!(child.try_wait(), Ok(None)) {
            // Clicking the icon while it's open closes it, like Windows flyouts.
            let _ = child.kill();
            return;
        }
    }
    // The click gave us foreground rights; let the popout take focus so it
    // can close itself when focus leaves.
    system::allow_foreground();
    let args = ["--popout".to_string(), format!("{}", x.round() as i64), format!("{}", y.round() as i64)];
    match std::env::current_exe().and_then(|exe| Command::new(exe).args(&args).spawn()) {
        Ok(child) => *popout = Some(child),
        Err(e) => log::error!("failed to start popout: {e}"),
    }
}

/// Show the UI process, starting it if needed.
pub fn open_ui(handle: &AppHandle) {
    let state = handle.state::<State>();
    let mut ui = state.ui.lock().unwrap();
    if let Some(child) = ui.as_mut() {
        if matches!(child.try_wait(), Ok(None)) {
            system::focus_process_window(child.id());
            return;
        }
    }
    match std::env::current_exe().and_then(|exe| Command::new(exe).arg("--ui").spawn()) {
        Ok(child) => *ui = Some(child),
        Err(e) => log::error!("failed to start UI: {e}"),
    }
}

/// A small card in the corner, in its own short-lived process. It closes by
/// itself.
pub fn offer_review(clips: usize) {
    if let Err(e) = std::env::current_exe().and_then(|exe| Command::new(exe).args(["--review", &clips.to_string()]).spawn()) {
        log::error!("failed to start the review card: {e}");
    }
}

fn menu(handle: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let s = handle.state::<State>().recorder.settings();
    let save = MenuItem::with_id(handle, "save", format!("{} ({})", tr("Save clip", "儲存片段"), s.hotkey), s.enabled, None::<&str>)?;
    let toggle = MenuItem::with_id(handle, "toggle", if s.enabled { tr("Pause recording", "暫停錄影") } else { tr("Resume recording", "繼續錄影") }, true, None::<&str>)?;
    let open = MenuItem::with_id(handle, "open", tr("Open Outburst", "開啟 Outburst"), true, None::<&str>)?;
    let folder = MenuItem::with_id(handle, "folder", tr("Open clips folder", "開啟片段資料夾"), true, None::<&str>)?;
    let report = MenuItem::with_id(handle, "report", tr("Report a problem…", "回報問題…"), true, None::<&str>)?;
    let quit = MenuItem::with_id(handle, "quit", tr("Quit Outburst", "結束 Outburst"), true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(handle)?;
    let sep2 = PredefinedMenuItem::separator(handle)?;
    let menu = Menu::with_items(handle, &[&open, &sep, &save, &toggle, &folder, &sep2, &report, &quit])?;
    Ok(menu)
}

fn refresh(handle: &AppHandle) {
    let h = handle.clone();
    // Tray APIs must run on the main thread.
    let _ = handle.run_on_main_thread(move || {
        if let Some(tray) = h.tray_by_id("tray") {
            if let Ok(m) = menu(&h) {
                let _ = tray.set_menu(Some(m));
            }
            let st = h.state::<State>().recorder.status();
            let tip = if st.recording {
                format!("Outburst — {} {}p{}", tr("recording", "錄影中"), st.height, st.fps)
            } else if st.error.is_some() {
                tr("Outburst — not recording (open for details)", "Outburst — 未在錄影（開啟以查看詳情）").into()
            } else {
                tr("Outburst — paused", "Outburst — 已暫停").into()
            };
            let _ = tray.set_tooltip(Some(tip));
        }
    });
}

fn handle_ipc(handle: &AppHandle, req: Request) -> anyhow::Result<serde_json::Value> {
    let rec = handle.state::<State>().recorder.clone();
    Ok(match req {
        Request::Status => {
            let mut st = serde_json::to_value(rec.status())?;
            // A game can turn this on while the window is open.
            st["voice_enabled"] = json!(rec.settings().voice_enabled);
            st
        }
        Request::Settings => serde_json::to_value(rec.settings())?,
        Request::SetSettings { mut settings } => {
            // The window's copy can be older than the game that changed this.
            settings.auto_on = rec.settings().auto_on;
            if rec.settings().start_with_windows != settings.start_with_windows {
                system::set_autostart(settings.start_with_windows)?;
            }
            crate::events::prepare(&rec.settings(), &settings)?;
            rec.apply_settings(settings)?;
            crate::events::start(&rec);
            crate::voice::apply(&rec);
            refresh(handle);
            json!(null)
        }
        Request::SaveClip => serde_json::to_value(rec.save_clip()?)?,
        Request::SetEnabled { enabled } => {
            rec.set_enabled(enabled)?;
            refresh(handle);
            json!(null)
        }
        Request::TakeRequest => json!(handle.state::<State>().requested.lock().unwrap().take()),
        Request::VoiceStatus => crate::voice::status(&rec),
        Request::RateClip { clip, sign } => {
            crate::learn::rate(&clip, sign);
            json!(null)
        }
        Request::Reviewed { clips } => {
            crate::moments::reviewed(&clips);
            json!(null)
        }
        Request::ClipRenamed { from, to } => {
            crate::voice::renamed(&from, &to);
            json!(null)
        }
        Request::ForgetRatings => {
            crate::learn::forget();
            json!(null)
        }
        Request::OpenUi | Request::OpenReview => {
            if matches!(req, Request::OpenReview) {
                *handle.state::<State>().requested.lock().unwrap() = Some("review");
            }
            let h = handle.clone();
            handle.run_on_main_thread(move || open_ui(&h))?;
            json!(null)
        }
    })
}

pub fn run(autostarted: bool) {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|handle, _args, _cwd| open_ui(handle)))
        .setup(move |app| {
            let handle = app.handle().clone();
            let mut settings = Settings::load();
            // It ended during a game last time.
            if let Some(before) = crate::games::ended(&settings) {
                let _ = before.save();
                settings = before;
            }
            let _ = std::fs::create_dir_all(&settings.output_dir);
            if settings.start_with_windows {
                let _ = system::set_autostart(true);
            }
            let recorder = Recorder::new(settings, |clip, by_hand| {
                if by_hand {
                    crate::voice::saved_by_hand(clip);
                    crate::moments::saved(clip, "", false, None, crate::moments::BY_HAND);
                }
                crate::moments::watch_game();
                let (clip, limit) = (clip.to_path_buf(), Settings::load().storage_limit_gb);
                if let (true, Some(dir)) = (limit > 0, clip.parent().map(ToOwned::to_owned)) {
                    std::thread::spawn(move || crate::clips::enforce_limit(&dir, limit, &clip));
                }
            });
            app.manage(State { recorder: recorder.clone(), ui: Mutex::new(None), popout: Mutex::new(None), requested: Mutex::new(None) });

            TrayIconBuilder::with_id("tray")
                .icon(app.default_window_icon().cloned().unwrap())
                .tooltip("Outburst")
                .menu(&menu(&handle)?)
                .show_menu_on_left_click(false)
                .on_menu_event(|handle, ev| {
                    let rec = handle.state::<State>().recorder.clone();
                    match ev.id().as_ref() {
                        "save" => rec.save_clip_async(),
                        "toggle" => {
                            let on = !rec.settings().enabled;
                            let h = handle.clone();
                            // Starting capture takes a moment; keep the tray responsive.
                            std::thread::spawn(move || {
                                let _ = rec.set_enabled(on);
                                refresh(&h);
                            });
                        }
                        "open" => open_ui(handle),
                        "report" => system::open_with_default(std::path::Path::new(&format!("{}/issues/new/choose", system::REPO))),
                        "folder" => {
                            let dir = rec.settings().output_dir;
                            let _ = std::fs::create_dir_all(&dir);
                            system::open_with_default(&dir);
                        }
                        "quit" => {
                            let state = handle.state::<State>();
                            for slot in [&state.ui, &state.popout] {
                                if let Some(mut c) = slot.lock().unwrap().take() {
                                    let _ = c.kill();
                                }
                            }
                            rec.stop();
                            handle.exit(0);
                        }
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, ev| match ev {
                    TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, position, .. } => {
                        toggle_popout(tray.app_handle(), position.x, position.y);
                    }
                    TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => open_ui(tray.app_handle()),
                    _ => {}
                })
                .build(app)?;

            let h = handle.clone();
            ipc::serve(move |req| handle_ipc(&h, req));

            crate::events::start(&recorder);
            crate::voice::apply(&recorder);

            let (h, rec) = (handle.clone(), recorder.clone());
            crate::games::watch(recorder.clone(), move |settings| {
                if let Err(e) = rec.apply_settings(settings) {
                    log::error!("game: {e:#}");
                }
                crate::voice::apply(&rec);
                refresh(&h);
            });

            let h = handle.clone();
            std::thread::spawn(move || {
                recorder.start();
                refresh(&h);
            });

            if !autostarted {
                open_ui(&handle);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to build app");

    app.run(|_, event| {
        // No windows live in this process; only "Quit" ends it.
        if let RunEvent::ExitRequested { api, code: None, .. } = event {
            api.prevent_exit();
        }
    });
}
