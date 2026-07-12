#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod tokenizer;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::menu::{CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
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
const COMPLETION_BAR_JS: &str = include_str!("completionbar.js");
const WIN_KEYS_JS: &str = include_str!("winkeys.js");
const OUTLINE_JS: &str = include_str!("outline.js");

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
    // Words tokenized from the whole document, cached like the Swift
    // EditorModuleCompletion.cachedTokens (fullText only arrives sometimes).
    completion_words: Mutex<Vec<String>>,
}

#[derive(Serialize, Deserialize, Default)]
struct Settings {
    theme: Option<String>,
    window_size: Option<(u32, u32)>,
    window_position: Option<(i32, i32)>,
    font_size: Option<f64>,
    line_numbers: Option<bool>,
    line_wrapping: Option<bool>,
    typewriter_mode: Option<bool>,
    focus_mode: Option<bool>,
}

fn settings_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("winkdown").join("settings.json"))
}

fn load_settings() -> Settings {
    let read = |path: PathBuf| std::fs::read_to_string(path).ok();
    settings_path()
        .and_then(read)
        // Migrate from the pre-rename location transparently
        .or_else(|| {
            std::env::var_os("APPDATA")
                .map(|d| PathBuf::from(d).join("markedit-win").join("settings.json"))
                .and_then(read)
        })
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
    format!("{}{} — WinkDown", if dirty { "● " } else { "" }, name)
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
        .set_title("WinkDown")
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
                .set_title("WinkDown")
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

fn eval_on_main(app: &AppHandle, js: &str) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.eval(js);
    }
}

/// Applies persisted editor settings after the editor is ready.
fn apply_editor_settings(app: &AppHandle, settings: &Settings) {
    if let Some(size) = settings.font_size {
        eval_on_main(app, &format!("window.webModules.config.setFontSize({{ fontSize: {size} }})"));
    }
    if let Some(enabled) = settings.line_numbers {
        eval_on_main(app, &format!("window.webModules.config.setShowLineNumbers({{ enabled: {enabled} }})"));
    }
    if let Some(enabled) = settings.line_wrapping {
        eval_on_main(app, &format!("window.webModules.config.setLineWrapping({{ enabled: {enabled} }})"));
    }
    if let Some(enabled) = settings.typewriter_mode {
        eval_on_main(app, &format!("window.webModules.config.setTypewriterMode({{ enabled: {enabled} }})"));
    }
    if let Some(enabled) = settings.focus_mode {
        eval_on_main(app, &format!("window.webModules.config.setFocusMode({{ enabled: {enabled} }})"));
    }
}

fn update_font_size(app: &AppHandle, delta: Option<f64>) {
    let mut settings = load_settings();
    let size = match delta {
        Some(d) => (settings.font_size.unwrap_or(16.0) + d).clamp(9.0, 32.0),
        None => 16.0,
    };
    settings.font_size = Some(size);
    save_settings(&settings);
    eval_on_main(app, &format!("window.webModules.config.setFontSize({{ fontSize: {size} }})"));
}

/// Flips a persisted boolean editor option and applies it.
fn toggle_editor_option(
    app: &AppHandle,
    read: fn(&Settings) -> Option<bool>,
    write: fn(&mut Settings, bool),
    default: bool,
    js_setter: &str,
) {
    let mut settings = load_settings();
    let value = !read(&settings).unwrap_or(default);
    write(&mut settings, value);
    save_settings(&settings);
    eval_on_main(app, &format!("window.webModules.config.{js_setter}({{ enabled: {value} }})"));
}

/// Windows counterpart of requestCompletions: partial-word range + prefix via
/// the ICU tokenizer, candidates from document words (the macOS version adds
/// NSSpellChecker dictionary words on top; Windows is document-words only).
fn handle_request_completions(
    app: &AppHandle,
    text: &str,
    pos: usize,
    offset: usize,
    full_text: Option<&str>,
) {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let (from, to) = tokenizer::token_range_at(text, pos.saturating_sub(1))
        .unwrap_or((pos.min(utf16.len()), pos.min(utf16.len())));
    let prefix = String::from_utf16_lossy(&utf16[from..to]).trim().to_string();
    if prefix.is_empty() {
        eval_on_main(app, "window.__mewCompletion.cancel()");
        return;
    }

    let state: State<DocState> = app.state();
    if let Some(full) = full_text {
        *state.completion_words.lock().unwrap() = tokenizer::words(full);
    }

    let prefix_lower = prefix.to_lowercase();
    let cached = state.completion_words.lock().unwrap().clone();
    let mut seen = std::collections::HashSet::new();
    let mut candidates: Vec<String> = cached
        .into_iter()
        .chain(tokenizer::words(text))
        .filter(|w| w != &prefix && w.to_lowercase().starts_with(&prefix_lower))
        .filter(|w| seen.insert(w.clone()))
        .take(50)
        .collect();

    // Exact case-insensitive match goes first, like the mac implementation
    if let Some(index) = candidates.iter().position(|w| w.to_lowercase() == prefix_lower) {
        if index > 0 {
            let exact = candidates.remove(index);
            candidates.insert(0, exact);
        }
    }

    if candidates.is_empty() {
        eval_on_main(app, "window.__mewCompletion.cancel()");
        return;
    }
    let items = serde_json::to_string(&candidates).unwrap_or_else(|_| "[]".into());
    eval_on_main(
        app,
        &format!(
            "window.__mewCompletion.show({items}, {}, {})",
            offset + from,
            offset + to
        ),
    );
}

