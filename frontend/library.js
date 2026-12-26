// Order in the library: filters, own categories and the menu of a game.

// Keys as in library.rs, which fills them from Steam.
const GENRES = { shooter: 'Shooter', story: 'Story', action: 'Action', adventure: t`Abenteuer`, rpg: t`Rollenspiel`, openworld: t`Open World`, strategy: t`Strategie`, simulation: 'Simulation', racing: t`Rennspiel`, sports: t`Sport`, fighting: t`Kampfspiel`, horror: 'Horror', survival: 'Survival', puzzle: t`Rätsel`, platformer: t`Jump and Run` };
const FEATURES = { single: t`Einzelspieler`, multi: 'Multiplayer', coop: t`Koop`, controller: 'Controller', playstation: t`PlayStation-Controller` };

// --- filters: every chosen one has to fit ---

const MATCH = {
  favorite: g => g.favorite,
  category: (g, name) => g.categories.includes(name),
  label: (g, key) => g.labels.includes(key),
  source: (g, key) => key === 'emulator' ? !!g.system : g.source === key,
};
const fits = (g, chosen) => [...chosen.values()].every(([kind, value]) => MATCH[kind](g, value));

/** The filters worth showing: chosen ones and those that still leave a game over. A game has one launcher, so a second one replaces the first. */
function offers(list, options, chosen) {
  return options.flatMap(([kind, value]) => {
    const id = `${kind}:${value}`;
    const on = chosen.has(id);
    const next = new Map([...chosen].filter(([, [k]]) => kind !== 'source' || k !== 'source')).set(id, [kind, value]);
    const count = list.filter(g => fits(g, next)).length;
    return on || count ? [{ id, kind, value, on, count, next }] : [];
  });
}

let chosen = new Map(); // 'kind:value' -> [kind, value]
const categories = list => [...new Set(list.flatMap(g => g.categories))].sort((a, b) => a.localeCompare(b));
const filterName = ([kind, value]) => ({ favorite: () => t`Favoriten`, category: () => value, label: () => GENRES[value] ?? FEATURES[value], source: () => SOURCES[value] })[kind]();
const filterText = () => [...chosen.values()].map(filterName).join(', ') || t`Alle Spiele`;

const chip = (text, on, props) => el('button', { type: 'button', className: 'chip', textContent: text, ariaPressed: String(on), ...props });

function choose(next) {
  chosen = next;
  $('list').scrollTop = 0;
  render();
}

function renderFilter() {
  const labels = keys => Object.keys(keys).map(key => ['label', key]);
  const groups = [
    [t`Meine`, [['favorite', ''], ...categories(games).map(name => ['category', name])]],
    ['Genre', labels(GENRES)],
    [t`Merkmal`, labels(FEATURES)],
    ['Launcher', Object.keys(SOURCES).map(key => ['source', key])],
  ];
  // A renamed category or a removed game can leave a filter that nothing can fit any more.
  for (const [id, filter] of chosen) if (!games.some(g => fits(g, new Map([[id, filter]])))) chosen.delete(id);
  const focus = document.activeElement?.dataset.filter;
  $('filterMenu').replaceChildren(...groups.flatMap(([title, options]) => {
    const shown = offers(games, options, chosen);
    if (!shown.length) return [];
    return [el('h3', { textContent: title }), el('div', { className: 'chips' }, ...shown.map(o => {
      const node = chip(filterName([o.kind, o.value]), o.on, { onclick: () => choose(o.on ? new Map([...chosen].filter(([id]) => id !== o.id)) : o.next) });
      node.dataset.filter = o.id;
      node.append(el('small', { textContent: o.count }));
      return node;
    }))];
  }));
  if (focus) $('filterMenu').querySelector(`[data-filter="${CSS.escape(focus)}"]`)?.focus();
  $('filterBtn').firstElementChild.textContent = chosen.size ? filterText() : t`Genres und Launcher`;
  $('filterBtn').classList.toggle('on', chosen.size > 0);
  $('filterClear').hidden = !chosen.size;
}
$('filterClear').onclick = () => choose(new Map());

// Genres and features of a game, set by hand in its properties.
function renderLabels() {
  const g = currentGame();
  const names = { ...GENRES, ...FEATURES };
  $('labelChips').replaceChildren(...Object.keys(names).map(key => {
    const on = g.labels.includes(key);
    return chip(names[key], on, { onclick: () => run(async () => {
      const labels = on ? g.labels.filter(l => l !== key) : [...g.labels, key];
      const saved = ahead(x => x.id === g.id ? { ...x, labels } : x, () => invoke('set_labels', { id: g.id, labels }));
      renderLabels();
      $('labelChips').children[Object.keys(names).indexOf(key)].focus();
      await saved.catch(e => { renderLabels(); throw e; });
    }) });
  }));
}

// --- own categories ---

let editedCategory = null; // null = new

function editCategory(name = null, first = null) {
  editedCategory = name;
  say('');
  $('catTitle').textContent = name ? t`Kategorie bearbeiten` : t`Neue Kategorie`;
  $('catName').value = name ?? '';
  $('catDelete').hidden = !name;
  $('catGames').replaceChildren(...[...games].sort(byName).map(g => el('label', { className: 'check' },
    el('input', { type: 'checkbox', value: g.id, checked: name ? g.categories.includes(name) : g.id === first }),
    el('span', { textContent: g.name }))));
  $('cat').showModal();
}

const saveCategory = (old, name, ids) => invoke('save_category', { old, name, ids }).then(refresh);

