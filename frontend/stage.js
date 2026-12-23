// Home stage: the fan of game cards, the big backdrop and the colour it lends to the whole window.

const FAN = 3; // cards on each side of the middle one
const fan = new Map(); // game id -> card on the table
let fanGames = [];
let focused = null; // id of the middle card

/** Strongest hue of RGBA pixels as [r, g, b], or null for a grey picture. */
function mainColor(pixels) {
  const buckets = Array.from({ length: 18 }, () => [0, 0, 0, 0]);
  for (let i = 0; i < pixels.length; i += 4) {
    const [r, g, b] = pixels.subarray(i, i + 3);
    const max = Math.max(r, g, b);
    const span = max - Math.min(r, g, b);
    if (max < 40 || span < 24) continue;
    const hue = max === r ? (g - b) / span + 6 : max === g ? (b - r) / span + 2 : (r - g) / span + 4;
    const bucket = buckets[Math.floor(hue * 3) % 18];
    [r, g, b, 1].forEach((v, k) => { bucket[k] += v * span; });
  }
  const best = buckets.reduce((a, b) => b[3] > a[3] ? b : a);
  return best[3] ? best.slice(0, 3).map(v => Math.round(v / best[3])) : null;
}

/** Paints the light behind the window. Blurred here on 96 x 48 pixels: the same as a CSS filter would cost a whole screen of video memory. */
const sketch = new OffscreenCanvas(96, 48);
function tint(canvas, img) {
  const pen = sketch.getContext('2d', { willReadFrequently: true });
  pen.clearRect(0, 0, 96, 48);
  pen.drawImage(img, 48, 0, 48, 24);
  const { data } = pen.getImageData(48, 0, 48, 24);
  const color = mainColor(data);
  // Dark pictures shine brighter, bright ones less: always the same light behind the text.
  const mean = data.reduce((sum, v, i) => sum + v * [.21, .72, .07, 0][i % 4], 0) / (data.length / 4);
  const lift = Math.max(.4, Math.min(1.3, 54 / (mean + 1))).toFixed(2);
  // Mirrored to the left and down: at its edges the picture goes on in its own colours.
  pen.save();
  pen.scale(-1, 1);
  pen.drawImage(sketch, 48, 0, 48, 24, -48, 0, 48, 24);
  pen.restore();
  pen.save();
  pen.scale(1, -1);
  pen.drawImage(sketch, 0, 0, 96, 24, 0, -48, 96, 24);
  pen.restore();
  const glow = canvas.getContext('2d');
  glow.clearRect(0, 0, 120, 72);
  glow.filter = `blur(${(56 * 120 / (canvas.clientWidth || 2340)).toFixed(2)}px) contrast(.82) saturate(1.4) brightness(${lift})`;
  glow.drawImage(sketch, 12, 12); // room for the blur on every side
  // Same lightness for every game, so text and controls stay readable on it.
  // On the cards only: a change at the root would restyle every element of the window.
  $('fan').style.setProperty('--game', color ? `oklch(from rgb(${color}) .76 clamp(.04, c, .14) h)` : '#9fb0c4');
}

/** A picture and its glow behind the window come and go together. */
function light(node, on) {
  node.classList.toggle('on', on);
  glowOf(node).classList.toggle('on', on);
}
const glowOf = node => $('glow').children[[...$('backdrop').children].indexOf(node)];

let backdropFile = null;
let backdropReady = null; // settled once the picture is on screen
const setBackdrop = g => backdropReady = loadBackdrop(g);
async function loadBackdrop(g) {
  const art = g?.hero ?? g?.cover;
  const file = art ? picture(art, document.querySelector('main').clientWidth) : null;
  if (file === backdropFile) return;
  backdropFile = file;
  const [front, back] = [...$('backdrop').children].sort((a, b) => b.classList.contains('on') - a.classList.contains('on'));
  if (!file) return light(front, false);
  const img = back.firstChild;
  img.src = file;
  try {
    await img.decode();
  } catch {
    if (file !== backdropFile) return;
    if (g.hero && g.cover) return loadBackdrop({ cover: g.cover }); // banner file is gone
    light(front, false);
    return;
  }
  if (file !== backdropFile) return;
  back.classList.toggle('whole', !g.hero); // a cover is upright: show all of it instead of a strip
  tint(glowOf(back), img);
  light(back, true);
  light(front, false);
  setTimeout(() => { if (!front.classList.contains('on')) front.firstChild.removeAttribute('src'); }, 600); // faded out
}

// A bigger window needs a bigger picture.
let grown = 0;
window.addEventListener('resize', () => {
  clearTimeout(grown);
  grown = setTimeout(() => {
    if (!backdropFile || tab) return;
    setBackdrop(games.find(g => g.id === (current ?? focused)));
    if (current) return;
    for (const node of fan.values()) node.remove();
    fan.clear();
    renderFan();
  }, 300);
});

