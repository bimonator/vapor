// State, title bar, sidebar, home view, import and adding games. The game page is in game.js.
const { invoke, convertFileSrc } = window.__TAURI__.core;
const { open } = window.__TAURI__.dialog;
const { listen } = window.__TAURI__.event;
const $ = id => document.getElementById(id);

const SOURCES = { steam: 'Steam', epic: 'Epic Games', gog: 'GOG', ubisoft: 'Ubisoft Connect', rockstar: 'Rockstar Games', ea: 'EA', emulator: t`Emulatoren`, manual: t`Eigene Spiele` };

const SYSTEMS = { switch: 'Nintendo Switch', ps2: 'PlayStation 2', ps3: 'PlayStation 3', gamecube: 'GameCube', wii: 'Wii', wiiu: 'Wii U', ds: 'Nintendo DS', '3ds': 'Nintendo 3DS', gba: 'Game Boy Advance', snes: 'SNES', ps1: 'PlayStation', ps4: 'PlayStation 4', psp: 'PSP', xbox: 'Xbox', xbox360: 'Xbox 360', dreamcast: 'Dreamcast', port: t`PC-Ports und Recomps` };
const systemName = g => SYSTEMS[g.system] ?? g.system;

let games = [];
let current = null; // id of the game whose page is open, null = home
let tab = null; // 'pick', 'news' or 'settings', null = library
let web = null; // start address of the Steam page shown over the launcher
let history = [null];
let at = 0;
const closed = new Set(JSON.parse(localStorage.getItem('closed') ?? '[]')); // collapsed groups of sidebar and grid

const el = (tag, props = {}, ...children) => {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
};

const say = german => {
  const text = tr(german);
  $('status').textContent = text;
  $('propsStatus').textContent = text;
  $('emuStatus').textContent = text;
  $('catStatus').textContent = text;
};

// Every backend call that can fail goes through here so the error is visible.
let lastError = ''; // offered to the bug report
async function run(task, busy = '') {
  say(busy);
  try {
    await task();
    if ($('status').textContent === busy) say('');
  } catch (e) {
    lastError = String(e);
    say(lastError);
  }
}

// Answers from the last visit, also from before a restart: shown at once until the fresh one is there.
const ROOM = 2e6; // characters, the page may keep about 5 million and the settings need some too
const kept = key => { try { return JSON.parse(localStorage.getItem(`kept ${key}`)); } catch { return null; } };
function keep(key, value) {
  const text = JSON.stringify(value) ?? 'null';
  const list = [[key, text.length], ...(kept('list') ?? []).filter(([k]) => k !== key)];
  let used = 0;
  const [fits, old] = [[], []];
  for (const entry of list) (used += entry[1], used <= ROOM ? fits : old).push(entry);
  for (const [k] of old) localStorage.removeItem(`kept ${k}`);
  try {
    if (fits[0]?.[0] === key) localStorage.setItem(`kept ${key}`, text);
    localStorage.setItem('kept list', JSON.stringify(fits));
  } catch { /* no room: then it is loaded again next time */ }
}
/** Paints what is kept, then what `answer` brings if that differs. `failed` only if there was nothing to show. */
function paintTwice(key, answer, still, paint, failed = () => {}) {
  const old = kept(key);
  if (old) paint(old);
  answer.then(now => {
    if (still() && JSON.stringify(now) !== JSON.stringify(old)) paint(now);
    keep(key, now);
  }, () => { if (!old && still()) failed(); });
  return !!old;
}

// Grey shapes in the size of what is coming.
const skeleton = (className, count = 1) => Array.from({ length: count }, () => el('div', { className: `skeleton ${className}`, ariaHidden: 'true' }));

// Moves the marker of a .slider under its chosen button. The leading edge is quick, the trailing edge follows slowly.
function slide(box) {
  const on = box.querySelector('.active, [aria-pressed="true"]');
  box.classList.toggle('unset', !on);
  if (!on?.offsetWidth) return;
  const left = on.offsetLeft;
  box.classList.toggle('back', left < parseFloat(box.style.getPropertyValue('--l') || 0));
  box.style.setProperty('--l', `${left}px`);
  box.style.setProperty('--r', `${box.clientWidth - left - on.offsetWidth}px`);
}

