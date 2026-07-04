// Shared by the preview pages: size the popover window to its content
// (mirrors the mac Previewer's ResizeObserver constants: min 390x160, max 1280x640)
// and close it with Escape.
window.__fitPreview = (selector) => {
  const measure = () => {
    const el = document.querySelector(selector);
    const bounds = el ? el.getBoundingClientRect() : { width: 0, height: 0 };
    const width = Math.min(Math.max(bounds.width + 20, 390), 1280);
    const height = Math.min(Math.max(bounds.height + 20, 160), 640);
    const container = document.querySelector('#container');
    container.style.width = `${width}px`;
    container.style.opacity = '1';
    window.__TAURI_INTERNALS__.invoke('preview_resize', { width, height });
  };
  // Give layout (fonts, SVG) a moment to settle, like the mac implementation
  setTimeout(() => requestAnimationFrame(measure), 200);
};

window.addEventListener('keydown', e => {
  if (e.key === 'Escape') {
    window.__TAURI_INTERNALS__.invoke('preview_close');
  }
});
