use crate::commands;
use crate::state::AppState;
use crate::supervisor;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let name = app.package_info().name.clone();
    let open_label = format!("打开 {name}");
    let show = MenuItem::with_id(app, "show", open_label, true, None::<&str>)?;
    let dashboard = MenuItem::with_id(app, "dashboard", "打开完整看板", true, None::<&str>)?;
    let start_all_item = MenuItem::with_id(app, "start_all", "启动全部项目", true, None::<&str>)?;
    let stop_all_item = MenuItem::with_id(app, "stop_all", "停止全部项目", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &show,
            &dashboard,
            &PredefinedMenuItem::separator(app)?,
            &start_all_item,
            &stop_all_item,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    let icon = tauri::include_image!("icons/tray.png");

    TrayIconBuilder::with_id("main-tray")
        .icon_templated(icon)
        .tooltip(name)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main(app),
            "dashboard" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app.state::<AppState>();
                    let project = state.config.read().await.projects.first().cloned();
                    if let Some(project) = project {
                        if let Err(e) = commands::open_dashboard_for(&app, &project) {
                            eprintln!("agentdeck: {e}");
                        }
                    }
                });
            }
            "start_all" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app.state::<AppState>();
                    let projects = state.config.read().await.projects.clone();
                    for project in projects {
                        if !state.is_running(&project.id) {
                            if let Err(e) =
                                supervisor::start(app.clone(), &state, &project).await
                            {
                                eprintln!("agentdeck: start {}: {e}", project.name);
                            }
                        }
                    }
                });
            }
            "stop_all" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app.state::<AppState>();
                    let projects = state.config.read().await.projects.clone();
                    for project in projects {
                        let _ = supervisor::stop(&state, &project.id);
                    }
                });
            }
            "quit" => {
                stop_all(app);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

pub fn stop_all(app: &AppHandle) {
    let state = app.state::<AppState>();
    let ids: Vec<String> = state
        .procs
        .lock()
        .map(|procs| procs.keys().cloned().collect())
        .unwrap_or_default();
    for id in ids {
        let _ = supervisor::stop(&state, &id);
    }
}