const openLink = url => show(url);
const pageRect = () => {
  const r = document.querySelector('.layout').getBoundingClientRect();
  return [r.x, r.y, r.width, r.height];
};
const byName = (a, b) => a.name.localeCompare(b.name, LANG);
const WIDTHS = [200, 300, 400, 800, 1280, 1920, 2560]; // the same as in thumbs.rs
/** Address of a picture that will be `width` CSS pixels wide: a small copy, because every picture on screen is kept in memory. */
const picture = (file, width) => {
  const fits = WIDTHS.find(w => w >= width * devicePixelRatio);
  return fits ? `http://thumb.localhost/${fits}/${file.split(/[\\/]/).pop()}` : convertFileSrc(file);
};
const artImg = (file, width, props) => el('img', { src: picture(file, width), alt: '', loading: 'lazy', ...props });

/** The library in its fixed parts: every launcher, then the consoles, then own games. Installed games come first. */
function shelves(list) {
  const part = (title, fits) => [title, list.filter(fits).sort((a, b) => a.missing - b.missing)]; // stable: keeps the order inside
  const own = ['emulator', 'manual'];
  return [
    ...Object.keys(SOURCES).filter(key => !own.includes(key)).map(key => part(SOURCES[key], g => g.source === key && !g.system)),
    ...[...new Set(list.map(systemName).filter(Boolean))].sort().map(name => part(name, g => systemName(g) === name)),
    part(SOURCES.manual, g => own.includes(g.source) && !g.system),
  ].filter(([, part]) => part.length);
}
/** "12 von 80" as soon as some of them are not installed. */
const tally = (list, plain = false) => {
  if (plain) return `${list.length}`;
  const here = list.filter(g => !g.missing).length;
  return here === list.length ? `${here}` : t`${here} von ${list.length}`;
};
/** One launcher split into what is here and what is not. Nothing to split: null. */
function halves(title, list) {
  const [here, gone] = [list.filter(g => !g.missing), list.filter(g => g.missing)];
  return here.length && gone.length ? [[t`Installiert`, here, `${title}/here`], [t`Nicht installiert`, gone, `${title}/gone`]] : null;
}
function fold(key) {
  if (!closed.delete(key)) closed.add(key);
  localStorage.setItem('closed', JSON.stringify([...closed]));
  renderSidebar();
  if (!current && !tab) renderGrid();
}

// Only Steam can download. Vapor sends it there and shows how far it is.
let loading = new Map(); // Steam app id -> percent
const asked = new Map(); // Steam app id -> [game, when it was asked for], until Steam starts loading
const PATIENCE = 60000; // Steam may have to start and sign in first
let watching = 0;
let watchUntil = 0;

// Epic and GOG: legendary and gogdl load for Vapor (loader.rs), one game at a time.
let loader = { ready: [], place: '', free: 0, unfinished: [], running: null };
const byVapor = g => g.source !== 'steam' && loader.ready.includes(g.source) && !!g.shop_id;
const loadLoader = async () => { loader = await invoke('loader_state'); paintLoading(); };
const stopLoad = (g, remove) => run(async () => { await invoke('loader_stop', { id: g.id, remove }); await loadLoader(); });
const beginLoad = g => run(async () => {
  await invoke('loader_install', { id: g.id, lang: LANG });
  await loadLoader();
}, t`Bereite ${g.name} vor …`);

function loaderMenu(g, from) {
  const menu = $('installMenu');
  const row = (name, note, onclick, title = '') => el('button', { title, onclick: () => { menu.hidePopover(); onclick(); } },
    el('span', { textContent: name }), el('small', { textContent: note }));
  const drop = () => holdable(el('button', { textContent: t`Abbrechen und löschen` }), () => { menu.hidePopover(); stopLoad(g, true); });
  const elsewhere = () => run(async () => {
    if (await invoke('loader_place')) await beginLoad(g);
  });
  if (loader.running?.id === g.id) menu.replaceChildren(row(t`Anhalten`, t`geht später weiter`, () => stopLoad(g, false)), ...(g.missing ? [el('hr'), drop()] : []));
  else if (loader.unfinished.includes(g.id)) menu.replaceChildren(row(t`Weiter laden`, '', () => beginLoad(g)), el('hr'), drop());
  else menu.replaceChildren(
    el('small', { textContent: t`Installieren auf` }),
    ...(loader.place ? [row(loader.place, t`${gb(loader.free)} frei`, () => beginLoad(g))] : []),
    row(loader.place ? t`Anderer Ordner` : t`Ordner auswählen`, '', elsewhere),
    el('hr'),
    row(g.source === 'epic' ? 'Epic Games Launcher' : 'GOG Galaxy', t`lädt dort`, () => shopInstall(g)));
  menu.showPopover({ source: from });
}
const shopInstall = g => run(async () => {
  await invoke('install_game', { id: g.id, ask: false }); // own games: says which folder is gone
  say(t`${SOURCES[g.source]} übernimmt die Installation. Danach steht das Spiel hier als installiert`);
});

