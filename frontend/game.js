// Game page: banner, play bar, news, achievements, properties dialog.

const currentGame = () => games.find(g => g.id === current);
const icon = name => {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  const use = document.createElementNS('http://www.w3.org/2000/svg', 'use');
  use.setAttribute('href', `#i-${name}`);
  svg.append(use);
  return svg;
};

const day = (secs, month = 'long') => new Date(secs * 1000).toLocaleDateString(LOCALE, { day: 'numeric', month, year: 'numeric' });

function formatTime(secs) {
  if (secs < 3600) return t`${Math.floor(secs / 60)} Minuten`;
  if (Math.round(secs / 360) === 10) return t`1 Stunde`;
  return t`${(secs / 3600).toLocaleString(LOCALE, { maximumFractionDigits: 1 })} Stunden`;
}

function setImage(img, file, width) {
  img.hidden = !file;
  if (!file) return img.removeAttribute('src');
  const src = picture(file, width);
  if (img.getAttribute('src') !== src) img.src = src;
}

const LINKS = [
  [t`Shopseite`, id => `https://store.steampowered.com/app/${id}`],
  [t`Communityhub`, id => `https://steamcommunity.com/app/${id}`],
  [t`Diskussionen`, id => `https://steamcommunity.com/app/${id}/discussions/`],
  ['Guides', id => `https://steamcommunity.com/app/${id}/guides/`],
  ['PCGamingWiki', id => `https://www.pcgamingwiki.com/api/appid.php?appid=${id}`],
  ['Reddit', (_, name) => `https://www.reddit.com/search/?q=${encodeURIComponent(`"${name}"`)}`],
  ['SteamDB', id => `https://steamdb.info/app/${id}/`],
];

function renderPage() {
  const g = currentGame();
  focused = g.id; // going back finds the same card in the middle
  setBackdrop(g);
  setImage($('logo'), g.logo, 400);
  $('title').textContent = g.name;
  $('title').hidden = !!g.logo;
  $('lastPlayed').textContent = g.last_played ? day(g.last_played, 'short') : t`Nie`;
  $('playtime').textContent = formatTime(g.playtime);
  $('playBtn').lastElementChild.textContent = g.archive ? t`Entpacken` : t`Spielen`;
  showLoading($('playBtn'), g);
  showRunning();
  $('playBtn').querySelector('use').setAttribute('href', g.missing ? '#i-download' : '#i-play');
  $('favBtn').classList.toggle('on', g.favorite);
  $('storeBtn').hidden = !g.steam_id;
  $('links').hidden = !g.steam_id;
  $('links').replaceChildren(...LINKS.map(([text, url]) =>
    el('button', { textContent: text, onclick: () => (text === 'SteamDB' ? openArticle : openLink)(url(g.steam_id, g.name)) })));
  renderPad();
  renderGoals(g);
  const rows = [[t`Konsole`, systemName(g)], ['Launcher', g.source === 'emulator' ? emuName(g) : SOURCES[g.source]], [g.source === 'emulator' ? t`Spieldatei` : t`Ordner`, g.dir || g.path]];
  $('info').replaceChildren(...rows.filter(r => r[1]).flatMap(([k, v]) => [el('dt', { textContent: k }), el('dd', { textContent: v })]));
}

/** While the game runs the play button says so, and the one beside it ends the game. */
function showRunning() {
  const g = currentGame();
  if (!g || g.missing) return $('stopBtn').hidden = true;
  const on = running.has(g.id);
  $('stopBtn').hidden = !on;
  $('playBtn').disabled = on;
  $('playBtn').classList.toggle('running', on);
  $('playBtn').lastElementChild.textContent = on ? t`Läuft` : g.archive ? t`Entpacken` : t`Spielen`;
}
$('stopBtn').onclick = () => stopGame(currentGame());

// --- news and achievements ---

const cache = { news: new Map(), achievements: new Map() }; // game id -> promise

function fetchExtra(kind, id) {
  const known = cache[kind];
  if (!known.has(id)) {
    const answer = invoke(kind, { id, lang: LANG, country: FEED_COUNTRY });
    known.set(id, answer);
    answer.catch(() => known.delete(id)); // asked again next time
    setTimeout(() => known.get(id) === answer && known.delete(id), 15 * 60000); // Vapor can stay open for days
    if (known.size > 30) known.delete(known.keys().next().value);
  }
  return known.get(id);
}

