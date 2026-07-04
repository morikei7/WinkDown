#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod tokenizer;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::{
    AppHandle, DragDropEvent, Manager, PhysicalPosition, PhysicalSize, State, Theme, WindowEvent,
};

// CoreEditor detects "native mode" by the presence of window.webkit.messageHandlers
// (see CoreEditor/src/common/utils.ts), so this shim both enables release mode and
// routes every bridge call through Tauri's invoke, which returns a Promise just like
// WKScriptMessageHandlerWithReply does on macOS.
const BRIDGE_SHIM: &str = r#"
window.webkit = {
  messageHandlers: {
    bridge: {
      postMessage: (message) => window.__TAURI_INTERNALS__.invoke('bridge', { message })
    }
  }
};
"#;

const FIND_BAR_JS: &str = include_str!("findbar.js");

const THEMES: &[(&str, &str)] = &[
    ("system", "System (自動)"),
    ("github-light", "GitHub Light"),
    ("github-dark", "GitHub Dark"),
    ("xcode-light", "Xcode Light"),
    ("xcode-dark", "Xcode Dark"),
    ("dracula", "Dracula"),
    ("cobalt", "Cobalt"),
    ("solarized-light", "Solarized Light"),
    ("solarized-dark", "Solarized Dark"),
    ("rose-pine-dawn", "Rosé Pine Dawn"),
    ("rose-pine", "Rosé Pine"),
];

#[derive(Default)]
struct DocState {
    path: Mutex<Option<PathBuf>>,
    dirty: Mutex<bool>,
}

#[derive(Serialize, Deserialize, Default)]
struct Settings {
    theme: Option<String>,
    window_size: Option<(u32, u32)>,
    window_position: Option<(i32, i32)>,
}

fn settings_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("markedit-win").join("settings.json"))
}

fn load_settings() -> Settings {
    settings_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_settings(settings: &Settings) {
    if let Some(path) = settings_path() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(settings) {
            let _ = std::fs::write(path, text);
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BridgeMessage {
    module_name: String,
    method_name: String,
    parameters: String,
}

fn doc_title(app: &AppHandle, dirty: bool) -> String {
    let state: State<DocState> = app.state();
    let name = state
        .path
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "Untitled".into());
    format!("{}{} — MarkEdit", if dirty { "● " } else { "" }, name)
}

fn set_title(app: &AppHandle, dirty: bool) {
    let state: State<DocState> = app.state();
    *state.dirty.lock().unwrap() = dirty;
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_title(&doc_title(app, dirty));
    }
}

fn is_dirty(app: &AppHandle) -> bool {
    let state: State<DocState> = app.state();
    let dirty = *state.dirty.lock().unwrap();
    dirty
}

/// Returns true when it is safe to discard the current document.
fn confirm_discard(app: &AppHandle) -> bool {
    if !is_dirty(app) {
        return true;
    }
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title("MarkEdit")
        .set_description("未保存の変更があります。破棄して続行しますか?")
        .set_buttons(rfd::MessageButtons::OkCancel)
        .show()
        == rfd::MessageDialogResult::Ok
}

fn eval_reset_editor(app: &AppHandle, text: &str) {
    if let Some(win) = app.get_webview_window("main") {
        let lit = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into());
        let _ = win.eval(&format!(
            "window.webModules.core.resetEditor({{ text: {lit}, documentChanged: true }})"
        ));
    }
}

/// Maps the "system" pseudo theme to a concrete editor theme via the OS setting.
fn resolve_theme(app: &AppHandle, name: &str) -> String {
    if name != "system" {
        return name.to_string();
    }
    let dark = app
        .get_webview_window("main")
        .and_then(|w| w.theme().ok())
        .map(|t| t == Theme::Dark)
        .unwrap_or(false);
    if dark { "github-dark" } else { "github-light" }.to_string()
}

fn eval_set_theme(app: &AppHandle, name: &str) {
    let resolved = resolve_theme(app, name);
    if let Some(win) = app.get_webview_window("main") {
        let lit = serde_json::to_string(&resolved).unwrap_or_else(|_| "\"github-light\"".into());
        let _ = win.eval(&format!("window.webModules.config.setTheme({{ name: {lit} }})"));
    }
}