/** Asks where to, below the button that was clicked. With a single library folder there is nothing to ask. */
const install = (g, from) => run(async () => {
  if (g.source !== 'steam') {
    if (!byVapor(g)) return shopInstall(g);
    await loadLoader();
    return loaderMenu(g, from);
  }
  if (loading.has(g.steam_id)) return say(t`Steam lädt noch`);
  const places = await invoke('steam_libraries');
  if (places.length < 2) return startInstall(g);
  const row = (name, note, library, title = '') => el('button', { title, onclick: () => { $('installMenu').hidePopover(); startInstall(g, library); } },
    el('span', { textContent: name }), el('small', { textContent: note }));
  $('installMenu').replaceChildren(
    el('small', { textContent: sizes[g.steam_id] ? t`${gb(sizes[g.steam_id])} installieren auf` : t`Installieren auf` }),
    ...places.map(p => row(t`Laufwerk ${p.path[0]}`, t`${gb(p.free)} frei`, p.index, p.path)),
    el('hr'),
    row(t`Steam-Standard`, t`wie dort eingestellt`));
  $('installMenu').showPopover({ source: from });
});
const startInstall = (g, library) => run(async () => {
  await invoke('install_game', { id: g.id, library, ask: false });
  asked.set(g.steam_id, [g, Date.now()]);
  loading.set(g.steam_id, 0);
  watchUntil = Date.now() + 600000;
  paintLoading();
  clearTimeout(watching);
  watching = setTimeout(watchInstalls, 2000);
});
let sizes = {}; // Steam app id -> bytes the game will take
/** How far a missing game is in percent, null while nobody loads it. */
const loadedPercent = g => (g.source === 'steam' ? loading.get(g.steam_id) : loader.running?.id === g.id ? Math.floor(loader.running.percent) : null) ?? null;
const installText = g => g.source !== 'steam' && g.source !== 'manual'
  ? loadedPercent(g) !== null ? loader.running.percent ? t`Lädt ${loadedPercent(g)} %` : t`Bereitet vor` : loader.unfinished.includes(g.id) ? t`Weiter laden` : t`Installieren`
  : asked.has(g.steam_id) ? t`Steam startet` : loading.has(g.steam_id) ? t`Lädt ${loading.get(g.steam_id)} %` : g.source === 'manual' ? t`Ordner fehlt`
  : t`Installieren` + (sizes[g.steam_id] ? ` · ${gb(sizes[g.steam_id], 10)}` : '');
const loadSizes = () => invoke('install_sizes').then(found => { sizes = found; paintLoading(); }, () => {}); // without Steam there is nothing to install
/** Text and bar of an install button: the button itself runs empty and fills up again while Steam loads. */
function showLoading(button, g) {
  const percent = loadedPercent(g);
  const on = g.missing && percent !== null;
  button.dataset.app = g.missing ? g.id : '';
  button.classList.toggle('loading', on);
  button.style.setProperty('--p', on ? `${percent}%` : '100%');
  if (g.missing) button.querySelector('span').textContent = installText(g);
  return button;
}
function paintLoading() {
  for (const button of document.querySelectorAll('[data-app]')) {
    const g = button.dataset.app && games.find(g => g.id === button.dataset.app);
    if (g) showLoading(button, g);
  }
}
async function watchInstalls() {
  clearTimeout(watching);
  const before = loading;
  const now = new Map((await invoke('downloads')).map(([id, done, total]) => [id, total ? Math.floor(done / total * 100) : 0]));
  if (asked.size) await invoke('sync_installed').then(refresh); // a small game can be there before anyone saw it load
  for (const [id, [g, since]] of asked) {
    if (now.has(id) || !games.some(x => x.id === g.id && x.missing)) asked.delete(id);
    else if (Date.now() - since < PATIENCE) now.set(id, 0);
    else { // terms to accept, no space, signed out: that needs Steam's own window
      asked.delete(id);
      say(t`${g.name}: Steam hat noch eine Frage und öffnet sein Fenster`);
      invoke('install_game', { id: g.id, ask: true }).catch(e => say(String(e)));
    }
  }
  loading = now;
  paintLoading();
  if ([...before.keys()].some(id => !loading.has(id))) poll();
  if (loading.size || Date.now() < watchUntil) watching = setTimeout(watchInstalls, 3000);
}

