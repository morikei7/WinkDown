// Hover outline (table of contents) on the right edge, like Arto's TOC
// sidebar: move the mouse to the right edge to reveal the document outline,
// click a heading to jump to it. Data comes from webModules.toc.
window.addEventListener('DOMContentLoaded', () => {
  const style = document.createElement('style');
  style.textContent = `
    #mew-outline-zone {
      position: fixed; top: 0; right: 0; width: 14px; height: 100%;
      z-index: 2147483644;
    }
    #mew-outline {
      position: fixed; top: 0; right: 0; height: 100%; width: 264px;
      box-sizing: border-box; padding: 14px 10px; overflow-y: auto;
      z-index: 2147483645;
      transform: translateX(100%); transition: transform 0.16s ease;
      font: 12.5px system-ui, sans-serif; color: inherit;
      background: rgba(128,128,128,0.10);
      -webkit-backdrop-filter: blur(18px); backdrop-filter: blur(18px);
      border-left: 1px solid rgba(128,128,128,0.30);
      box-shadow: -6px 0 18px rgba(0,0,0,0.10);
    }
    #mew-outline.open { transform: none; }
    #mew-outline .mew-otitle {
      font-size: 11px; font-weight: 600; letter-spacing: 0.06em;
      opacity: 0.55; margin: 0 8px 8px; text-transform: uppercase;
    }
    #mew-outline .mew-oitem {
      padding: 3px 8px; border-radius: 5px; cursor: pointer;
      white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
    }
    #mew-outline .mew-oitem:hover { background: rgba(128,128,128,0.22); }
    #mew-outline .mew-oitem.sel { background: rgba(58,110,235,0.30); }
    #mew-outline .mew-oempty { opacity: 0.55; padding: 3px 8px; }
  `;
  document.head.appendChild(style);

  const zone = document.createElement('div');
  zone.id = 'mew-outline-zone';
  const panel = document.createElement('div');
  panel.id = 'mew-outline';
  document.body.appendChild(zone);
  document.body.appendChild(panel);

  const render = () => {
    const items = window.webModules.toc.getTableOfContents();
    panel.innerHTML = '<div class="mew-otitle">Outline</div>';
    if (!items || items.length === 0) {
      const empty = document.createElement('div');
      empty.className = 'mew-oempty';
      empty.textContent = '見出しがありません';
      panel.appendChild(empty);
      return;
    }
    for (const item of items) {
      const el = document.createElement('div');
      el.className = 'mew-oitem' + (item.selected ? ' sel' : '');
      el.style.paddingLeft = `${8 + (Math.max(item.level, 1) - 1) * 14}px`;
      el.textContent = item.title;
      el.title = item.title;
      el.addEventListener('click', () => {
        window.webModules.toc.gotoHeader({ headingInfo: item });
        render(); // refresh the selected highlight
      });
      panel.appendChild(el);
    }
    panel.querySelector('.sel')?.scrollIntoView({ block: 'nearest' });
  };

  const open = () => { render(); panel.classList.add('open'); };
  const close = () => panel.classList.remove('open');
  window.__mewOutline = { open, close };

  zone.addEventListener('mouseenter', open);
  panel.addEventListener('mouseleave', close);
  window.addEventListener('keydown', e => {
    if (e.key === 'Escape' && panel.classList.contains('open')) { close(); }
  }, true);
});
