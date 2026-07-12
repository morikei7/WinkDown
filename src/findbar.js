// Find & replace bar injected into CoreEditor. Talks to window.webModules.search
// directly (page context), so no Rust round-trip is needed for searching.
window.addEventListener('DOMContentLoaded', () => {
  const style = document.createElement('style');
  style.textContent = `
    #mew-find {
      position: fixed; top: 8px; right: 24px; z-index: 2147483647;
      display: none; flex-direction: column; gap: 4px;
      padding: 6px 8px; border-radius: 8px;
      font: 12px system-ui, sans-serif;
      background: rgba(128,128,128,0.14);
      -webkit-backdrop-filter: blur(14px); backdrop-filter: blur(14px);
      border: 1px solid rgba(128,128,128,0.35);
      box-shadow: 0 4px 16px rgba(0,0,0,0.18);
      color: inherit;
    }
    #mew-find.visible { display: flex; }
    #mew-find .row { display: flex; align-items: center; gap: 4px; }
    #mew-find input {
      width: 180px; padding: 3px 6px; border-radius: 5px;
      border: 1px solid rgba(128,128,128,0.45);
      background: rgba(255,255,255,0.65); color: #222; outline: none;
    }
    #mew-find.dark input { background: rgba(30,30,30,0.75); color: #ddd; }
    #mew-find button {
      padding: 2px 7px; border-radius: 5px; border: 1px solid rgba(128,128,128,0.4);
      background: rgba(128,128,128,0.12); color: inherit; cursor: pointer; font-size: 12px;
    }
    #mew-find button:hover { background: rgba(128,128,128,0.28); }
    #mew-find button.on { background: rgba(58,110,235,0.35); }
    #mew-find .counter { min-width: 48px; text-align: center; opacity: 0.75; font-variant-numeric: tabular-nums; }
  `;
  document.head.appendChild(style);

  const bar = document.createElement('div');
  bar.id = 'mew-find';
  bar.innerHTML = `
    <div class="row">
      <input class="q" placeholder="検索" spellcheck="false">
      <span class="counter">0/0</span>
      <button class="prev" title="前へ (Shift+Enter)">↑</button>
      <button class="next" title="次へ (Enter)">↓</button>
      <button class="case" title="大文字/小文字を区別">Aa</button>
      <button class="regex" title="正規表現">.*</button>
      <button class="close" title="閉じる (Esc)">✕</button>
    </div>
    <div class="row">
      <input class="r" placeholder="置換" spellcheck="false">
      <button class="rep1" title="1件置換">置換</button>
      <button class="repall" title="すべて置換">すべて</button>
    </div>
  `;
  document.body.appendChild(bar);

  const els = {
    q: bar.querySelector('.q'), r: bar.querySelector('.r'),
    counter: bar.querySelector('.counter'),
    prev: bar.querySelector('.prev'), next: bar.querySelector('.next'),
    caseBtn: bar.querySelector('.case'), regexBtn: bar.querySelector('.regex'),
    close: bar.querySelector('.close'),
    rep1: bar.querySelector('.rep1'), repall: bar.querySelector('.repall'),
  };
  let caseSensitive = false;
  let useRegex = false;

  const search = () => window.webModules.search;
  const options = () => ({
    search: els.q.value,
    caseSensitive,
    diacriticInsensitive: false,
    wholeWord: false,
    literal: !useRegex,
    regexp: useRegex,
    refocus: false,
    replace: els.r.value,
  });

  const updateCounter = () => {
    try {
      const info = search().getCounterInfo();
      els.counter.textContent = info.numberOfItems > 0
        ? `${info.currentIndex + 1}/${info.numberOfItems}`
        : '0/0';
    } catch { els.counter.textContent = '–'; }
  };
  const refresh = () => { search().updateQuery({ options: options() }); updateCounter(); };

  const adaptToTheme = () => {
    const bg = getComputedStyle(document.body).backgroundColor;
    const m = bg.match(/\d+/g);
    if (m) {
      const lum = (0.299 * m[0] + 0.587 * m[1] + 0.114 * m[2]) / 255;
      bar.classList.toggle('dark', lum < 0.5);
    }
  };

  // Seed the query from the editor selection (single line, sane length),
  // like VS Code's seedSearchStringFromSelection
  const seedFromSelection = () => {
    const view = window.editor;
    if (!view) { return; }
    const range = view.state.selection.main;
    if (range.empty) { return; }
    const text = view.state.sliceDoc(range.from, range.to);
    if (text && !text.includes('\n') && text.length <= 200) {
      els.q.value = text;
    }
  };

  const show = () => {
    adaptToTheme();
    seedFromSelection();
    bar.classList.add('visible');
    search().setState({ enabled: true });
    refresh();
    els.q.focus();
    els.q.select();
  };
  // Windows convention: Ctrl+R / Ctrl+H open find with the replace field focused
  const showReplace = () => {
    show();
    els.r.focus();
    els.r.select();
  };
  const hide = () => {
    bar.classList.remove('visible');
    search().setState({ enabled: false });
    document.querySelector('.cm-content')?.focus();
  };
  window.__mewFind = { show, showReplace, hide };

  els.q.addEventListener('input', refresh);
  els.r.addEventListener('input', refresh);
  els.next.addEventListener('click', () => { search().findNext({ search: els.q.value }); updateCounter(); });
  els.prev.addEventListener('click', () => { search().findPrevious({ search: els.q.value }); updateCounter(); });
  els.caseBtn.addEventListener('click', () => { caseSensitive = !caseSensitive; els.caseBtn.classList.toggle('on', caseSensitive); refresh(); });
  els.regexBtn.addEventListener('click', () => { useRegex = !useRegex; els.regexBtn.classList.toggle('on', useRegex); refresh(); });
  els.close.addEventListener('click', hide);
  els.rep1.addEventListener('click', () => { refresh(); search().replaceNext(); updateCounter(); });
  els.repall.addEventListener('click', () => { refresh(); search().replaceAll(); updateCounter(); });

  bar.addEventListener('keydown', e => {
    if (e.key === 'Enter' && e.target === els.q) {
      e.preventDefault();
      e.shiftKey ? search().findPrevious({ search: els.q.value }) : search().findNext({ search: els.q.value });
      updateCounter();
    } else if (e.key === 'Enter' && e.target === els.r) {
      e.preventDefault(); refresh(); search().replaceNext(); updateCounter();
    }
  });

  // Capture phase: run before CodeMirror's own keymap.
  window.addEventListener('keydown', e => {
    const invoke = (id) => window.__TAURI_INTERNALS__.invoke('menu_action', { id });
    if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === 'f') { e.preventDefault(); show(); }
    // preventDefault matters for Ctrl+R: WebView2 would reload the page
    else if (e.ctrlKey && !e.shiftKey && (e.key.toLowerCase() === 'r' || e.key.toLowerCase() === 'h')) { e.preventDefault(); showReplace(); }
    else if (e.key === 'Escape' && bar.classList.contains('visible')) { e.preventDefault(); hide(); }
    else if (e.key === 'F3') { e.preventDefault(); (e.shiftKey ? search().findPrevious : search().findNext)({ search: els.q.value }); updateCounter(); }
    else if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === 'o') { e.preventDefault(); invoke('open'); }
    else if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 's') { e.preventDefault(); invoke('save_as'); }
    else if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === 's') { e.preventDefault(); invoke('save'); }
    else if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === 'n') { e.preventDefault(); invoke('new'); }
    else if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === 'e') { e.preventDefault(); invoke('complete'); }
    else if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === 'b') { e.preventDefault(); invoke('fmt:bold'); }
    else if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === 'i') { e.preventDefault(); invoke('fmt:italic'); }
    else if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === 'k') { e.preventDefault(); invoke('fmt:link'); }
    else if (e.ctrlKey && ['1', '2', '3'].includes(e.key)) { e.preventDefault(); invoke('fmt:h' + e.key); }
    else if (e.ctrlKey && (e.key === '=' || e.key === '+')) { e.preventDefault(); invoke('zoom_in'); }
    else if (e.ctrlKey && e.key === '-') { e.preventDefault(); invoke('zoom_out'); }
    else if (e.ctrlKey && e.key === '0') { e.preventDefault(); invoke('zoom_reset'); }
    // Format shortcuts. Matched on e.code (physical key), not e.key: on JIS
    // keyboards Shift+8 produces '(' so e.key never equals '8'.
    else if (e.ctrlKey && e.shiftKey) {
      const fmt = {
        KeyX: 'fmt:strikethrough',
        KeyC: 'fmt:inline_code',
        Digit8: 'fmt:bullet',
        Digit7: 'fmt:numbering',
        Digit9: 'fmt:todo',
        KeyQ: 'fmt:blockquote',
        KeyK: 'fmt:code_block',
        KeyM: 'fmt:math_block',
        KeyT: 'fmt:table',
      }[e.code];
      if (fmt) { e.preventDefault(); invoke(fmt); }
    }
  }, true);
});