function visibleGames() {
  const needle = $('filter').value.toLowerCase();
  return games.filter(g => !g.shelved && g.name.toLowerCase().includes(needle) && fits(g, chosen)).sort(byName);
}

function sidebarRow(g) {
  const letter = () => el('span', { className: 'icon', textContent: g.name[0] });
  const face = g.icon ?? g.cover ? artImg(g.icon ?? g.cover, 20, { className: 'icon' }) : letter();
  face.onerror = () => face.replaceWith(letter());
  const recent = Date.now() / 1000 - g.last_played < 14 * 86400;
  const on = running.has(g.id);
  return el('button', {
    className: `row-game${g.id === current ? ' selected' : ''}${recent ? ' recent' : ''}${g.missing ? ' missing' : ''}${on ? ' running' : ''}`,
    title: on ? t`${g.name} läuft` : g.missing ? t`${g.name}, nicht installiert` : recent ? `${g.name}\n${t`In den letzten 14 Tagen gespielt`}` : g.name,
    onclick: () => show(g.id),
    onpointerenter: () => preload(g),
    oncontextmenu: e => gameMenu(e, g),
  }, face, el('span', { textContent: g.name }));
}

function renderSidebar() {
  const found = visibleGames();
  const needle = $('filter').value.toLowerCase();
  const stowed = games.filter(g => g.shelved && g.name.toLowerCase().includes(needle)).sort(byName);
  const group = (title, list, { own = false, key = title, half = false, parts = null, shut = closed.has(key) } = {}) => {
    if (!list.length) return [];
    const button = el('button', {
      className: `group${shut ? ' closed' : ''}${half ? ' half' : ''}`,
      ariaExpanded: String(!shut),
      onclick: () => fold(key),
    }, icon('chevron'), el('span', { textContent: title }), el('small', { textContent: tally(list, half) }));
    const edit = () => el('button', { className: 'dots', ariaLabel: t`Kategorie ${title} bearbeiten`, title: t`Bearbeiten`, onclick: () => editCategory(title) }, icon('dots'));
    const head = own ? el('div', { className: 'group-own' }, button, edit()) : button;
    if (shut) return [head];
    return [head, ...(parts ? parts.flatMap(([name, games, key]) => group(name, games, { key, half: true })) : list.map(sidebarRow))];
  };
  $('list').replaceChildren(
    ...group(t`Favoriten`, found.filter(g => g.favorite)),
    ...categories(found).flatMap(name => group(name, found.filter(g => g.categories.includes(name)), { own: true })),
    ...shelves(found).flatMap(([title, list]) => group(title, list, { parts: halves(title, list) })),
    // Closed until opened, the other way round than the rest.
    ...group(t`Versteckte Spiele`, stowed, { key: 'shelved open', shut: !closed.has('shelved open') && !needle, parts: null }));
}

function card(g) {
  const face = g.cover ? artImg(g.cover, 200, { alt: g.name }) : el('span', { textContent: g.name });
  return el('div', { className: `card${g.missing ? ' missing' : ''}`, onpointerenter: () => preload(g), oncontextmenu: e => gameMenu(e, g) },
    el('button', { className: 'face-btn', title: g.name, onclick: () => show(g.id) }, face),
    ...(g.missing ? [showLoading(el('button', { className: 'install', ariaLabel: t`${g.name} installieren`, onclick: e => install(g, e.currentTarget) }, icon('download'), el('span')), g)] : []),
    el('button', { className: 'dots', ariaLabel: t`Mehr zu ${g.name}`, title: t`Mehr`, onclick: e => gameMenu(e, g) }, icon('dots')));
}

function renderGrid() {
  const key = $('sort').value;
  const all = visibleGames();
  if (key !== 'name') all.sort((a, b) => b[key] - a[key] || byName(a, b));
  const cards = list => el('div', { className: 'grid' }, ...list.map(card));
  const half = ([name, list, key]) => [
    el('button', { className: `group half${closed.has(key) ? ' closed' : ''}`, ariaExpanded: String(!closed.has(key)), onclick: () => fold(key) },
      icon('chevron'), el('span', { textContent: name }), el('small', { textContent: list.length })),
    ...(closed.has(key) ? [] : [cards(list)])];
  $('grid').replaceChildren(...shelves(all).map(([title, list]) => el('section', {},
    el('h3', {}, title, el('small', { textContent: tally(list) })), ...(halves(title, list)?.flatMap(half) ?? [cards(list)]))));
  return all;
}