/// Shows a borderless always-on-top popover window rendering the given code
/// (mermaid / katex / table). Counterpart of the macOS Previewer popover.
fn show_preview(app: &AppHandle, code: &str, preview_type: &str, rect: &Value) {
    if !matches!(preview_type, "mermaid" | "katex" | "table") {
        return;
    }
    // Screen position: main window client origin + rect (CSS px) scaled to physical px.
    let mut position: Option<PhysicalPosition<i32>> = None;
    if let Some(main) = app.get_webview_window("main") {
        if let (Ok(origin), Ok(scale)) = (main.inner_position(), main.scale_factor()) {
            let x = rect["x"].as_f64().unwrap_or(0.0);
            let y = rect["y"].as_f64().unwrap_or(0.0);
            let height = rect["height"].as_f64().unwrap_or(0.0);
            position = Some(PhysicalPosition::new(
                origin.x + (x * scale) as i32,
                origin.y + ((y + height) * scale) as i32 + 8,
            ));
        }
    }

    let init = format!(
        "window.__PREVIEW_DATA__ = {};",
        json!({ "code": code })
    );
    let url = format!("preview/{preview_type}.html");
    // Unique label per popover: destroying a window and immediately reusing
    // its label races inside tauri, so we never reuse one.
    static PREVIEW_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let label = format!(
        "preview-{}",
        PREVIEW_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    for window in app.webview_windows().values() {
        if window.label().starts_with("preview") {
            let _ = window.destroy();
        }
    }
    let built = tauri::WebviewWindowBuilder::new(
        app,
        &label,
        tauri::WebviewUrl::App(url.into()),
    )
    .title("Preview")
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .inner_size(400.0, 180.0)
    .initialization_script(&init)
    .build();
    if let (Ok(win), Some(pos)) = (built, position) {
        let _ = win.set_position(pos);
        let _ = win.set_focus();
    }
}

#[tauri::command]
fn preview_resize(window: tauri::WebviewWindow, width: f64, height: f64) {
    if window.label().starts_with("preview") {
        let _ = window.set_size(tauri::LogicalSize::new(width, height));
    }
}

#[tauri::command]
fn preview_close(window: tauri::WebviewWindow) {
    if window.label().starts_with("preview") {
        let _ = window.close();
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
        "replace" => {
            eval_on_main(app, "window.__mewFind && window.__mewFind.showReplace()");
        }
        "complete" => {
            eval_on_main(app, "window.webModules.completion.startCompletion({ afterDelay: 0 })");
        }
        "zoom_in" => update_font_size(app, Some(1.0)),
        "zoom_out" => update_font_size(app, Some(-1.0)),
        "zoom_reset" => update_font_size(app, None),
        "toggle_line_numbers" => toggle_editor_option(
            app, |s| s.line_numbers, |s, v| s.line_numbers = Some(v), true, "setShowLineNumbers",
        ),
        "toggle_wrap" => toggle_editor_option(
            app, |s| s.line_wrapping, |s, v| s.line_wrapping = Some(v), true, "setLineWrapping",
        ),
        "toggle_typewriter" => toggle_editor_option(
            app, |s| s.typewriter_mode, |s, v| s.typewriter_mode = Some(v), false, "setTypewriterMode",
        ),
        "toggle_focus" => toggle_editor_option(
            app, |s| s.focus_mode, |s, v| s.focus_mode = Some(v), false, "setFocusMode",
        ),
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
            } else if let Some(command) = other.strip_prefix("fmt:") {
                let js = match command {
                    "bold" => "toggleBold()",
                    "italic" => "toggleItalic()",
                    "strikethrough" => "toggleStrikethrough()",
                    "h1" => "toggleHeading({ level: 1 })",
                    "h2" => "toggleHeading({ level: 2 })",
                    "h3" => "toggleHeading({ level: 3 })",
                    "bullet" => "toggleBullet()",
                    "numbering" => "toggleNumbering()",
                    "todo" => "toggleTodo()",
                    "blockquote" => "toggleBlockquote()",
                    "inline_code" => "toggleInlineCode()",
                    "code_block" => "insertCodeBlock()",
                    "math_block" => "insertMathBlock()",
                    "hr" => "insertHorizontalRule()",
                    "table" => "insertTable({ columnName: '列', itemName: '項目' })",
                    "link" => "insertHyperLink({ title: 'タイトル', url: 'https://' })",
                    _ => return,
                };
                eval_on_main(app, &format!("window.webModules.format.{js}"));
            }
        }
    }
}

