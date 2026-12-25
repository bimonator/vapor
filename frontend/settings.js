// Settings page: every switch saves at once. Autostart lives in Windows, the rest in localStorage or the backend.

function showKey(text, className = '') {
  $('keyState').textContent = text;
  $('keyState').className = className;
}
const KEY_FITS = () => t`Key passt. Bilder kommen jetzt zuerst von SteamGridDB`;
/** Asks SteamGridDB, so the line says whether the key works and not only that there is one. */
async function keyState() {
  if (!$('keyState').textContent) showKey(t`Key wird geprüft …`);
  const state = await invoke('sgdb_state');
  if (state === 'none') showKey(t`Noch kein Key gespeichert`);
  else if (state === 'ok') fetching || showKey(KEY_FITS(), 'ok');
  else showKey(tr(state), 'bad');
  $('keyGuide').open = state === 'none';
  $('keyForget').hidden = state === 'none';
}
let fetching = false;
listen('sgdb-progress', ({ payload: [done, total] }) => {
  fetching = total > 0;
  showKey(fetching ? t`Key passt. Bilder werden geholt, ${done} von ${total}` : KEY_FITS(), 'ok');
});

async function showAutostart() {
  const { on, minimized } = await invoke('autostart');
  $('autoSwitch').checked = on;
  $('minSwitch').checked = on && minimized;
  $('minSwitch').disabled = !on;
}

// --- accounts at Epic and GOG ---
async function showAccounts() {
  const list = await invoke('accounts');
  // People look for Steam here, it needs no account in Vapor.
  const steam = games.filter(g => g.source === 'steam' && !g.hidden).length;
  const steamRow = el('div', { className: 'switch' }, el('span', { textContent: SOURCES.steam },
    el('small', { textContent: steam ? t`${steam} Spiele, ohne Anmeldung aus Steam gelesen` : t`Keine Spiele gefunden. Steam muss installiert und dort angemeldet sein` })));
  $('accounts').replaceChildren(steamRow, ...list.map(({ shop, name, expired }) => {
    const count = games.filter(g => g.source === shop && !g.hidden).length;
    const note = name === null ? t`Nicht angemeldet` : expired ? t`Anmeldung abgelaufen` : [name, count === 1 ? t`1 Spiel` : t`${count} Spiele`].filter(Boolean).join(' · ');
    const signIn = el('button', { textContent: t`Anmelden`, onclick: () => run(() => invoke('sign_in', { shop }), t`Öffne die Anmeldung …`) });
    const signOut = el('button', { textContent: t`Abmelden`, title: t`Nicht installierte Spiele verschwinden aus der Bibliothek` });
    if (name !== null) holdable(signOut, () => run(async () => {
      await invoke('sign_out', { shop });
      await refresh();
      await showAccounts();
    }));
    return el('div', { className: 'switch' }, el('span', { textContent: SOURCES[shop] }, el('small', { textContent: note, className: expired ? 'bad' : '' })),
      el('span', { className: 'row' }, ...(name !== null ? [signOut] : []), ...(name === null || expired ? [signIn] : [])));
  }));
}
// The login window has closed itself.
listen('account', ({ payload: { shop, error } }) => run(async () => {
  if (error) throw error;
  await showAccounts();
  const n = await invoke('sync_account', { shop });
  await refresh();
  await showAccounts();
  await importAll(); // icons and genres
  say(n === 1 ? t`1 Spiel von ${SOURCES[shop]} dazugekommen` : t`${n} Spiele von ${SOURCES[shop]} dazugekommen`);
}, t`Lese Bibliotheken …`));

/** The covers of the library in rows, an eighth of their size. */
function renderHaze() {
  const canvas = $('haze').firstElementChild;
  Object.assign(canvas, { width: Math.ceil(innerWidth / 8), height: Math.ceil(innerHeight / 8) }); // also wipes it
  const covers = games.filter(g => g.cover && !g.hidden).sort((a, b) => a.missing - b.missing);
  const [wide, high] = [24, 36];
  const across = Math.ceil(canvas.width / (wide + 2));
  const count = covers.length ? across * Math.ceil(canvas.height / (high + 2)) : 0;
  for (let i = 0; i < count; i++) {
    const img = new Image();
    img.onload = () => canvas.getContext('2d').drawImage(img, i % across * (wide + 2), Math.floor(i / across) * (high + 2), wide, high);
    img.src = picture(covers[i % covers.length].cover, 200 / devicePixelRatio);
  }
}

