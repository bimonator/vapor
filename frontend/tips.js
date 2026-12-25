// A few small notes at the first start: next, skip, or just click anywhere else. Never again after that.

const TIPS = [
  ['#homeBtn', t`Hier liegen alle Spiele, sortiert nach Launcher`, 'right'],
  ['.fan-card.middle', t`Greif die Karte und schüttel sie, ein Klick öffnet das Spiel`],
  ['#pickTab', t`Keine Idee? Zieh dir hier ein Spiel vom Stapel`],
  ['#gearBtn', t`Hier meldest du dich bei Epic und GOG an und stellst Design, Sprache und Cover ein`],
];

function showTips() {
  if (localStorage.getItem('tips') || !games.length) return;
  localStorage.setItem('tips', 'seen');
  const steps = TIPS.filter(([target]) => document.querySelector(target)?.getClientRects().length);
  const text = el('p', { id: 'tipText' });
  const count = el('small');
  const next = el('button', { className: 'next' });
  const box = el('div', { id: 'tips', className: 'popup', popover: 'manual', role: 'dialog' },
    text, el('div', { className: 'row' }, count, el('button', { textContent: t`Überspringen`, onclick: () => done() }), next));
  box.setAttribute('aria-labelledby', 'tipText');
  document.body.append(box);
  const outside = e => (e.type === 'keydown' ? e.key === 'Escape' : !box.contains(e.target)) && done();
  const done = () => {
    box.remove();
    for (const type of ['pointerdown', 'keydown', 'resize']) window.removeEventListener(type, type === 'resize' ? done : outside, true);
  };
  for (const type of ['pointerdown', 'keydown', 'resize']) window.addEventListener(type, type === 'resize' ? done : outside, true);
  let step = -1;
  next.onclick = () => {
    if (++step >= steps.length) return done();
    const [target, words, side] = steps[step];
    text.textContent = words;
    count.textContent = `${step + 1}/${steps.length}`;
    next.textContent = step === steps.length - 1 ? t`Fertig` : t`Weiter`;
    box.showPopover();
    const r = document.querySelector(target).getBoundingClientRect();
    const left = side ? r.right + 12 : r.x + r.width / 2 - box.offsetWidth / 2;
    const top = side ? r.y : r.bottom + 12;
    box.style.left = `${Math.max(8, Math.min(left, innerWidth - box.offsetWidth - 8))}px`;
    box.style.top = `${Math.max(8, Math.min(top, innerHeight - box.offsetHeight - 8))}px`;
    next.focus({ preventScroll: true });
  };
  next.onclick();
}