const fanFace = g => el('span', { className: 'face' }, g.cover ? artImg(g.cover, $('fan').offsetHeight / 1.62 * 1.04, { loading: 'eager', draggable: false }) : el('span', { textContent: g.name }));

function fanCard(g) {
  const node = el('button', { className: 'fan-card', oncontextmenu: e => gameMenu(e, games.find(x => x.id === g.id)), onclick: () => g.id === focused ? show(g.id) : focusGame(g.id, true) }, fanFace(g));
  node.cover = g.cover;
  node.onpointermove = e => {
    const r = node.getBoundingClientRect();
    node.style.setProperty('--x', ((e.clientX - r.x) / r.width - .5).toFixed(3));
    node.style.setProperty('--y', ((e.clientY - r.y) / r.height - .5).toFixed(3));
  };
  node.onpointerleave = () => { node.style.removeProperty('--x'); node.style.removeProperty('--y'); };
  return node;
}

function place(node, offset) {
  node.style.setProperty('--o', offset);
  node.style.setProperty('--a', Math.abs(offset));
  node.style.zIndex = 10 - Math.abs(offset);
}

function renderFan(direction = 0) {
  const n = fanGames.length;
  const middle = fanGames.findIndex(g => g.id === focused);
  const wanted = new Map();
  for (let o = -FAN; o <= FAN; o++) {
    // Endless once there are enough games to never show one twice.
    const g = n > 2 * FAN ? fanGames[(middle + o + n) % n] : fanGames[middle + o];
    if (g) wanted.set(g.id, [g, o]);
  }
  for (const [id, node] of fan) {
    if (wanted.has(id)) continue;
    fan.delete(id);
    node.classList.add('out');
    if (direction) place(node, -direction * (FAN + 1));
    setTimeout(() => node.remove(), 400);
  }
  for (const [id, [g, o]] of wanted) {
    let node = fan.get(id);
    if (!node) {
      node = fanCard(g);
      node.classList.add('out');
      place(node, direction ? direction * (FAN + 1) : 0);
      $('fan').append(node);
      node.getBoundingClientRect(); // start position first, so the card travels
      fan.set(id, node);
    }
    if (node.cover !== g.cover) { // arrived later, or chosen anew
      node.firstChild.replaceWith(fanFace(g));
      node.cover = g.cover;
    }
    node.classList.remove('out');
    node.classList.toggle('middle', o === 0);
    node.classList.toggle('foil', g.favorite);
    node.tabIndex = o === 0 ? 0 : -1;
    node.ariaLabel = o === 0 ? t`${g.name}, Spielseite öffnen` : g.name;
    place(node, o);
  }
}

function renderStage() {
  const list = visibleGames().filter(g => !g.missing);
  const recent = g => g.last_played || 0;
  fanGames = [...list].sort((a, b) => recent(b) - recent(a) || byName(a, b));
  $('stage').hidden = !fanGames.length;
  if (!fanGames.length) return setBackdrop(null);
  if (!fanGames.some(g => g.id === focused)) focused = fanGames[0].id;
  renderFan();
  renderFocused();
  renderDaily();
}

let settle = 0;
function renderFocused() {
  const g = fanGames.find(x => x.id === focused);
  setImage($('stageLogo'), g.logo, 400);
  $('stageLogo').alt = g.name;
  $('stageTitle').textContent = g.name;
  $('stageTitle').hidden = !!g.logo;
  $('stageMeta').textContent = [
    systemName(g) ?? SOURCES[g.source],
    g.playtime ? t`${formatTime(g.playtime)} gespielt` : t`Noch nicht gespielt`,
    g.last_played ? t`zuletzt ${day(g.last_played, 'short')}` : '',
  ].filter(Boolean).join(' · ');
  $('stagePlay').lastElementChild.textContent = g.archive ? t`Entpacken` : t`Spielen`;
  // Clicking through quickly should not load every picture on the way.
  clearTimeout(settle);
  settle = setTimeout(() => {
    if (current || tab) return;
    setBackdrop(g);
    preload(g);
  }, backdropFile ? 140 : 0);
}

/** windup: the cards lean back a little before they go. Not in the hand, there they have to follow at once. */
function focusGame(id, windup = false) {
  const from = fanGames.findIndex(g => g.id === focused);
  const to = fanGames.findIndex(g => g.id === id);
  if (to < 0 || from === to) return;
  const n = fanGames.length;
  const step = (to - from + n) % n;
  focused = id;
  $('fan').classList.toggle('windup', windup);
  renderFan(n > 2 * FAN ? (step <= n / 2 ? 1 : -1) : Math.sign(to - from));
  renderFocused();
}

function stepFan(by, windup) {
  const n = fanGames.length;
  const to = fanGames.findIndex(g => g.id === focused) + by;
  const g = n > 2 * FAN ? fanGames[(to + n) % n] : fanGames[to];
  if (g) focusGame(g.id, windup);
}