function renderHome() {
  const all = renderGrid();
  $('allTitle').textContent = filterText();
  $('noHits').hidden = !games.length || all.length > 0;
  $('empty').hidden = games.length > 0;
  if (!tab) renderStage();
}

function renderNav() {
  $('backBtn').disabled = !web && at === 0;
  $('fwdBtn').disabled = !web && at === history.length - 1;
  $('libTab').classList.toggle('active', !web && !tab);
  $('newsTab').classList.toggle('active', !web && tab === 'news');
  $('pickTab').classList.toggle('active', !web && tab === 'pick');
  $('shopTab').classList.toggle('active', !!web?.startsWith('https://store.steampowered.com/'));
  slide(document.querySelector('nav'));
}

function render() {
  if (current && !games.some(g => g.id === current)) current = null;
  $('home').hidden = !!current || !!tab;
  $('page').hidden = !current;
  $('newsPage').hidden = tab !== 'news';
  $('pickPage').hidden = tab !== 'pick';
  $('settingsPage').hidden = $('haze').hidden = tab !== 'settings';
  $('backdrop').hidden = $('glow').hidden = document.querySelector('aside').hidden = !!tab;
  $('homeBtn').classList.toggle('selected', !current);
  renderNav();
  const shown = games.filter(g => !g.shelved);
  $('count').textContent = shown.some(g => g.missing) ? t`${tally(shown)} Spielen installiert` : t`${tally(shown)} Spiele`;
  renderFilter();
  renderSidebar();
  if (current) renderPage();
  else renderHome();
}

let seen = '';
async function refresh() {
  const next = await invoke('load_games');
  const now = JSON.stringify(next);
  if (now === seen) return; // looked again and nothing is new: leave hundreds of covers alone
  seen = now;
  games = next;
  render();
}

/** Shows a change at once: `change` gets every game and returns it, a changed copy, or null. If the backend refuses, the refresh takes it back. */
async function ahead(change, task) {
  games = games.map(change).filter(Boolean);
  seen = JSON.stringify(games);
  render();
  try { await task(); } finally { await refresh(); }
}

// Games that run right now (running.rs).
let running = new Set();
function setRunning(ids) {
  running = new Set(ids);
  renderSidebar();
  if (current) showRunning();
}
listen('running', ({ payload }) => setRunning(payload));

const stopGame = g => run(async () => {
  if (!await confirm(t`${g.name} beenden? Nicht gespeicherter Fortschritt geht verloren.`)) return;
  say(t`Beende ${g.name} …`);
  await invoke('stop_game', { id: g.id });
  say(t`${g.name} ist beendet`);
});

// A history entry is a game id, null for home, 'pick', 'news', 'settings', or the address of a Steam page.
function goTo(entry) {
  say('');
  finished = null;
  web = entry?.startsWith('https://') ? entry : null;
  if (web) {
    renderNav();
    run(() => invoke('web_open', { url: web, rect: pageRect() }));
    return;
  }
  run(() => invoke('web_close'));
  const before = current;
  tab = ['pick', 'news', 'settings'].includes(entry) ? entry : null;
  current = tab ? null : entry;
  morph(before, () => {
    render();
    document.querySelector('main').scrollTop = 0;
  });
  if (current) loadExtras();
  if (tab === 'news') loadFeed();
  if (tab === 'pick') renderPick();
  // Pages nobody looks at do not need to keep their pictures.
  else clearWall();
  if (tab !== 'news') $('feed').replaceChildren();
  if (!current) for (const id of ['featured', 'news', 'achPanel']) $(id).replaceChildren();
  if (tab === 'settings') loadSettings();
}

// The clicked card opens up into the banner of the game page, going home folds the banner back into its card.
function morph(before, change) {
  const card = current ? !before && document.activeElement?.closest('.card, .fan-card') : before && !tab;
  if (!card || matchMedia('(prefers-reduced-motion: reduce)').matches) return change();
  const from = current ? card : $('backdrop');
  let to = null;
  from.style.viewTransitionName = 'game';
  const move = document.startViewTransition(async () => {
    from.style.viewTransitionName = '';
    change();
    await Promise.race([backdropReady, new Promise(done => setTimeout(done, 200))]);
    to = current ? $('backdrop') : fan.get(focused);
    if (to) to.style.viewTransitionName = 'game';
  });
  move.ready.catch(() => {}); // skipped because the next one started
  move.finished.finally(() => { if (to) to.style.viewTransitionName = ''; });
}