fn apply_theme(app: &AppHandle, name: &str) {
    eval_set_theme(app, name);
    let mut settings = load_settings();
    settings.theme = Some(name.to_string());
    save_settings(&settings);
}

fn new_file(app: &AppHandle) {
    if !confirm_discard(app) {
        return;
    }
    let state: State<DocState> = app.state();
    *state.path.lock().unwrap() = None;
    eval_reset_editor(app, "");
    set_title(app, false);
}

fn open_path(app: &AppHandle, path: &Path) {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let state: State<DocState> = app.state();
            *state.path.lock().unwrap() = Some(path.to_path_buf());
            eval_reset_editor(app, &text);
            set_title(app, false);
        }
        Err(err) => {
            let _ = rfd::MessageDialog::new()
                .set_title("MarkEdit")
                .set_description(format!("Failed to open file: {err}"))
                .show();
        }
    }
}

fn open_file(app: &AppHandle) {
    if !confirm_discard(app) {
        return;
    }
    let picked = rfd::FileDialog::new()
        .add_filter("Markdown", &["md", "markdown", "mdown", "txt"])
        .add_filter("All files", &["*"])
        .pick_file();
    if let Some(path) = picked {
        open_path(app, &path);
    }
}

// Save has to pull the current text out of the editor first, so it round-trips
// through the webview: eval -> getEditorText() -> invoke save_text.
fn request_save(app: &AppHandle, force_dialog: bool) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.eval(&format!(
            "window.__TAURI_INTERNALS__.invoke('save_text', {{ text: window.webModules.core.getEditorText(), forceDialog: {force_dialog} }})"
        ));
    }
}

fn handle_action(app: &AppHandle, id: &str) {
    match id {
        "new" => new_file(app),
        "open" => open_file(app),
        "save" => request_save(app, false),
        "save_as" => request_save(app, true),
        "find" => {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.eval("window.__mewFind && window.__mewFind.show()");
            }
        }
        // Close the window instead of exiting directly so the unsaved-changes
        // guard in CloseRequested runs.
        "exit" => {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.close();
            }
        }
        other => {
            if let Some(theme) = other.strip_prefix("theme:") {
                apply_theme(app, theme);
            }
        }
    }
}

#[tauri::command]
fn menu_action(app: AppHandle, id: String) {
    handle_action(&app, &id);
}

#[tauri::command]
fn save_text(app: AppHandle, state: State<DocState>, text: String, force_dialog: Option<bool>) -> Result<(), String> {
    let existing = if force_dialog.unwrap_or(false) {
        None
    } else {
        state.path.lock().unwrap().clone()
    };
    let path = match existing {
        Some(p) => p,
        None => match rfd::FileDialog::new()
            .add_filter("Markdown", &["md"])
            .set_file_name("Untitled.md")
            .save_file()
        {
            Some(p) => p,
            None => return Ok(()),
        },
    };
    std::fs::write(&path, text.as_bytes()).map_err(|e| e.to_string())?;
    *state.path.lock().unwrap() = Some(path);
    set_title(&app, false);
    Ok(())
}

#[tauri::command]
fn bridge(app: AppHandle, message: BridgeMessage) -> Value {
    match (message.module_name.as_str(), message.method_name.as_str()) {
        ("core", "notifyWindowDidLoad") => {
            let theme = load_settings().theme.unwrap_or_else(|| "system".into());
            eval_set_theme(&app, &theme);
            let cli = std::env::args().nth(1).map(PathBuf::from);
            if let Some(path) = cli.filter(|p| p.is_file()) {
                open_path(&app, &path);
            } else {
                set_title(&app, false);
            }
        }
        ("core", "notifyViewDidUpdate") => {
            if let Ok(params) = serde_json::from_str::<Value>(&message.parameters) {
                if let Some(dirty) = params.get("isDirty").and_then(Value::as_bool) {
                    set_title(&app, dirty);
                }
            }
        }
        ("core", "notifyLinkClicked") => {
            if let Ok(params) = serde_json::from_str::<Value>(&message.parameters) {
                if let Some(link) = params.get("link").and_then(Value::as_str) {
                    if link.starts_with("https://") || link.starts_with("http://") || link.starts_with("mailto:") {
                        let _ = open::that_detached(link);
                    }
                }
            }
        }
        ("tokenizer", method) => {
            let params: Value = serde_json::from_str(&message.parameters).unwrap_or(Value::Null);
            let anchor = &params["anchor"];
            let text = anchor["text"].as_str().unwrap_or("");
            let pos = anchor["pos"].as_u64().unwrap_or(0) as usize;
            let offset = anchor["offset"].as_i64().unwrap_or(0);
            return match method {
                "tokenize" => {
                    let (from, to) = tokenizer::tokenize(text, pos);
                    json!({ "from": from, "to": to })
                }
                "moveWordBackward" => json!(tokenizer::move_word_backward(text, pos, offset)),
                "moveWordForward" => json!(tokenizer::move_word_forward(text, pos, offset)),
                _ => json!(null),
            };
        }
        // Everything else (completion, preview, foundationModels, translation, ...)
        // is acknowledged with null for now; macOS-only services get stubs, the rest
        // get real implementations as the port progresses.
        _ => {}
    }
    json!(null)
}

