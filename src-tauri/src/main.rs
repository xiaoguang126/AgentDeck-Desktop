#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod config;
mod dingtalk;
mod issues;
mod project_template;
mod relay;
mod engine_api;
mod state;
mod supervisor;
mod tray;
mod workflow_edit;
mod workflow_meta;

use state::AppState;
use tauri::{Emitter, Manager};
use tauri_plugin_autostart::ManagerExt as AutostartExt;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            let cfg = config::load();
            let state = AppState::new(cfg.clone());
            app.manage(state.clone());

            use tauri_plugin_notification::NotificationExt;
            let _ = app.notification().request_permission();

            tray::create(app.handle())?;

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = relay::start(handle).await {
                    eprintln!("agentdeck: 本地通知转发启动失败: {e}");
                }
            });

            if cfg.autostart {
                let _ = app.autolaunch().enable();
            }

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                let projects = state.config.read().await.projects.clone();
                for project in projects.into_iter().filter(|p| p.auto_start) {
                    if let Err(e) = supervisor::start(handle.clone(), &state, &project).await {
                        eprintln!("agentdeck: 自动启动 {} 失败: {e}", project.name);
                        let _ = handle.emit(
                            "startup-error",
                            serde_json::json!({
                                "project_id": project.id,
                                "message": format!("{}：{e}", project.name),
                            }),
                        );
                    }
                }
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::detect_engine,
            commands::add_project,
            commands::create_project,
            commands::preview_project,
            commands::list_models,
            commands::read_workspace_root,
            commands::read_project_model,
            commands::read_workflow_settings,
            commands::write_workflow_settings,
            commands::write_project_model,
            commands::update_project,
            commands::remove_project,
            commands::start_project,
            commands::stop_project,
            commands::restart_project,
            commands::get_status,
            commands::get_state,
            commands::get_runs,
            commands::get_logs,
            commands::open_dashboard,
            commands::open_url,
            commands::open_in_opencode,
            commands::test_dingtalk,
            commands::relay_info,
            commands::set_autostart,
            commands::draft_issue,
            commands::create_issue,
            commands::project_states,
            commands::set_issue_state,
            commands::issue_states,
            commands::workspace_changes,
            commands::commit_and_push,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                tray::stop_all(app);
            }
        });
}