function show(entry) {
  if (entry !== history[at]) {
    history = [...history.slice(0, at + 1), entry];
    at++;
  }
  goTo(entry);
}

$('backBtn').onclick = () => run(async () => {
  if (web && await invoke('web_back')) return;
  if (at > 0) goTo(history[--at]);
});
$('fwdBtn').onclick = () => {
  if (at < history.length - 1) goTo(history[++at]);
  else if (web) run(() => invoke('web_forward'));
};
$('homeBtn').onclick = $('libTab').onclick = () => show(null);
$('newsTab').onclick = () => show('news');
$('filter').oninput = () => { renderSidebar(); if (!current) renderHome(); };
$('filter').onkeydown = e => { if (e.key === 'Escape' && !e.target.value) e.target.blur(); };
window.addEventListener('keydown', e => {
  if (!e.ctrlKey || e.key.toLowerCase() !== 'f' || document.querySelector('dialog[open]')) return;
  e.preventDefault(); // not the search of the browser inside
  if (document.querySelector('aside').hidden) show(null);
  $('filter').focus();
});
$('sort').onchange = renderHome;
for (const popup of document.querySelectorAll('[popover]')) {
  // Filters stay open, so several can be set.
  popup.onclick = e => e.target.closest('button:not(.chip)') && popup.hidePopover();
  popup.addEventListener('toggle', e => web && run(() => invoke('web_visible', { on: e.newState !== 'open' })));
}
window.addEventListener('resize', () => web && run(() => invoke('web_bounds', { rect: pageRect() })));
// Nothing moves while a game is in front, and the webview gives its memory back: then, and whenever nobody has touched Vapor for a moment.
const DOZE = 5000;
let dozing = false;
let doze = 0;
function setDozing(on) {
  clearTimeout(doze);
  if (!on) doze = setTimeout(setDozing, DOZE, true);
  if (on === dozing) return;
  dozing = on;
  invoke('thrifty', { on }).catch(() => {});
}
setDozing(false);
for (const type of ['pointermove', 'pointerdown', 'keydown', 'wheel']) window.addEventListener(type, () => setDozing(false), { passive: true });
window.addEventListener('focus', () => { document.body.classList.remove('away'); setDozing(false); });
window.addEventListener('blur', () => { document.body.classList.add('away'); setDozing(true); });

/** A button that deletes. It has to be held until the red has filled it, let go early and the red runs back. */
const HOLD = 900;
function holdable(button, task) {
  const words = button.textContent.trim();
  const label = el('span', { textContent: words });
  button.replaceChildren(label);
  button.classList.add('hold');
  let timer = 0;
  let hint = 0;
  const stop = () => { clearTimeout(timer); timer = 0; button.classList.remove('holding'); };
  const start = () => {
    if (timer) return;
    clearTimeout(hint);
    button.style.minWidth = `${button.offsetWidth}px`;
    label.textContent = words;
    button.classList.add('holding');
    timer = setTimeout(() => { stop(); task(); }, HOLD);
  };
  const early = () => {
    if (!timer) return;
    stop();
    label.textContent = t`Gedrückt halten`;
    hint = setTimeout(() => { label.textContent = words; }, 1600);
  };
  button.onpointerdown = e => { if (e.button === 0) start(); };
  button.onpointerup = button.onpointerleave = button.onpointercancel = button.onblur = button.onkeyup = early;
  button.onkeydown = e => {
    if (![' ', 'Enter'].includes(e.key)) return;
    e.preventDefault();
    if (!e.repeat) start();
  };
  button.onclick = async e => {
    e.preventDefault();
    e.stopPropagation(); // a menu around it stays open
    // A screen reader can only click. The dialog plugin makes confirm() a promise, without await it would always be a yes.
    if (!e.detail && await confirm(`${words}?`)) task();
  };
  return button;
}

// --- window ---
const appWindow = window.__TAURI__.window.getCurrentWindow();
$('minBtn').onclick = () => appWindow.minimize();
$('maxBtn').onclick = () => appWindow.toggleMaximize();
$('quitBtn').onclick = $('exitBtn').onclick = () => appWindow.close();
document.fonts.ready.then(renderNav);
// Only sent while Vapor moves, packs or loads a game (lib.rs).
let asking = false;
listen('closing', async () => {
  if (asking) return;
  asking = true;
  const sure = await confirm(t`Vapor arbeitet noch an deinen Spielen. Wirklich beenden? Downloads und Verkleinern gehen beim nächsten Mal weiter, Verschieben oder Packen beginnt von vorn.`).catch(() => true);
  asking = false;
  if (sure) appWindow.destroy();
});
const maxIcon = async () => {
  const on = await appWindow.isMaximized();
  $('maxBtn').firstElementChild.firstElementChild.setAttribute('href', on ? '#i-restore' : '#i-max');
  $('maxBtn').ariaLabel = on ? t`Verkleinern` : t`Maximieren`;
};
appWindow.onResized(maxIcon);
maxIcon();