// The pointer rests on a game: its page is fetched before the click. Not the prices, CheapShark blocks who asks too often.
let resting = 0;
function preload(g) {
  clearTimeout(resting);
  resting = setTimeout(() => {
    fetchExtra('achievements', g.id).catch(() => {});
    fetchExtra('news', g.id).then(list => { if (list[0]?.image) new Image().src = list[0].image; }, () => {});
    if (g.hero) new Image().src = picture(g.hero, document.querySelector('main').clientWidth);
    if (g.logo) new Image().src = picture(g.logo, 400);
  }, 80);
}

async function loadExtras() {
  const id = current;
  const note = (title, text) => [el('h3', { textContent: title }), el('div', { className: 'panel muted', textContent: text })];
  $('featured').replaceChildren();
  $('achStat').hidden = $('updateStat').hidden = true;
  renderRelease(currentGame().released);
  if (!currentGame().released) invoke('released', { id }).then(at => id === current && renderRelease(at), () => {}); // offline: next time
  $('market').replaceChildren();
  lookForPads().catch(() => {});
  const still = () => id === current;
  $('shots').hidden = true;
  loadShots();
  paintTwice(`market ${id} ${LANG}`, invoke('market', { id, lang: LANG, country: FEED_COUNTRY }), still, renderMarket); // no numbers, no panel
  loadStorage();
  // Games that are not installed arrive with a cover only.
  if (currentGame().missing) invoke('complete_art', { id }).then(refresh).catch(() => {});
  if (!paintTwice(`news ${id} ${LANG}`, fetchExtra('news', id), still, renderNews,
    () => $('news').replaceChildren(...note(t`Neuigkeiten und Updates`, t`Neuigkeiten konnten nicht geladen werden.`)))) $('news').replaceChildren(...skeleton('news-line', 4));
  if (!paintTwice(`achievements ${id} ${LANG}`, fetchExtra('achievements', id), still, renderAchievements,
    () => $('achPanel').replaceChildren(...note(t`Errungenschaften`, t`Errungenschaften konnten nicht geladen werden.`)))) $('achPanel').replaceChildren(...skeleton('panel-block'));
}

/** When the game came out, and how long ago that was. */
function renderRelease(at) {
  $('releaseStat').hidden = !at;
  if (!at) return;
  const years = Math.floor((Date.now() / 1000 - at) / (365.25 * 86400));
  $('releaseText').textContent = years < 1 ? t`Erschienen` : years === 1 ? t`Vor 1 Jahr erschienen` : t`Vor ${years} Jahren erschienen`;
  $('release').textContent = day(at, 'short');
}

const newsKind = n => n.patch ? t`Update / Patchnotizen` : t`Neuigkeiten`;

// Never an empty box: the event's picture, else the game's banner, else an icon.
function newsImage(n, fallback) {
  const spare = () => fallback ? artImg(fallback, 320, { className: 'thumb' }) : el('span', { className: 'thumb' }, icon(n.patch ? 'wrench' : 'info'));
  if (!n.image) return spare();
  const img = el('img', { src: n.image, alt: '', loading: 'lazy', className: 'thumb' });
  img.onerror = () => img.replaceWith(spare());
  return img;
}

function newsItem(n, fallback) {
  return el('details', { className: 'news' },
    el('summary', {},
      newsImage(n, fallback),
      el('span', {},
        el('small', { textContent: newsKind(n) }),
        el('strong', { textContent: n.title }),
        el('span', { className: 'excerpt', textContent: n.text.slice(0, 220) }))),
    el('div', { className: 'full', textContent: n.text }),
    el('button', { textContent: t`Auf Steam ansehen`, onclick: () => openLink(n.url) }));
}

function renderNews(list) {
  const g = currentGame();
  const patch = list.find(n => n.patch);
  $('updateStat').hidden = !patch;
  if (patch) $('lastUpdate').textContent = day(patch.date, 'short');
  const [first, ...rest] = list;
  $('featured').replaceChildren(...(first ? [el('div', { className: 'featured' },
    el('h3', { textContent: t`Neueste Meldung` }), withClip(newsItem(first, g.hero), g.steam_id, '.thumb'))] : []));
  $('news').replaceChildren(...(list.length
    ? rest.flatMap(n => [el('h3', { textContent: day(n.date) }), newsItem(n, g.hero)])
    : [el('h3', { textContent: t`Neuigkeiten und Updates` }), el('div', { className: 'panel muted', textContent: t`Keine Neuigkeiten zu diesem Spiel gefunden.` })]));
}

