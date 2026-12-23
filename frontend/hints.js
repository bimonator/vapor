// Vapor's own tooltips instead of the ones of Windows: whatever has a title shows it in here.
// The first line is the name, further lines explain it. In the sidebar the hint stands beside, elsewhere below.

(() => {
  const box = el('div', { id: 'hint', role: 'tooltip', popover: 'manual' });
  document.body.append(box);
  let on = null;
  let timer = 0;
  let closed = 0;

  /** The hint of a node. Takes the title away, so Windows does not show it a second time. */
  function hintOf(node) {
    if (node.title) {
      node.dataset.hint = node.title;
      if (!node.ariaLabel && !node.textContent.trim()) node.ariaLabel = node.title.replace('\n', ', ');
      node.removeAttribute('title');
    }
    const text = node.dataset.hint;
    // What stands there anyway needs no hint, unless it is cut off.
    const cut = [node, ...node.querySelectorAll('span')].some(n => n.scrollWidth > n.clientWidth + 1 && getComputedStyle(n).textOverflow === 'ellipsis');
    return text === node.textContent.trim() && !cut ? '' : text;
  }

  function open(node) {
    const text = node.isConnected && hintOf(node);
    if (!text) return;
    const [name, ...more] = text.split('\n');
    box.replaceChildren(el('span', { textContent: name }), ...more.filter(Boolean).map(line => el('small', { textContent: line })));
    if (box.matches(':popover-open')) box.hidePopover(); // to the top again, above menus and dialogs
    box.showPopover();
    const r = node.getBoundingClientRect();
    const [w, h] = [box.offsetWidth, box.offsetHeight];
    const beside = node.closest('aside');
    const above = !beside && r.bottom + 8 + h > innerHeight - 8;
    const [x, y] = beside ? [r.right + 12, r.y + (r.height - h) / 2] : [r.x + (r.width - w) / 2, above ? r.y - h - 8 : r.bottom + 8];
    box.style.left = `${Math.max(8, Math.min(x, innerWidth - w - 8))}px`;
    box.style.top = `${Math.max(8, Math.min(y, innerHeight - h - 8))}px`;
    box.dataset.from = beside ? 'left' : above ? 'below' : 'above';
  }

  function close() {
    clearTimeout(timer);
    if (box.matches(':popover-open')) { box.hidePopover(); closed = performance.now(); }
    on = null;
  }

  function over(e) {
    const node = e.target.closest?.('[title], [data-hint]');
    if (node === on) return;
    close();
    if (!node) return;
    on = node;
    if (node.title) hintOf(node);
    // One after the other comes at once, the first one waits.
    timer = setTimeout(open, performance.now() - closed < 200 ? 0 : 450, node);
  }
  document.addEventListener('pointerover', over);
  document.addEventListener('focusin', e => e.target.matches(':focus-visible') && over(e));
  document.addEventListener('focusout', close);
  document.documentElement.addEventListener('pointerleave', close);
  for (const type of ['pointerdown', 'keydown', 'wheel']) window.addEventListener(type, close, { capture: true, passive: true });
})();
