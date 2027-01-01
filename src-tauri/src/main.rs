#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use dingdong_core::app::{Action, App};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

/// Every edit and control in the UI goes through here.
#[tauri::command(async)]
fn dispatch(app: State<'_, App>, action: Action) -> Result<(), String> {
    app.dispatch(action).map_err(|e| e.text(app.language()))
}

/// Ask where to save, then export. Returns the file name, or nothing when the user cancels.
#[tauri::command(async)]
fn export(handle: AppHandle, app: State<'_, App>) -> Result<Option<String>, String> {
    let language = app.language();
    let title = app.current_title().unwrap_or_default().replace(['/', ':'], "-");
    let dialog = handle
        .dialog()
        .file()
        .set_title(language.pick("Export audio", "Xuất âm thanh"))
        .set_file_name(format!("{title}.m4a"));
    let picked = dialog.add_filter("M4A", &["m4a"]).add_filter("WAV", &["wav"]).blocking_save_file();
    let Some(file) = picked else { return Ok(None) };
    let path = file.into_path().map_err(|e| e.to_string())?;
    app.export(&path).map_err(|e| e.text(language))?;
    Ok(path.file_name().map(|n| n.to_string_lossy().into_owned()))
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|tauri| {
            let handle = tauri.handle().clone();
            let emit = Arc::new(move |event| {
                if let Err(e) = handle.emit("app", event) {
                    eprintln!("emit failed: {e}");
                }
            });
            let paths = tauri.path();
            tauri.manage(App::open(&paths.app_data_dir()?, &paths.app_cache_dir()?, emit)?);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![dispatch, export])
        .run(tauri::generate_context!())
        .expect("DingDong could not start");
}