// --- screenshots: F12 in the game (shots.rs), Steam's own for Steam games ---

let shots = [];
let shotAt = 0;

async function loadShots() {
  const id = current;
  if (!id) return;
  const list = await invoke('shots', { id }).catch(() => []); // no Steam, no folder: no panel
  if (id !== current) return;
  shots = list;
  $('shots').hidden = !list.length;
  $('shotRow').replaceChildren(...list.slice(0, 8).map((s, i) => el('button', { ariaLabel: t`Screenshot vom ${day(s.taken)}`, onclick: () => showShot(i) },
    el('img', { src: convertFileSrc(s.thumb), alt: '', loading: 'lazy' }))));
}

function showShot(i) {
  shotAt = Math.max(0, Math.min(shots.length - 1, i));
  const shot = shots[shotAt];
  $('shotBig').src = convertFileSrc(shot.full);
  $('shotWhen').textContent = `${day(shot.taken)} · ${shotAt + 1}/${shots.length}`;
  $('shotPrev').disabled = shotAt === 0;
  $('shotNext').disabled = shotAt === shots.length - 1;
  if (!$('shotView').open) $('shotView').showModal();
}

$('shotPrev').onclick = () => showShot(shotAt - 1);
$('shotNext').onclick = () => showShot(shotAt + 1);
$('shotView').onkeydown = e => ({ ArrowLeft: () => showShot(shotAt - 1), ArrowRight: () => showShot(shotAt + 1) })[e.key]?.();
$('shotView').onclose = () => $('shotBig').removeAttribute('src'); // a full picture is big, do not keep it
$('shotFolder').onclick = () => run(() => invoke('shots_open', { id: current }));
listen('shots-changed', ({ payload }) => payload === current && loadShots());
window.addEventListener('focus', loadShots); // Steam writes its pictures without telling
invoke('shot_words', { saved: t`Screenshot gespeichert`, failed: t`Screenshot fehlgeschlagen` });

// --- both columns on the same lines ---

/** Heights of the boxes on the left and on the right, in: out how much each has to grow so that rows begin and end together.
    A row takes as many boxes of the shorter side as fit best next to the taller one. */
function rows(left, right) {
  const sides = [left, right].map(list => ({ list, more: list.map(() => 0), next: 0, from: 0, sum: 0 }));
  const take = side => { side.sum += side.list[side.next++]; };
  while (sides.every(s => s.next < s.list.length)) {
    for (const side of sides) { side.from = side.next; side.sum = 0; take(side); }
    for (;;) {
      const [low, high] = [...sides].sort((a, b) => a.sum - b.sum);
      const gap = high.sum - low.sum;
      const ended = low.next === low.list.length;
      if (!ended && Math.abs(gap - low.list[low.next]) < gap) { take(low); continue; }
      // Nothing comes below the last box, so it does not have to reach down next to a very long one.
      if (ended && gap > 120) break;
      const count = low.next - low.from;
      for (let i = 0; i < count; i++) low.more[low.from + i] = gap / count;
      break;
    }
  }
  return sides.map(s => s.more);
}

const oneColumn = matchMedia('(max-width: 1100px)'); // as in styles.css
function alignColumns() {
  if (!current) return;
  const HEAD = 52; // heading above every box with its margins
  const sides = [...document.querySelectorAll('.columns > div')].map(side => [...side.querySelectorAll('.news, .panel')].filter(box => box.offsetHeight)); // the hidden ones out
  const grown = box => parseFloat(box.style.getPropertyValue('--more')) || 0;
  const more = oneColumn.matches ? sides.map(side => side.map(() => 0)) : rows(...sides.map(side => side.map(box => box.getBoundingClientRect().height - grown(box) + HEAD)));
  sides.forEach((side, s) => side.forEach((box, i) => { if (Math.abs(grown(box) - more[s][i]) > .1) box.style.setProperty('--more', `${more[s][i]}px`); }));
}
let aligning = 0;
const columnsWatch = new ResizeObserver(() => { cancelAnimationFrame(aligning); aligning = requestAnimationFrame(alignColumns); });
for (const part of document.querySelectorAll('.columns > div > :not(h3, #world)')) columnsWatch.observe(part);