// --- import and add ---
let importing = false;

async function importAll() {
  if (importing) return;
  importing = true;
  await run(async () => {
    const own = await invoke('scan_folder').catch(() => 0); // the launchers are read all the same
    const n = own + await invoke('import_games');
    await refresh();
    loadSizes();
    say(n ? t`${n} Spiele importiert.` : '');
  }, t`Lese Bibliotheken …`);
  importing = false;
}
$('menuImport').onclick = importAll;

/** New games in the user's own folder join by themselves, the import then fetches their pictures. */
const lookIntoFolder = () => invoke('scan_folder').then(n => { if (n) importAll(); });


const SKIP_DIRS = /^(bin|binaries|win32|win64|x64|x86|game|shipping)$/i;

function guessName(path) {
  const parts = path.split(/[\\/]/);
  const stem = parts.pop().replace(/\.exe$/i, '');
  const dir = parts.reverse().find(p => !SKIP_DIRS.test(p));
  const generic = !dir || /^(downloads|desktop|games|spiele|program files.*|[a-z]:)$/i.test(dir);
  return generic ? stem : dir;
}

const addFile = (path, system = null, name = guessName(path)) => run(async () => {
  const game = await invoke('add_game', { name, path, system });
  await refresh();
  show(game.id);
  openProps();
  await search(true);
});

$('addBtn').onclick = $('menuAdd').onclick = () => run(async () => {
  const path = await open({ filters: [{ name: t`Programm`, extensions: ['exe'] }] });
  if (path) await addFile(path);
});

listen('loader', ({ payload: now }) => {
  const name = games.find(g => g.id === now.id)?.name ?? '';
  if (now.done) return void run(async () => {
    await refresh();
    await loadLoader();
    if (now.error) throw t`${name}: ${tr(now.error)}`;
    say(games.find(g => g.id === now.id)?.missing ? '' : t`${name} ist bereit`);
  });
  loader.running = now;
  paintLoading();
  say(t`${name}: ${Math.floor(now.percent)} %, ${now.speed.toLocaleString(LOCALE, { maximumFractionDigits: 1 })} MB/s, noch ${formatTime(Math.max(60, now.left))}`);
});
loadLoader().catch(() => {}); // without it the shops' launchers install
// Not through run(): a refresh in the background must not wipe the message on screen.
listen('games-changed', () => refresh().catch(e => say(String(e))));
listen('tauri://drag-drop', async e => {
  for (const path of e.payload.paths.filter(p => /\.exe$/i.test(p))) await addFile(path);
});

for (const button of document.querySelectorAll('[data-shop]')) button.onclick = () => {
  $('mShops').hidePopover();
  openArticle(button.dataset.shop); // Steam in Vapor, the others in the browser
};
$('githubBtn').onclick = () => run(() => invoke('open_repo', { releases: false }));
let update = null; // version waiting on GitHub
const ramp = (t, from, to) => { const x = Math.max(0, Math.min(1, (t - from) / (to - from))); return x * x * (3 - 2 * x); };

/** The update arrow as a path. curl 0 = straight down, 1 = the open ring of a loading screen, its tip is gone. */
function arrowPath(curl, spin) {
  const STEPS = 48;
  const length = 11 + 27 * curl;
  let heading = Math.PI / 2 + spin; // walks from the tip backwards
  let [x, y] = [0, 0];
  const points = [[x, y]];
  for (let i = 0; i < STEPS; i++) {
    heading -= curl * 4.7 / STEPS; // 4.7 of 6.28: a quarter stays open
    x -= Math.cos(heading) * length / STEPS;
    y -= Math.sin(heading) * length / STEPS;
    points.push([x, y]);
  }
  // The arrow turns around its middle, the ring around its centre.
  const middle = i => points.reduce((sum, p) => sum + p[i], 0) / points.length;
  const radius = curl ? length / (curl * 4.7) : 0;
  const ring = [-Math.sin(Math.PI / 2 + spin) * radius, Math.cos(Math.PI / 2 + spin) * radius];
  const mix = ramp(curl, .5, 1);
  const [dx, dy] = [12 - middle(0) * (1 - mix) - (mix && ring[0] * mix), 9.5 + 2.5 * curl - middle(1) * (1 - mix) - (mix && ring[1] * mix)];
  const at = (px, py) => `${(px + dx).toFixed(2)} ${(py + dy).toFixed(2)}`;
  const barb = side => {
    const a = Math.PI / 2 + spin + side * Math.PI * .75;
    const size = 7.07 * (1 - ramp(curl, 0, .7));
    return at(Math.cos(a) * size, Math.sin(a) * size);
  };
  return `M${points.map(p => at(...p)).join('L')}M${barb(1)}L${at(0, 0)}L${barb(-1)}`;
}