const loadSettings = () => run(async () => {
  renderHaze();
  measureDrives();
  showEmuCount();
  $('bugErrorRow').hidden = !lastError;
  $('bugErrorText').textContent = tr(lastError);
  showSaved();
  $('version').textContent = `Vapor ${await window.__TAURI__.app.getVersion()} Beta`;
  await Promise.all([showAutostart(), showAccounts(), showFolder(), showRemoved(), keyState()]); // side by side, the key waits for the network
});

// --- light of the controller ---
const padLight = JSON.parse(localStorage.getItem('padLight')) ?? { on: false, color: '#3aa0ff' };
function sendLight() {
  localStorage.setItem('padLight', JSON.stringify(padLight));
  $('lightRow').hidden = !padLight.on;
  return invoke('set_light', { rgb: padLight.on ? [1, 3, 5].map(at => parseInt(padLight.color.slice(at, at + 2), 16)) : null });
}
$('lightOn').checked = padLight.on;
$('light').value = padLight.color;
$('lightOn').onchange = e => run(() => { padLight.on = e.target.checked; return sendLight(); });
$('light').onchange = e => run(() => { padLight.color = e.target.value; return sendLight(); });
sendLight();
$('firmwareBtn').onclick = () => openArticle(`https://controller.dl.playstation.net/controller/lang/${LANG === 'de' ? 'de' : 'en'}/2100004.html`);

// --- the user's own game folder ---
async function showFolder() {
  const path = await invoke('game_folder');
  $('folderPath').textContent = path || t`Noch kein Ordner ausgewählt`;
  $('folderForget').hidden = !path;
  return path;
}
const pickFolder = () => run(async () => {
  const path = await open({ directory: true, title: t`Ordner mit deinen Spielen wählen` });
  if (!path) return;
  await invoke('set_game_folder', { path });
  $('folderAsk').close();
  await showFolder();
  importAll();
});
$('folderBtn').onclick = $('folderPick').onclick = pickFolder;
holdable($('folderForget'), () => run(async () => {
  await invoke('set_game_folder', { path: '' });
  await showFolder();
}));

// --- games taken out of the library ---
async function showRemoved() {
  const list = await invoke('removed_games');
  $('removed').hidden = !list.length;
  $('removedList').replaceChildren(...list.map(([id, name]) => el('div', { className: 'switch' }, el('span', { textContent: name }),
    el('button', { textContent: t`Zurückholen`, ariaLabel: t`${name} zurückholen`, onclick: () => run(async () => {
      await invoke('bring_back', { id });
      await refresh();
      await showRemoved();
      say(t`${name} ist wieder in der Bibliothek`);
    }) }))));
}

/** Once, also for those who had Vapor before there was the folder. Resolves when the question is answered. */
async function askFolder() {
  if (localStorage.getItem('folderAsked') || await invoke('game_folder')) return;
  localStorage.setItem('folderAsked', 'yes');
  $('folderAsk').showModal();
  await new Promise(done => $('folderAsk').addEventListener('close', done, { once: true }));
}

$('settingsBtn').onclick = $('gearBtn').onclick = () => show('settings');
$('autoSwitch').onchange = $('minSwitch').onchange = () => run(async () => {
  try {
    await invoke('set_autostart', { on: $('autoSwitch').checked, minimized: $('minSwitch').checked });
  } finally {
    await showAutostart(); // what Windows really has now
  }
});
$('introSwitch').checked = localStorage.getItem('intro') !== 'off';
$('introSwitch').onchange = e => localStorage.setItem('intro', e.target.checked ? 'on' : 'off');

$('langSelect').value = localStorage.getItem('lang') ?? '';
$('langSelect').onchange = e => {
  localStorage.setItem('lang', e.target.value);
  sessionStorage.setItem('open', 'settings'); // come back here
  location.reload();
};

$('keyPage').onclick = () => run(() => invoke('open_key_page'));
holdable($('keyForget'), () => run(async () => {
  await invoke('set_sgdb_key', { key: '' });
  await keyState();
}));
$('keyForm').onsubmit = e => {
  e.preventDefault();
  run(async () => {
    showKey(t`Key wird geprüft …`);
    try {
      await invoke('set_sgdb_key', { key: $('key').value });
    } catch (e) {
      return showKey(t`${tr(String(e))}. Der Key wurde nicht gespeichert`, 'bad');
    }
    $('key').value = '';
    showKey(KEY_FITS(), 'ok');
    $('keyGuide').open = false;
    $('keyForget').hidden = false;
    await invoke('sgdb_refresh');
  });
};

$('bugForm').onsubmit = e => {
  e.preventDefault();
  const error = lastError && $('bugError').checked ? lastError : '';
  run(() => invoke('report_bug', { title: $('bugTitle').value, text: $('bugText').value, error }));
};
