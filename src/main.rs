#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Mutex;

mod tokenizer;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::{AppHandle, Manager, State};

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
}

#[derive(Serialize, Deserialize, Default)]
struct Settings {
    theme: Option<String>,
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
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_title(&doc_title(app, dirty));
    }
}

fn eval_reset_editor(app: &AppHandle, text: &str) {
    if let Some(win) = app.get_webview_window("main") {
        let lit = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into());
        let _ = win.eval(&format!(
            "window.webModules.core.resetEditor({{ text: {lit}, documentChanged: true }})"
        ));
    }
}

fn eval_set_theme(app: &AppHandle, name: &str) {
    if let Some(win) = app.get_webview_window("main") {
        let lit = serde_json::to_string(name).unwrap_or_else(|_| "\"github-light\"".into());
        let _ = win.eval(&format!("window.webModules.config.setTheme({{ name: {lit} }})"));
    }
}

fn new_file(app: &AppHandle) {
    let state: State<DocState> = app.state();
    *state.path.lock().unwrap() = None;
    eval_reset_editor(app, "");
    set_title(app, false);
}

fn open_file(app: &AppHandle) {
    let picked = rfd::FileDialog::new()
        .add_filter("Markdown", &["md", "markdown", "mdown", "txt"])
        .add_filter("All files", &["*"])
        .pick_file();
    if let Some(path) = picked {
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let state: State<DocState> = app.state();
                *state.path.lock().unwrap() = Some(path);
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

fn apply_theme(app: &AppHandle, name: &str) {
    eval_set_theme(app, name);
    let mut settings = load_settings();
    settings.theme = Some(name.to_string());
    save_settings(&settings);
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
        "exit" => app.exit(0),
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
            if let Some(theme) = load_settings().theme.as_deref() {
                eval_set_theme(&app, theme);
            }
            let cli = std::env::args().nth(1).map(PathBuf::from);
            if let Some(path) = cli.filter(|p| p.is_file()) {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    let state: State<DocState> = app.state();
                    *state.path.lock().unwrap() = Some(path);
                    eval_reset_editor(&app, &text);
                }
            }
            set_title(&app, false);
        }
        ("core", "notifyViewDidUpdate") => {
            if let Ok(params) = serde_json::from_str::<Value>(&message.parameters) {
                if let Some(dirty) = params.get("isDirty").and_then(Value::as_bool) {
                    set_title(&app, dirty);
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

            tauri::WebviewWindowBuilder::new(
                handle,
                "main",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .title("Untitled — MarkEdit")
            .inner_size(1080.0, 760.0)
            .initialization_script(BRIDGE_SHIM)
            .initialization_script(FIND_BAR_JS)
            .build()?;

            Ok(())
        })
        .on_menu_event(|app, event| handle_action(app, event.id().as_ref()))
        .run(tauri::generate_context!())
        .expect("error while running MarkEdit");
}