$('catNew').onclick = () => editCategory();
$('catClose').onclick = () => $('cat').close();
holdable($('catDelete'), () => run(async () => {
  await saveCategory(editedCategory, editedCategory, []);
  $('cat').close();
}));
$('catForm').onsubmit = e => {
  e.preventDefault();
  run(async () => {
    const ids = [...$('catGames').querySelectorAll(':checked')].map(box => box.value);
    if (!ids.length) throw t`Bitte mindestens ein Spiel ankreuzen`;
    await saveCategory(editedCategory, $('catName').value, ids);
    $('cat').close();
  });
};

// --- menu of a game: three dots or right click ---

const gameFolder = g => g.dir || g.path.replace(/[\\/][^\\/]*$/, '');

const chooseMods = g => run(async () => {
  const dir = await open({ directory: true, title: t`Mod-Ordner wählen`, defaultPath: g.mods || gameFolder(g) });
  if (!dir) return;
  await invoke('set_mods', { id: g.id, dir });
  await refresh();
  say(t`Mod-Ordner gemerkt`);
});

/** Deletes a game Vapor installed: says first what goes and how big it is. */
function askDrop(g, trash = false) {
  $('dropName').textContent = t`${g.name} deinstallieren?`;
  const text = size => { $('dropText').textContent = (trash ? t`Der ganze Ordner kommt in den Papierkorb, auch Mods und Spielstände darin: ${g.dir}` : t`Der ganze Ordner wird gelöscht, auch Mods und Spielstände darin: ${g.dir}`) + (size ? ` (${gb(size)})` : ''); };
  text(0);
  invoke('storage_info', { id: g.id }).then(info => text(info.size), () => {});
  const yes = el('button', { textContent: t`Deinstallieren` });
  const drop = () => trash ? invoke('uninstall_game', { id: g.id, trash: true }) : invoke('loader_remove', { id: g.id });
  holdable(yes, () => { $('dropAsk').close(); run(async () => { await drop(); await refresh(); say(t`${g.name} ist gelöscht`); }, t`Lösche ${g.name} …`); });
  $('dropYes').replaceChildren(yes);
  $('dropAsk').showModal();
}

const UNINSTALLER = { steam: 'Steam', epic: 'Epic Games Launcher', gog: 'GOG Galaxy' };
const uninstall = g => run(async () => {
  const who = await invoke('uninstall_game', { id: g.id, trash: false });
  if (who === 'folder') return askDrop(g, true);
  say(who === 'windows' ? t`Deinstalliere das Spiel in den Windows-Einstellungen` : t`${UNINSTALLER[who]} übernimmt das Deinstallieren`);
});

function gameMenu(e, g) {
  e.preventDefault();
  const item = (text, onclick, mark = false) => el('button', { onclick }, el('span', { textContent: text }), ...(mark ? [icon('check')] : []));
  const line = () => el('hr');
  const openDir = mods => run(() => invoke('open_folder', { id: g.id, mods }));
  const toggle = name => {
    const ids = games.filter(x => x.categories.includes(name) !== (x.id === g.id)).map(x => x.id);
    const flip = x => ({ ...x, categories: x.categories.includes(name) ? x.categories.filter(c => c !== name) : [...x.categories, name] });
    run(() => ahead(x => x.id === g.id ? flip(x) : x, () => saveCategory(name, name, ids)));
  };
  const menu = $('gameMenu');
  const from = e.currentTarget;
  const files = g.missing ? [item(t`Installieren`, () => install(g, from))] : [
    item(t`Spielordner öffnen`, () => openDir(false)),
    item(t`Pfad kopieren`, () => run(async () => {
      await navigator.clipboard.writeText(gameFolder(g));
      say(t`Pfad kopiert`);
    })),
    ...(g.mods
      ? [item(t`Mod-Ordner öffnen`, () => openDir(true)), item(t`Mod-Ordner ändern`, () => chooseMods(g))]
      : [item(t`Mod-Ordner festlegen`, () => chooseMods(g))]),
    ...(g.loader ? [
      line(),
      loader.running?.id === g.id ? item(t`Update anhalten`, () => stopLoad(g, false)) : item(t`Nach Update suchen`, () => beginLoad(g)),
      item(t`Deinstallieren`, () => askDrop(g))]
      : g.source === 'emulator' ? [] : [line(), item(t`Deinstallieren`, () => uninstall(g))])];
  const shelve = () => run(() => ahead(x => x.id === g.id ? { ...x, shelved: !g.shelved } : x, () => invoke('shelve', { id: g.id, on: !g.shelved })));
  menu.replaceChildren(
    ...(running.has(g.id) ? [item(t`Spiel beenden`, () => stopGame(g)), line()] : []),
    ...files,
    line(),
    el('small', { textContent: t`Kategorien` }),
    el('div', { className: 'menu-cats' }, ...categories(games).map(name => item(name, () => toggle(name), g.categories.includes(name)))),
    item(t`Neue Kategorie`, () => editCategory(null, g.id)),
    line(),
    item(g.shelved ? t`Wieder anzeigen` : t`Verstecken`, shelve),
    // Removing lives in the properties only: hiding is what most want.
    item(t`Eigenschaften`, () => { if (current !== g.id) show(g.id); openProps(); }));
  // The three dots open below themselves (styles.css), a right click at the pointer.
  const free = e.type === 'contextmenu' && e.clientX;
  menu.classList.toggle('free', !!free);
  menu.style.cssText = '';
  if (menu.matches(':popover-open')) menu.hidePopover();
  menu.showPopover({ source: e.currentTarget });
  if (!free) return;
  menu.style.left = `${Math.max(8, Math.min(e.clientX, innerWidth - menu.offsetWidth - 8))}px`;
  menu.style.top = `${Math.max(8, Math.min(e.clientY, innerHeight - menu.offsetHeight - 8))}px`;
}
