# WinkDown 😉

**A fast, lightweight Markdown editor for Windows** — powered by the CodeMirror 6
core of [MarkEdit](https://github.com/MarkEdit-app/MarkEdit), the beloved
macOS Markdown editor, wrapped in a native Tauri 2 / WebView2 shell.

MarkEdit is Mac-only by design ("let's bring some love back to Mac").
WinkDown brings the same editing core to Windows. It is an independent
project, not affiliated with or endorsed by MarkEdit.

## Features

- MarkEdit's editing experience: Markdown syntax highlighting, multi-caret,
  code folding — the CoreEditor runs **unmodified**
- Find & replace (Ctrl+F / Ctrl+R) with match counter, regex, and case toggles
- Hover outline: move the mouse to the right edge for a clickable table of
  contents
- Windows-convention keys: Home/End move to line start/end
  (upstream binds them to document start/end, the macOS convention)
- Word completion (Ctrl+E) from document words — CJK-aware via ICU
- Japanese-aware word selection and Alt+arrow word jumps (icu_segmenter,
  the Windows counterpart of macOS NLTokenizer)
- Preview popovers for ```mermaid``` diagrams, math blocks (KaTeX), and tables
- Format menu with full shortcuts: bold/italic (Ctrl+B/I), headings
  (Ctrl+1–3), lists (Ctrl+Shift+8/7/9), quote (Ctrl+Shift+Q), code/math
  blocks (Ctrl+Shift+K/M), tables (Ctrl+Shift+T), links (Ctrl+K) —
  matched on physical keys so they work on JIS keyboards
- Ctrl+F seeds the search field from the current selection
- 10 themes + System (follows Windows light/dark), font size Ctrl+= / − / 0
- Unsaved-changes guard, drag & drop, window position memory,
  `.md` file associations, NSIS installer

## Install

No prebuilt release has been published yet — for now, build it from source
(below). Once a release is out, download `WinkDown_x.y.z_x64-setup.exe` from
Releases and run it (per-user install, no admin required).

## Build from source

Requirements: Rust (MSVC), Node 22+, corepack, git.

```powershell
# 1. Build the frontend from upstream MarkEdit (pinned commit, SF Mono stripped)
pwsh scripts/build-frontend.ps1

# 2. Build the app + installer
pnpm dlx @tauri-apps/cli build
```

The frontend script clones MarkEdit, builds CoreEditor with Vite, lays out
`frontend/` (config injection + `/chunk-loader/` paths), and removes Apple's
SF Mono fonts, which may not be redistributed — WinkDown uses Cascadia Mono /
Consolas instead.

## Architecture (how the port works)

MarkEdit is a CodeMirror 6 web core plus a Swift/AppKit shell. WinkDown
reimplements only the shell:

- CoreEditor detects "native mode" by the presence of
  `window.webkit.messageHandlers`; WinkDown injects a shim that forwards
  `postMessage` to Tauri's `invoke`, which returns a Promise — the same
  semantics as `WKScriptMessageHandlerWithReply`
- Native→web calls (`window.webModules.*`) work exactly as on macOS
- Native modules: core (files/window), tokenizer (icu_segmenter),
  completion (document words), preview (popover windows);
  foundationModels / translation are Apple-only and intentionally stubbed

## License

MIT © morikei7. See [LICENSE](LICENSE). The embedded CoreEditor comes from
MarkEdit and is MIT © MarkEdit.app — see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

WinkDown is an unofficial port: it is not affiliated with, endorsed by, or
supported by the MarkEdit project. "MarkEdit" belongs to its authors. Please
report WinkDown issues here, not to MarkEdit.

---

## 日本語

**WinkDown** は macOS 専用 Markdown エディタ [MarkEdit](https://github.com/MarkEdit-app/MarkEdit) の
編集コア (CodeMirror 6) を Windows に移植した、**非公式**のプロジェクトです。
コアは無改造で、殻だけを Tauri 2 + WebView2 で再実装しています。
MarkEdit プロジェクトとは無関係です。

- 日本語の単語境界 (ダブルクリック選択・Alt+矢印) は ICU により mac 版同等に動作します
- インストール: ビルド済みのリリースはまだ公開していません(当面はソースからビルドしてください)。公開後は Releases の `WinkDown_x.y.z_x64-setup.exe` を実行します (ユーザー単位、管理者権限不要)
- ビルド: 上記「Build from source」(`pwsh scripts/build-frontend.ps1` → `pnpm dlx @tauri-apps/cli build`)
- ライセンス: MIT © morikei7 ([LICENSE](LICENSE))。埋め込みの MarkEdit CoreEditor は MIT © MarkEdit.app ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md))
- Apple の SF Mono は再配布不可のため同梱していません (Cascadia Mono / Consolas を使用)
