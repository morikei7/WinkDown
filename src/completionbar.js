// In-page completion dropdown. Counterpart of the macOS completion panel:
// the Rust side computes candidates (icu tokenizer over document words) and
// drives this UI via __mewCompletion.*; CoreEditor routes keys to native
// while webModules.completion.setState({panelVisible:true}) is in effect.
window.addEventListener('DOMContentLoaded', () => {
  const style = document.createElement('style');
  style.textContent = `
    #mew-completion {
      position: fixed; z-index: 2147483646; display: none;
      min-width: 160px; max-width: 320px; max-height: 208px; overflow-y: auto;
      padding: 4px; border-radius: 8px;
      font: 13px system-ui, sans-serif;
      background: rgba(128,128,128,0.12);
      -webkit-backdrop-filter: blur(16px); backdrop-filter: blur(16px);
      border: 1px solid rgba(128,128,128,0.35);
      box-shadow: 0 6px 20px rgba(0,0,0,0.22);
      color: inherit;
    }
    #mew-completion .item {
      padding: 3px 10px; border-radius: 5px; cursor: pointer;
      white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
    }
    #mew-completion .item.sel { background: rgba(58,110,235,0.85); color: #fff; }
  `;
  document.head.appendChild(style);

  const panel = document.createElement('div');
  panel.id = 'mew-completion';
  document.body.appendChild(panel);

  const state = { items: [], index: 0, from: 0, to: 0, visible: false };

  const render = () => {
    panel.innerHTML = '';
    state.items.forEach((item, i) => {
      const el = document.createElement('div');
      el.className = 'item' + (i === state.index ? ' sel' : '');
      el.textContent = item;
      el.addEventListener('mousedown', e => {
        e.preventDefault();
        state.index = i;
        api.commit(null);
      });
      panel.appendChild(el);
    });
    panel.children[state.index]?.scrollIntoView({ block: 'nearest' });
  };

  const api = {
    show(items, from, to) {
      state.items = items;
      state.index = 0;
      state.from = from;
      state.to = to;
      state.visible = true;
      const caret = window.editor.coordsAtPos(Math.min(to, window.editor.state.doc.length));
      if (caret) {
        const panelH = Math.min(items.length * 24 + 8, 208);
        const below = caret.bottom + 4 + panelH <= window.innerHeight;
        panel.style.left = `${Math.min(caret.left, window.innerWidth - 330)}px`;
        panel.style.top = below ? `${caret.bottom + 4}px` : `${caret.top - panelH - 4}px`;
      }
      panel.style.display = 'block';
      render();
      window.webModules.completion.setState({ panelVisible: true });
    },
    select(dir) {
      if (!state.visible || state.items.length === 0) { return; }
      const last = state.items.length - 1;
      if (dir === 'next') { state.index = Math.min(state.index + 1, last); }
      else if (dir === 'prev') { state.index = Math.max(state.index - 1, 0); }
      else if (dir === 'top') { state.index = 0; }
      else if (dir === 'bottom') { state.index = last; }
      render();
    },
    commit(insert) {
      const text = insert ?? state.items[state.index];
      const { from, to } = state;
      api.cancel();
      if (typeof text === 'string' && text.length > 0) {
        window.webModules.core.insertText({ text, from, to });
      }
    },
    cancel() {
      if (!state.visible) { return; }
      state.visible = false;
      panel.style.display = 'none';
      window.webModules.completion.setState({ panelVisible: false });
    },
  };
  window.__mewCompletion = api;
});
