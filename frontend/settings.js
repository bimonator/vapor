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

// --- choosing a key ---
const MODS = [[2, t`Strg`], [1, 'Alt'], [4, t`Umschalt`]]; // as in RegisterHotKey
const keyText = ([mods, code]) => [...MODS.filter(([bit]) => mods & bit).map(([, name]) => name),
  code >= 0x70 && code <= 0x87 ? `F${code - 0x6f}` : code >= 0x60 && code <= 0x69 ? `Num ${code - 0x60}` : { 0x6a: 'Num *', 0x6b: 'Num +', 0x6d: 'Num -', 0x6e: 'Num ,', 0x6f: 'Num /' }[code] ?? String.fromCharCode(code)].join(' + ');
/** Waits for one key press. `done` gets [mods, code], null for delete, nothing for Escape or a click elsewhere. */
function hearKey(done) {
  const stop = key => {
    window.removeEventListener('keydown', hear, true);
    window.removeEventListener('pointerdown', leave, true);
    done(key);
  };
  const leave = () => stop();
  const hear = e => {
    e.preventDefault();
    e.stopImmediatePropagation();
    if (['Control', 'Alt', 'AltGraph', 'Shift', 'Meta'].includes(e.key)) return;
    const mods = (e.altKey ? 1 : 0) | (e.ctrlKey ? 2 : 0) | (e.shiftKey ? 4 : 0);
    const alone = e.keyCode >= 0x60 && e.keyCode <= 0x7b;
    const letter = (e.keyCode >= 0x30 && e.keyCode <= 0x39) || (e.keyCode >= 0x41 && e.keyCode <= 0x5a);
    if (e.key === 'Escape') return stop();
    if (['Delete', 'Backspace'].includes(e.key)) return say(''), stop(null);
    if ((alone || (letter && mods & 3)) && !(mods === 1 && e.keyCode === 0x73)) return say(''), stop([mods, e.keyCode]);
    say(t`Nimm eine F-Taste, den Ziffernblock oder Strg und Alt mit einem Buchstaben oder einer Ziffer`);
  };
  window.addEventListener('keydown', hear, true);
  setTimeout(() => window.addEventListener('pointerdown', leave, true));
}

// --- numbers over the game: the key works from the start, nothing shows or measures before it is pressed. Never advertised elsewhere ---
const perf = JSON.parse(localStorage.getItem('perfKey')) ?? { on: true, key: [1, 0x52] }; // Alt + R
async function sendPerf() {
  localStorage.setItem('perfKey', JSON.stringify(perf));
  $('perfOn').checked = perf.on;
  $('perfKeyRow').hidden = $('perfFpsRow').hidden = !perf.on;
  $('perfKey').textContent = keyText(perf.key);
  const free = await invoke('perf_set', { key: perf.on ? { mods: perf.key[0], code: perf.key[1] } : null });
  $('perfNote').textContent = free ? t`Drück sie im Spiel. Im Vollbild muss es „randlos“ sein` : t`Diese Taste benutzt schon ein anderes Programm, zum Beispiel NVIDIA. Klick und nimm eine andere`;
  if (perf.on) await showFrames();
}
async function showFrames() {
  const state = await invoke('perf_frames');
  const asked = localStorage.getItem('perfAsked');
  $('perfFpsRow').hidden = state === 'yes';
  $('perfAllow').hidden = state === 'missing' || !!asked;
  $('perfFpsNote').textContent = state === 'missing' ? t`${'presentmon.exe'} fehlt neben Vapor`
    : asked ? t`Erlaubt. Melde dich einmal bei Windows ab und wieder an, dann zählt Vapor mit`
    : t`Windows verlangt dafür einmal deine Erlaubnis. Vapor nimmt dich in die Gruppe „Leistungsprotokollbenutzer“ auf. Alles andere geht auch ohne`;
}
$('perfOn').onchange = e => run(() => { perf.on = e.target.checked; return sendPerf(); });
$('perfAllow').onclick = () => run(async () => {
  await invoke('perf_allow');
  localStorage.setItem('perfAsked', 'yes');
  await showFrames();
});
$('perfKey').onclick = () => {
  $('perfKey').textContent = t`Taste drücken`;
  hearKey(key => { if (key) perf.key = key; run(sendPerf); });
};
run(sendPerf);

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