// While the pointer rests on it or Vapor looks for an update, the arrow is a turning ring.
const updateRing = { hover: false, busy: false, running: false, curl: 0, spin: 0 };
function turnRing() {
  const ring = updateRing;
  if (ring.running || reducedMotion.matches) return;
  ring.running = true;
  let last = performance.now();
  const step = now => {
    const dt = Math.min(now - last, 50);
    last = now;
    const on = ring.hover || ring.busy;
    ring.curl = Math.max(0, Math.min(1, ring.curl + (on ? dt : -dt) / 320));
    ring.spin = (ring.spin + dt / 900) % 1; // turns
    // Unrolls into the direction it came from: the spin fades with the curl.
    $('updateBtn').querySelector('.tip').setAttribute('d', arrowPath(ramp(ring.curl, 0, 1), ring.spin * Math.PI * 2 * ramp(ring.curl, .4, 1)));
    $('updateBtn').querySelector('.floor').setAttribute('d', `M${4 + 8 * ramp(ring.curl, 0, .6)} 20H${20 - 8 * ramp(ring.curl, 0, .6)}`);
    $('updateBtn').querySelector('.floor').style.opacity = 1 - ramp(ring.curl, .3, .6);
    if (on || ring.curl > 0) return requestAnimationFrame(step);
    ring.running = false;
    ring.spin = 0;
  };
  requestAnimationFrame(step);
}
$('updateBtn').onpointerenter = $('updateBtn').onfocus = () => { updateRing.hover = true; turnRing(); };
$('updateBtn').onpointerleave = $('updateBtn').onblur = () => { updateRing.hover = false; };
$('updateBtn').onclick = () => run(async () => {
  if (update) return installUpdate();
  $('updateBtn').disabled = updateRing.busy = true;
  turnRing();
  try {
    await lookForUpdate();
  } finally {
    $('updateBtn').disabled = updateRing.busy = false;
  }
  if (!update) say(t`Vapor ist aktuell`);
}, t`Suche nach Update …`);
const updateLabel = text => { $('updateBtn').lastElementChild.textContent = text; };
/** Vapor swaps itself and starts again. If that does not work, the page with the download is offered. */
async function installUpdate() {
  $('updateBtn').disabled = updateRing.busy = true;
  turnRing();
  say(t`Vapor lädt Version ${update} und startet dann neu. Bibliothek und Einstellungen bleiben`);
  localStorage.setItem('updated', update);
  try {
    await invoke('install_update');
  } catch (e) {
    localStorage.removeItem('updated');
    $('updateBtn').disabled = updateRing.busy = false;
    updateLabel(t`${update} laden`);
    lastError = String(e);
    say(lastError);
    if (!/danach aktualisieren$/.test(e) && await confirm(t`${tr(lastError)}. Stattdessen die Seite mit dem Download öffnen?`)) await invoke('open_repo', { releases: true });
  }
}
listen('update-progress', ({ payload }) => updateLabel(`${payload} %`));
/** Once after an update, when the first import no longer uses the status line. */
async function greetUpdate() {
  const wanted = localStorage.getItem('updated');
  if (!wanted) return;
  localStorage.removeItem('updated');
  if (await window.__TAURI__.app.getVersion() === wanted) say(t`Vapor ist jetzt auf Version ${wanted}`);
}
async function lookForUpdate() {
  update = await invoke('check_update');
  if (!update) return;
  $('updateBtn').classList.add('ready');
  updateLabel(t`${update} laden`);
  $('updateBtn').title = t`Lädt Version ${update} und startet Vapor neu`;
  say(t`Version ${update} ist da`);
}
// Unasked and silent: being offline is no news. Once a day for those who never close Vapor.
const updateQuietly = () => update || lookForUpdate().catch(() => {});
updateQuietly();
setInterval(updateQuietly, 86400000);