const secret = a => a.hidden && a.unlocked == null;
const badge = (a, locked) => el('img', {
  src: locked ? a.icon_gray : a.icon,
  alt: secret(a) ? t`Verborgene Errungenschaft` : a.name,
  title: secret(a) ? t`Verborgene Errungenschaft` : `${a.name}\n${a.desc}`,
  loading: 'lazy',
});

function badges(list, locked, max = 16) {
  const more = list.length > max ? [el('span', { textContent: `+${list.length - max}` })] : [];
  return el('div', { className: 'badges' }, ...list.slice(0, max).map(a => badge(a, locked)), ...more);
}

const percent = a => t`${a.percent.toLocaleString(LOCALE, { maximumFractionDigits: 1 })} % der Spieler`;

// Vapor's own achievements, from what it counts itself. They work for every game, also on emulators.
const GOALS = [['starts', 1], ['starts', 10], ['starts', 50], ['hours', 1], ['hours', 10], ['hours', 50], ['hours', 100]];
function goals(g) {
  const have = { starts: Math.max(g.starts, g.playtime ? 1 : 0), hours: g.playtime / 3600 };
  return GOALS.map(([kind, goal]) => ({ kind, goal, share: Math.min(1, have[kind] / goal) }));
}
const goalName = ({ kind, goal }) => goal === 1 ? { starts: t`Erster Start`, hours: t`1 Stunde` }[kind]
  : { starts: t`${goal} Starts`, hours: t`${goal} Stunden` }[kind];

function renderGoals(g) {
  const list = goals(g);
  const next = list.filter(x => x.share < 1).sort((a, b) => b.share - a.share)[0];
  const fill = el('i');
  if (next) fill.style.width = `${next.share * 100}%`;
  $('goals').replaceChildren(el('h3', { textContent: t`Vapor-Erfolge` }), el('div', { className: 'panel' },
    el('ul', { className: 'goals' }, ...list.map(x => el('li', { className: x.share === 1 ? 'done' : '' }, icon(x.share === 1 ? 'check' : 'medal'), el('span', { textContent: goalName(x) })))),
    ...(next ? [el('small', { textContent: t`Als Nächstes: ${goalName(next)}` }), el('i', { className: 'bar' }, fill)] : [])));
}

function renderAchievements({ tracked, list: all }) {
  const { ticked } = currentGame();
  // Vapor cannot look into a game: without Steam the user ticks them off, 0 = no date.
  const list = tracked ? all : all.map(a => ({ ...a, unlocked: ticked.includes(a.id) ? 0 : null }));
  const known = tracked || list.some(a => a.unlocked != null);
  $('achPanel').replaceChildren();
  $('achStat').hidden = !list.length;
  if (!list.length) return;
  const done = list.filter(a => a.unlocked != null).sort((a, b) => b.unlocked - a.unlocked);
  const open = list.filter(a => a.unlocked == null).sort((a, b) => b.percent - a.percent);
  const share = Math.round(done.length / list.length * 100);
  $('achCount').textContent = known ? `${done.length}/${list.length}` : `${list.length}`;
  $('achBar').parentElement.hidden = !known;
  $('achBar').style.width = `${share}%`;

  const fill = el('i');
  fill.style.width = `${share}%`;
  const body = [];
  if (known) {
    body.push(el('div', { textContent: t`Freigeschaltet: ${done.length}/${list.length} (${share} %)` }), el('i', { className: 'bar' }, fill));
    if (done.length) {
      const [last, ...others] = done;
      body.push(el('div', { className: 'last' }, badge(last),
        el('span', {}, el('strong', { textContent: last.name }), el('small', { textContent: last.desc }),
          el('small', { textContent: last.unlocked ? t`Freigeschaltet am ${day(last.unlocked)}` : '' }))));
      body.push(badges(others, false));
    }
    if (open.length) body.push(el('small', { textContent: t`Ausstehende Errungenschaften` }), badges(open, true));
  } else {
    body.push(el('div', { textContent: t`${list.length} Errungenschaften möglich` }),
      badges(open, false, 32));
  }
  if (!tracked) body.push(el('small', { textContent: t`Außerhalb von Steam hakst du unter „Alle anzeigen“ selbst ab` }));
  body.push(el('button', { textContent: t`Alle anzeigen`, onclick: () => {
    $('achList').replaceChildren(...[...done, ...open].map(a => el('li', { className: known && a.unlocked == null ? 'locked' : '' },
      badge(a, known && a.unlocked == null),
      el('span', {},
        el('strong', { textContent: secret(a) ? t`Verborgene Errungenschaft` : a.name }),
        el('small', { textContent: secret(a) ? '' : a.desc }),
        el('small', { textContent: a.unlocked ? t`Freigeschaltet am ${day(a.unlocked)} · ${percent(a)}` : percent(a) })),
      ...(tracked || !a.id ? [] : [tickBox(a)]))));
    $('achAll').showModal();
  } }));
  $('achPanel').append(el('h3', { textContent: t`Errungenschaften` }), el('div', { className: 'panel' }, ...body));
}