// The middle card is a toy: grab it, shake it, let it fly. A spring pulls it home and its neighbours sway along.
const toy = { on: false, held: false, x: 0, y: 0, vx: 0, vy: 0, to: [0, 0] };
function swing(now) {
  const dt = Math.min((now - toy.last) / 1000, .032);
  toy.last = now;
  const [stiff, damp] = toy.held ? [420, 26] : [170, 9]; // tight in the hand, loose on the way home
  toy.vx += ((toy.to[0] - toy.x) * stiff - toy.vx * damp) * dt;
  toy.vy += ((toy.to[1] - toy.y) * stiff - toy.vy * damp) * dt;
  toy.x += toy.vx * dt;
  toy.y += toy.vy * dt;
  toy.on = toy.held || Math.hypot(toy.x, toy.y) > .5 || Math.hypot(toy.vx, toy.vy) > 8;
  const style = $('fan').style;
  style.setProperty('--px', toy.on ? `${toy.x.toFixed(1)}px` : '0px');
  style.setProperty('--py', toy.on ? `${toy.y.toFixed(1)}px` : '0px');
  style.setProperty('--pr', toy.on ? `${Math.max(-24, Math.min(24, toy.vx * .012 + toy.x * .02)).toFixed(2)}deg` : '0deg');
  if (toy.on) requestAnimationFrame(swing);
  else $('fan').classList.remove('toy');
}
function pullToy(x, y) {
  const slack = 1 / (1 + Math.hypot(x, y) / 700); // the further out, the harder it pulls
  toy.to = [x * slack, y * slack];
  if (toy.on) return;
  Object.assign(toy, { on: true, x: 0, y: 0, vx: 0, vy: 0, last: performance.now() });
  $('fan').classList.add('toy');
  requestAnimationFrame(swing);
}
function dropToy() {
  toy.held = false;
  toy.to = [0, 0];
}

// The fan follows the hand; a quick throw keeps turning for a few cards.
let drag = null;
let throwing = 0;
$('fan').onpointerdown = e => {
  clearTimeout(throwing);
  if (e.button === 0) drag = { x: e.clientX, last: e.clientX, time: e.timeStamp, speed: 0, moved: false, y: e.clientY, toy: !!e.target.closest('.middle') };
};
$('fan').onpointermove = e => {
  if (!drag) return;
  if (!e.buttons) return $('fan').onpointerup(e); // let go where the window could not see it
  if (!drag.moved) {
    if (Math.hypot(e.clientX - drag.x, drag.toy ? e.clientY - drag.y : 0) < 6) return;
    drag.moved = true;
    $('fan').setPointerCapture(e.pointerId); // from here on it is no click on a card
    $('fan').classList.add('drag');
    toy.held = drag.toy;
  }
  if (drag.toy) return pullToy(e.clientX - drag.x, e.clientY - drag.y);
  drag.speed = (e.clientX - drag.last) / Math.max(e.timeStamp - drag.time, 1);
  [drag.last, drag.time] = [e.clientX, e.timeStamp];
  const width = fan.get(focused).offsetWidth * 1.05;
  let off = (e.clientX - drag.x) / width;
  while (Math.abs(off) > .5) {
    const before = focused;
    stepFan(-Math.sign(off));
    if (before === focused) { // first or last card
      off = Math.sign(off) * .5;
      break;
    }
    drag.x += Math.sign(off) * width;
    off -= Math.sign(off);
  }
  $('fan').style.setProperty('--d', off.toFixed(3));
};
$('fan').onpointerup = $('fan').onpointercancel = e => {
  if (!drag) return;
  const { moved, speed, time, toy: toyed } = drag;
  drag = null;
  $('fan').classList.remove('drag');
  $('fan').style.removeProperty('--d');
  if (toyed) dropToy();
  if (toyed || !moved || e.type === 'pointercancel' || e.timeStamp - time > 80) return;
  const roll = (left, wait) => {
    if (left < 1 || current || tab) return;
    stepFan(-Math.sign(speed));
    throwing = setTimeout(() => roll(left - 1, wait * 1.5), wait);
  };
  roll(Math.min(Math.round(Math.abs(speed) * 1.5), 5), 70);
};

$('fanPrev').onclick = () => stepFan(-1, true);
$('fanNext').onclick = () => stepFan(1, true);
$('stagePlay').onclick = () => {
  const g = games.find(x => x.id === focused);
  if (g.archive) show(g.id);
  else play(g.id, $('stagePlay'));
};
$('stageOpen').onclick = () => show(focused);
document.addEventListener('keydown', e => {
  const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
  if (!by || current || tab || web || e.target.closest('input, select, dialog, [popover]')) return;
  e.preventDefault();
  const onCard = document.activeElement?.classList.contains('fan-card');
  stepFan(by, !e.repeat);
  if (onCard) fan.get(focused).focus();
});
