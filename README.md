# markedit-win

[MarkEdit](https://github.com/MarkEdit-app/MarkEdit)(macOS 専用の Markdown エディタ、MIT)の非公式 Windows シェル。

MarkEdit 本体は「CodeMirror 6 の Web コア + Swift/AppKit の殻」という構造で、
Web コアは完全にクロスプラットフォーム。本プロジェクトは殻だけを
Tauri 2(Rust + WebView2)で再実装する。**CoreEditor は無改造**。

## 仕組み

- CoreEditor は `window.webkit.messageHandlers` の存在で「ネイティブモード」を判定する
  (`CoreEditor/src/common/utils.ts`)。本シェルは初期化スクリプトで
  `webkit.messageHandlers.bridge.postMessage` → Tauri `invoke('bridge', ...)` のシムを注入。
  invoke は Promise を返すため、macOS の `WKScriptMessageHandlerWithReply` と同じ意味論になる。
- Native→Web は `window.webModules.*` の JS 評価(macOS と同一)。
- ブリッジ面は ts-gyb の型定義(`CoreEditor/src/bridge/`)に形式的に列挙されている。
  - Web→Native 7 モジュール: core / completion / preview / tokenizer / api / foundationModels / translation
  - foundationModels(Apple Intelligence)・translation(Apple 翻訳)は Windows ではスタブ
  - tokenizer(NLTokenizer)は将来 `icu_segmenter` で実装予定(日本語の単語境界)

## ビルド

```powershell
# 1. CoreEditor(要 Node 22+ / corepack)
cd ..\markedit-src\CoreEditor
corepack yarn install
corepack yarn vite build          # lint と Swift codegen はスキップしてよい

# 2. フロントエンド資産の配置(dist → frontend、config 注入)
#    dist/index.html の "{{EDITOR_CONFIG}}" を default-config.json の内容で置換し、
#    chunks/ を frontend/chunk-loader/chunks/ に置く(/chunk-loader/ 絶対パス対策)

# 3. シェル(要 MSVC 環境: ~/.claude/msvcenv.ps1 を dot-source)
. $env:USERPROFILE\.claude\msvcenv.ps1
cargo build
```

## 現状

- [x] エディタ表示(シンタックスハイライト・行番号・テーマ)
- [x] New / Open / Save / Save As(Ctrl+N/O/S/Shift+S、CLI 引数でも開ける)・ダーティ表示(タイトル ●)
- [x] 検索/置換バー(Ctrl+F、`src/findbar.js` を注入。webModules.search をページ内から直接呼ぶ)
- [x] テーマ切替(View > Theme 10種、`%APPDATA%\markedit-win\settings.json` に永続化)
- [x] tokenizer の ICU 実装(`icu_segmenter`、日本語単語境界 — ダブルクリック選択・Alt+矢印の単語移動。
      意味論は mac 版 EditorModuleTokenizer と同一: UTF-16・行内 {from,to}・移動は絶対位置・失敗時 ±1)
- [x] インストーラ(NSIS、tauri bundle)+ .md/.markdown/.mdown 関連付け
- [x] 未保存ガード(閉じる/新規/開く/ドロップ前に確認ダイアログ)
- [x] Ctrl+クリックでリンクを既定ブラウザで開く(http/https/mailto のみ)
- [x] テーマ「System (自動)」= OS のライト/ダーク追従(ThemeChanged イベントで即時反映)
- [x] ドラッグ&ドロップでファイルを開く
- [x] ウィンドウ位置・サイズの記憶(閉じる時に保存、起動時に復元)
- [x] preview ポップオーバー(mermaid / KaTeX / テーブル。CDN 方式、mac 版 Resources の HTML を改変移植)
- [x] 単語補完(Ctrl+E。文書内単語ベース、ページ内ドロップダウン、mac 版と同じキー経路)
- [x] Format メニュー(太字 Ctrl+B・斜体 Ctrl+I・見出し Ctrl+1-3・リスト・引用・
      コード/数式ブロック・テーブル・リンク Ctrl+K・罫線)
- [x] View 設定(フォントサイズ Ctrl+= / - / 0、行番号・折り返し・タイプライター・
      フォーカスモードのトグル。すべて settings.json に永続化)
- [ ] スペルチェック辞書候補(Windows ISpellChecker COM の余地)
- [ ] MarkEdit-api 拡張サポート(NativeModuleAPI の実装)
- [ ] 公開時: 別名への改名 + 独自アイコン(現状はプレースホルダー)

## ライセンス・ブランド

MarkEdit は MIT。ただし上流は「Mac に愛を」という方針で Windows 対応の意思がないため、
公開する場合は Ghostty の前例に倣い **別名を名乗り、公式を騙らない**こと。