function tickBox(a) {
  const id = current;
  const box = el('input', { type: 'checkbox', checked: a.unlocked != null, ariaLabel: t`${a.name} geschafft`, onchange: () => run(async () => {
    await invoke('tick', { id, achievement: a.id, on: box.checked });
    await refresh();
    if (id === current) renderAchievements(await fetchExtra('achievements', id));
  }) });
  return box;
}

// Steam writes new unlocks to disk while playing: look again when the window is used and once a minute.
async function refreshAchievements() {
  const id = current;
  if (currentGame()?.source !== 'steam') return;
  const before = JSON.stringify(await cache.achievements.get(id)?.catch(() => null));
  cache.achievements.delete(id);
  const data = await fetchExtra('achievements', id);
  if (id === current && JSON.stringify(data) !== before) renderAchievements(data);
}
const poll = () => invoke('sync_installed').then(lookIntoFolder).then(refresh).then(refreshAchievements).catch(e => say(String(e)));
window.addEventListener('focus', poll);
setInterval(() => document.hasFocus() || poll(), 60000);
window.addEventListener('focus', () => watchInstalls().catch(() => {}));

// --- play bar ---

const save = changes => {
  const { id, name, path, args, favorite } = { ...currentGame(), ...changes };
  return invoke('update_game', { id, name, path, args, favorite }).then(refresh);
};

const play = (id, button) => run(async () => {
  button.disabled = true;
  button.classList.add('starting');
  setTimeout(() => { button.disabled = button === $('playBtn') && running.has(current); button.classList.remove('starting'); }, 2400);
  say(t`${games.find(g => g.id === id)?.name} wird gestartet …`);
  const pad = await invoke('launch_game', { id });
  await refresh();
  say(pad ? t`Spiel startet, aber ohne Xbox-Übersetzung: ${tr(pad)}` : t`${games.find(g => g.id === id)?.name} wird gestartet …`);
});
$('playBtn').onclick = () => currentGame().missing ? install(currentGame(), $('playBtn')) : currentGame().archive ? storageJob('restore') : play(current, $('playBtn'));
$('favBtn').onclick = () => run(() => {
  const { id, favorite: was } = currentGame();
  if (!was) $('favBtn').animate([{ scale: 1 }, { scale: .8 }, { scale: 1.16 }, { scale: 1 }], { duration: 320, easing: 'ease-out' });
  return ahead(g => g.id === id ? { ...g, favorite: !was } : g, () => save({ favorite: !was }));
});
$('storeBtn').onclick = () => openLink(LINKS[0][1](currentGame().steam_id));
$('playMore').onclick = () => openProps();
$('dotsBtn').onclick = e => gameMenu(e, currentGame());

// --- properties dialog ---

function openProps() {
  const g = currentGame();
  $('propName').value = g.name;
  $('propPath').value = g.path;
  $('propArgs').value = g.args;
  $('pathRow').hidden = g.source === 'steam' || g.source === 'emulator' || !!g.launch;
  $('argsRow').hidden = g.source === 'emulator' || !!g.launch;
  $('query').value = g.name;
  renderLabels();
  $('results').replaceChildren();
  closePicker();
  run(showKeyHint);
  say('');
  $('props').showModal();
}

const normalize = s => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');

function forget(id) {
  cache.news.delete(id);
  cache.achievements.delete(id);
}

const apply = (id, hit) => run(async () => {
  await invoke('apply_meta', { id, source: hit.source, metaId: hit.id, name: hit.name });
  $('results').replaceChildren();
  closePicker();
  forget(id);
  await refresh();
  if (id === current) {
    $('propName').value = currentGame().name;
    renderLabels();
    loadExtras();
  }
}, t`Lade Bilder …`);

// --- picture picker: all pictures of one search hit ---

let picked = null; // the search hit whose pictures are shown
let pickKind = 'cover';
const KINDS = { cover: 'Cover', hero: 'Banner', logo: 'Logo', icon: t`Symbol` };