fn main() {
    tauri::Builder::default()
        .manage(DocState::default())
        .invoke_handler(tauri::generate_handler![bridge, save_text, menu_action])
        .setup(|app| {
            let handle = app.handle();

            let file_menu = SubmenuBuilder::new(handle, "File")
                .item(
                    &MenuItemBuilder::with_id("new", "New")
                        .accelerator("CmdOrCtrl+N")
                        .build(handle)?,
                )
                .item(
                    &MenuItemBuilder::with_id("open", "Open…")
                        .accelerator("CmdOrCtrl+O")
                        .build(handle)?,
                )
                .separator()
                .item(
                    &MenuItemBuilder::with_id("save", "Save")
                        .accelerator("CmdOrCtrl+S")
                        .build(handle)?,
                )
                .item(
                    &MenuItemBuilder::with_id("save_as", "Save As…")
                        .accelerator("CmdOrCtrl+Shift+S")
                        .build(handle)?,
                )
                .separator()
                .item(&MenuItemBuilder::with_id("exit", "Exit").build(handle)?)
                .build()?;

            let edit_menu = SubmenuBuilder::new(handle, "Edit")
                .item(
                    &MenuItemBuilder::with_id("find", "Find & Replace…")
                        .accelerator("CmdOrCtrl+F")
                        .build(handle)?,
                )
                .build()?;

            let mut theme_menu = SubmenuBuilder::new(handle, "Theme");
            for (id, label) in THEMES {
                theme_menu = theme_menu
                    .item(&MenuItemBuilder::with_id(format!("theme:{id}"), *label).build(handle)?);
            }
            let view_menu = SubmenuBuilder::new(handle, "View")
                .item(&theme_menu.build()?)
                .build()?;

            let menu = MenuBuilder::new(handle)
                .item(&file_menu)
                .item(&edit_menu)
                .item(&view_menu)
                .build()?;
            app.set_menu(menu)?;

            let window = tauri::WebviewWindowBuilder::new(
                handle,
                "main",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .title("Untitled — MarkEdit")
            .inner_size(1080.0, 760.0)
            .initialization_script(BRIDGE_SHIM)
            .initialization_script(FIND_BAR_JS)
            .build()?;

            // Restore the last window geometry (physical pixels).
            let settings = load_settings();
            if let Some((w, h)) = settings.window_size {
                let _ = window.set_size(PhysicalSize::new(w, h));
            }
            if let Some((x, y)) = settings.window_position {
                let _ = window.set_position(PhysicalPosition::new(x, y));
            }

            Ok(())
        })
        .on_menu_event(|app, event| handle_action(app, event.id().as_ref()))
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                let app = window.app_handle();
                if !confirm_discard(app) {
                    api.prevent_close();
                    return;
                }
                let mut settings = load_settings();
                if let Ok(size) = window.inner_size() {
                    settings.window_size = Some((size.width, size.height));
                }
                if let Ok(pos) = window.outer_position() {
                    settings.window_position = Some((pos.x, pos.y));
                }
                save_settings(&settings);
            }
            WindowEvent::ThemeChanged(_) => {
                let app = window.app_handle();
                if load_settings().theme.as_deref().unwrap_or("system") == "system" {
                    eval_set_theme(app, "system");
                }
            }
            WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
                let app = window.app_handle();
                if let Some(path) = paths.first() {
                    if path.is_file() && confirm_discard(app) {
                        open_path(app, path);
                    }
                }
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("error while running MarkEdit");
}