// Async so it runs off the main thread: rfd's blocking dialogs and
// window creation must not run inside the main event loop.
#[tauri::command]
async fn menu_action(app: AppHandle, id: String) {
    handle_action(&app, &id);
}

#[tauri::command]
async fn save_text(app: AppHandle, state: State<'_, DocState>, text: String, force_dialog: Option<bool>) -> Result<(), String> {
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

// Async for the same reason as menu_action: preview.show creates a window.
#[tauri::command]
async fn bridge(app: AppHandle, message: BridgeMessage) -> Value {
    match (message.module_name.as_str(), message.method_name.as_str()) {
        ("core", "notifyWindowDidLoad") => {
            let settings = load_settings();
            let theme = settings.theme.clone().unwrap_or_else(|| "system".into());
            eval_set_theme(&app, &theme);
            apply_editor_settings(&app, &settings);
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
        ("completion", "requestCompletions") => {
            let params: Value = serde_json::from_str(&message.parameters).unwrap_or(Value::Null);
            let anchor = &params["anchor"];
            let text = anchor["text"].as_str().unwrap_or("");
            let pos = anchor["pos"].as_u64().unwrap_or(0) as usize;
            let offset = anchor["offset"].as_u64().unwrap_or(0) as usize;
            handle_request_completions(&app, text, pos, offset, params["fullText"].as_str());
        }
        ("completion", "commitCompletion") => {
            let params: Value = serde_json::from_str(&message.parameters).unwrap_or(Value::Null);
            let insert = params["insert"]
                .as_str()
                .map(|s| serde_json::to_string(s).unwrap_or_else(|_| "null".into()))
                .unwrap_or_else(|| "null".into());
            eval_on_main(&app, &format!("window.__mewCompletion.commit({insert})"));
        }
        ("completion", "cancelCompletion") => {
            eval_on_main(&app, "window.__mewCompletion.cancel()");
        }
        ("completion", "selectPrevious") => eval_on_main(&app, "window.__mewCompletion.select('prev')"),
        ("completion", "selectNext") => eval_on_main(&app, "window.__mewCompletion.select('next')"),
        ("completion", "selectTop") => eval_on_main(&app, "window.__mewCompletion.select('top')"),
        ("completion", "selectBottom") => eval_on_main(&app, "window.__mewCompletion.select('bottom')"),
        ("preview", "show") => {
            if let Ok(params) = serde_json::from_str::<Value>(&message.parameters) {
                let code = params["code"].as_str().unwrap_or("");
                let preview_type = params["type"].as_str().unwrap_or("");
                show_preview(&app, code, preview_type, &params["rect"]);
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
        .invoke_handler(tauri::generate_handler![
            bridge,
            save_text,
            menu_action,
            preview_resize,
            preview_close
        ])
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
                .item(
                    &MenuItemBuilder::with_id("replace", "Replace…")
                        .accelerator("CmdOrCtrl+R")
                        .build(handle)?,
                )
                .item(
                    &MenuItemBuilder::with_id("complete", "Complete Word")
                        .accelerator("CmdOrCtrl+E")
                        .build(handle)?,
                )
                .build()?;

            let format_menu = SubmenuBuilder::new(handle, "Format")
                .item(&MenuItemBuilder::with_id("fmt:bold", "Bold").accelerator("CmdOrCtrl+B").build(handle)?)
                .item(&MenuItemBuilder::with_id("fmt:italic", "Italic").accelerator("CmdOrCtrl+I").build(handle)?)
                .item(&MenuItemBuilder::with_id("fmt:strikethrough", "Strikethrough").accelerator("CmdOrCtrl+Shift+X").build(handle)?)
                .item(&MenuItemBuilder::with_id("fmt:inline_code", "Inline Code").accelerator("CmdOrCtrl+Shift+C").build(handle)?)
                .separator()
                .item(&MenuItemBuilder::with_id("fmt:h1", "Heading 1").accelerator("CmdOrCtrl+1").build(handle)?)
                .item(&MenuItemBuilder::with_id("fmt:h2", "Heading 2").accelerator("CmdOrCtrl+2").build(handle)?)
                .item(&MenuItemBuilder::with_id("fmt:h3", "Heading 3").accelerator("CmdOrCtrl+3").build(handle)?)
                .separator()
                .item(&MenuItemBuilder::with_id("fmt:bullet", "Bullet List").accelerator("CmdOrCtrl+Shift+8").build(handle)?)
                .item(&MenuItemBuilder::with_id("fmt:numbering", "Numbered List").accelerator("CmdOrCtrl+Shift+7").build(handle)?)
                .item(&MenuItemBuilder::with_id("fmt:todo", "Todo List").accelerator("CmdOrCtrl+Shift+9").build(handle)?)
                .item(&MenuItemBuilder::with_id("fmt:blockquote", "Blockquote").accelerator("CmdOrCtrl+Shift+Q").build(handle)?)
                .separator()
                .item(&MenuItemBuilder::with_id("fmt:code_block", "Code Block").accelerator("CmdOrCtrl+Shift+K").build(handle)?)
                .item(&MenuItemBuilder::with_id("fmt:math_block", "Math Block").accelerator("CmdOrCtrl+Shift+M").build(handle)?)
                .item(&MenuItemBuilder::with_id("fmt:table", "Table").accelerator("CmdOrCtrl+Shift+T").build(handle)?)
                .item(&MenuItemBuilder::with_id("fmt:link", "Hyperlink").accelerator("CmdOrCtrl+K").build(handle)?)
                .item(&MenuItemBuilder::with_id("fmt:hr", "Horizontal Rule").build(handle)?)
                .build()?;

            let mut theme_menu = SubmenuBuilder::new(handle, "Theme");
            for (id, label) in THEMES {
                theme_menu = theme_menu
                    .item(&MenuItemBuilder::with_id(format!("theme:{id}"), *label).build(handle)?);
            }

            let saved = load_settings();
            let view_menu = SubmenuBuilder::new(handle, "View")
                .item(&theme_menu.build()?)
                .separator()
                .item(&MenuItemBuilder::with_id("zoom_in", "Increase Font Size").accelerator("CmdOrCtrl+=").build(handle)?)
                .item(&MenuItemBuilder::with_id("zoom_out", "Decrease Font Size").accelerator("CmdOrCtrl+-").build(handle)?)
                .item(&MenuItemBuilder::with_id("zoom_reset", "Reset Font Size").accelerator("CmdOrCtrl+0").build(handle)?)
                .separator()
                .item(
                    &CheckMenuItemBuilder::with_id("toggle_line_numbers", "Line Numbers")
                        .checked(saved.line_numbers.unwrap_or(true))
                        .build(handle)?,
                )
                .item(
                    &CheckMenuItemBuilder::with_id("toggle_wrap", "Line Wrapping")
                        .checked(saved.line_wrapping.unwrap_or(true))
                        .build(handle)?,
                )
                .item(
                    &CheckMenuItemBuilder::with_id("toggle_typewriter", "Typewriter Mode")
                        .checked(saved.typewriter_mode.unwrap_or(false))
                        .build(handle)?,
                )
                .item(
                    &CheckMenuItemBuilder::with_id("toggle_focus", "Focus Mode")
                        .checked(saved.focus_mode.unwrap_or(false))
                        .build(handle)?,
                )
                .build()?;

            let menu = MenuBuilder::new(handle)
                .item(&file_menu)
                .item(&edit_menu)
                .item(&format_menu)
                .item(&view_menu)
                .build()?;
            app.set_menu(menu)?;

            let window = tauri::WebviewWindowBuilder::new(
                handle,
                "main",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .title("Untitled — WinkDown")
            .inner_size(1080.0, 760.0)
            .initialization_script(BRIDGE_SHIM)
            .initialization_script(FIND_BAR_JS)
            .initialization_script(COMPLETION_BAR_JS)
            .initialization_script(WIN_KEYS_JS)
            .initialization_script(OUTLINE_JS)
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
        .on_window_event(|window, event| {
            // The preview popover closes when it loses focus; nothing below
            // (unsaved guard, geometry persistence) applies to it.
            if window.label().starts_with("preview") {
                if matches!(event, WindowEvent::Focused(false)) {
                    let _ = window.close();
                }
                return;
            }
            match event {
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
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running WinkDown");
}