function closePicker() {
  picked = null;
  $('picker').hidden = true;
  $('results').hidden = false;
}

const showChoices = (hit, kind) => run(async () => {
  const id = current;
  picked = hit;
  pickKind = kind;
  $('results').hidden = true;
  $('picker').hidden = false;
  $('pickName').textContent = hit.name;
  for (const b of document.querySelectorAll('[data-kind]')) b.ariaPressed = String(b.dataset.kind === kind);
  slide($('picker').querySelector('.slider'));
  $('pickName').scrollIntoView({ block: 'start', behavior: 'smooth' }); // the dialog is long, the pictures start below the fold
  $('choices').className = `of-${kind}`; // plain "icon" and "hero" are styled elsewhere
  $('choices').replaceChildren(...skeleton('choice', 4));
  const same = () => picked === hit && pickKind === kind && id === current;
  let list = [];
  try {
    list = await invoke('art_choices', { source: hit.source, metaId: hit.id, kind });
  } finally {
    if (same()) $('choices').replaceChildren(...list.map((c, i) => choice(id, kind, c, i)));
  }
  if (same() && !list.length) say(t`${KINDS[kind]}: nichts gefunden.`);
});

function choice(id, kind, { thumb, url }, i) {
  const img = el('img', { src: thumb, alt: '', loading: 'lazy' });
  const node = el('button', { className: 'choice', ariaLabel: `${KINDS[kind]} ${i + 1} nehmen`, onclick: () => run(async () => {
    await invoke('set_art_url', { id, kind, url });
    for (const other of $('choices').children) other.ariaPressed = String(other === node);
    await refresh();
    say(t`${KINDS[kind]} übernommen.`);
  }, t`Lade Bild …`) }, img);
  img.onerror = () => node.remove();
  return node;
}

for (const b of document.querySelectorAll('[data-kind]')) b.onclick = () => showChoices(picked, b.dataset.kind);
$('pickBack').onclick = closePicker;
$('pickAll').onclick = () => apply(current, picked);

// auto: apply an exact name match without asking, like a library scan.
const search = (auto = false) => run(async () => {
  const id = current;
  const query = $('query').value.trim();
  const hits = await invoke('search_meta', { query });
  if (id !== current) return;
  const exact = auto && hits.find(h => normalize(h.name) === normalize(query));
  if (exact) return apply(id, exact);
  closePicker();
  $('results').replaceChildren(...hits.map(h => el('li', {},
    el('button', { onclick: () => showChoices(h, 'cover') },
      h.name, el('span', { className: 'muted', textContent: { sgdb: 'SteamGridDB', retro: t`Cover-Sammlung` }[h.source] ?? 'Steam' })))));
  say(hits.length ? t`Bitte den richtigen Treffer wählen.` : t`Kein Treffer. Namen ändern oder eigene Datei wählen.`);
}, t`Suche …`);

for (const button of document.querySelectorAll('[data-art]')) {
  button.onclick = () => run(async () => {
    const id = current;
    const file = await open({
      defaultPath: await window.__TAURI__.path.downloadDir(),
      filters: [{ name: t`Bild`, extensions: ['png', 'jpg', 'jpeg', 'webp'] }],
    });
    if (!file) return;
    await invoke('set_art', { id, kind: button.dataset.art, file });
    await refresh();
  });
}

$('propsForm').onsubmit = e => {
  e.preventDefault();
  run(async () => {
    await save({ name: $('propName').value, path: $('propPath').value, args: $('propArgs').value });
    say(t`Gespeichert`);
  });
};
$('searchForm').onsubmit = e => { e.preventDefault(); search(); };
const removeGame = id => run(async () => {
  const { name } = games.find(g => g.id === id);
  $('props').close();
  await ahead(g => g.id === id ? null : g, () => invoke('remove_game', { id }));
  say(t`${name} ist entfernt. Zurückholen geht in den Einstellungen`);
});
holdable($('removeBtn'), () => removeGame(current));
$('propsClose').onclick = () => $('props').close();
$('props').onclose = () => say('');

const showKeyHint = async () => { $('keyHint').hidden = await invoke('has_sgdb_key'); };
$('keyHintBtn').onclick = () => { $('props').close(); show('settings'); $('key').focus(); };

const loaded = run(refresh);
loaded.then(() => invoke('running_games')).then(setRunning);
loaded.then(importAll).then(greetUpdate);
