// The controller that is plugged in, and what the open game does with it.

let pads = [];
let canTranslate = false;
invoke('can_translate').then(can => { canTranslate = can; });

// Where the game shows an Xbox button, this is the one to press. By position, so A is always the lowest one.
const PAD_KEYS = {
  playstation: { A: 'cross', B: 'circle', X: 'square', Y: 'triangle', LB: 'L1', RB: 'R1', LT: 'L2', RT: 'R2' },
  nintendo: { A: 'B', B: 'A', X: 'Y', Y: 'X', LB: 'L', RB: 'R', LT: 'ZL', RT: 'ZR' },
};
const PAD_NAMES = { cross: t`Kreuz`, circle: t`Kreis`, square: t`Quadrat`, triangle: t`Dreieck` };

/** What happens with this kind of controller in this game: 'emulator', 'none', 'unknown', 'fits', 'steam' (Steam translates) or 'xbox' (nobody does). */
function padFit(kind, g) {
  if (g.source === 'emulator') return 'emulator';
  const can = key => g.labels.includes(key);
  if (kind === 'playstation' && can('playstation')) return 'fits';
  if (!can('controller') && !can('playstation')) return g.labelled ? 'none' : 'unknown';
  if (kind === 'xbox') return 'fits';
  return g.source === 'steam' ? 'steam' : 'xbox';
}

const PAD_TEXT = {
  emulator: () => t`Tasten einmal im Emulator zuordnen, danach merkt er sie sich`,
  none: () => t`Steam nennt für dieses Spiel keinen Controller. Stimmt das nicht, kreuze es in den Eigenschaften an`,
  unknown: () => t`Ob das Spiel Controller kann, weiß Vapor nicht. Du kannst es in den Eigenschaften ankreuzen`,
  fits: () => t`Das Spiel unterstützt deinen Controller direkt`,
  steam: () => t`Steam übersetzt deinen Controller. Das Spiel zeigt trotzdem Xbox-Tasten`,
  xbox: () => t`Das Spiel kennt nur Xbox-Controller. Füge es in Steam als fremdes Spiel hinzu und starte es dort, dann übersetzt Steam`,
};

/** Does Vapor turn this controller into an Xbox one for this game? bridge.rs decides by the same rule when the game starts. */
function translates(g, fit) {
  return g.pad === 'on' || (!g.pad && fit === 'xbox');
}

/** Strength of L2 and R2 in this game. Every change can be felt right away. */
function triggerRows(g, fit) {
  const value = n => n ? String(n) : t`Aus`;
  const row = (at, name) => {
    const out = el('output', { textContent: value(g.triggers[at]) });
    const input = el('input', { type: 'range', min: 0, max: 8, value: g.triggers[at], ariaLabel: name,
      oninput: () => { out.textContent = value(+input.value); },
      onchange: () => run(() => {
        g.triggers[at] = +input.value;
        return invoke('set_triggers', { id: g.id, triggers: g.triggers });
      }) });
    return el('label', { className: 'trigger' }, el('span', { textContent: name }), input, out);
  };
  return [row(0, t`Zielen mit L2`), row(1, t`Schießen mit R2`),
    ...(fit === 'fits' ? [el('small', { textContent: t`Steuert das Spiel die Trigger selbst, lass beide auf Aus` })] : [])];
}

function renderPad() {
  const g = currentGame();
  const pad = pads[0];
  $('padPanel').hidden = !g || !pad;
  if (!g || !pad) return;
  const fit = padFit(pad.kind, g);
  const own = canTranslate && pad.kind === 'playstation' && g.source !== 'steam' && g.source !== 'emulator';
  const on = own && translates(g, fit);
  const keys = (on || ['steam', 'xbox'].includes(fit)) && PAD_KEYS[pad.kind];
  $('padPanel').replaceChildren(el('h3', { textContent: 'Controller' }), el('div', { className: 'panel' },
    el('strong', { textContent: pads.map(p => tr(p.name)).join(', ') }),
    el('small', { textContent: on ? t`Vapor macht daraus einen Xbox-Controller, solange das Spiel läuft. Starte es dafür hier` : PAD_TEXT[fit]() }),
    ...(own ? [el('label', { className: 'check' },
      el('input', { type: 'checkbox', checked: on, onchange: e => run(async () => {
        await invoke('set_pad', { id: g.id, on: e.target.checked });
        await refresh();
        renderPad();
      }) }), el('span', { textContent: t`Als Xbox-Controller ausgeben` }))] : []),
    ...(/^DualSense/.test(pad.name) ? triggerRows(g, fit) : []),
    ...(keys ? [el('ul', { className: 'pad-keys', ariaLabel: t`Taste im Spiel und Taste auf deinem Controller` },
      ...Object.entries(keys).map(([shown, press]) => el('li', {}, el('span', { textContent: shown }),
        PAD_NAMES[press] ? el('b', { role: 'img', ariaLabel: PAD_NAMES[press], title: PAD_NAMES[press] }, icon(`pad-${press}`)) : el('b', { textContent: press }))))] : [])));
}

async function lookForPads() {
  if (!current || !document.hasFocus()) return;
  const found = await invoke('controllers');
  if (JSON.stringify(found) === JSON.stringify(pads)) return;
  pads = found;
  renderPad();
}
// shortcut: asks every 4 s while a game page is in front, listen to WM_DEVICECHANGE once more than this panel needs it
setInterval(() => lookForPads().catch(() => {}), 4000);
