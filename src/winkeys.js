// Windows-convention key overrides. CoreEditor deliberately rebinds Home/End
// to scroll to the document start/end (macOS convention, see upstream
// modules/commands customizedCommandsKeymap); on Windows they must move the
// caret to the visual line start/end, with Shift extending the selection.
// Runs in capture phase so it wins over CodeMirror's own handler.
window.addEventListener('keydown', e => {
  if (e.key !== 'Home' && e.key !== 'End') { return; }
  if (e.ctrlKey || e.altKey || e.metaKey) { return; } // Ctrl+Home/End: doc start/end, still handled by CodeMirror
  const view = window.editor;
  if (!view || typeof view.moveToLineBoundary !== 'function' || !view.hasFocus) { return; }

  e.preventDefault();
  e.stopImmediatePropagation();

  const forward = e.key === 'End';
  const ES = view.state.selection.constructor;
  const ranges = view.state.selection.ranges.map(range => {
    const target = view.moveToLineBoundary(range, forward, true);
    // Keep the returned range for plain moves: it carries the caret
    // association at wrap boundaries, so End followed by Home works.
    return e.shiftKey ? ES.range(range.anchor, target.head) : target;
  });
  view.dispatch({
    selection: ES.create(ranges, view.state.selection.mainIndex),
    scrollIntoView: true,
  });
}, true);
