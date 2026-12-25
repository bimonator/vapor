// Emulator dialog: set up emulators and their game folders, add PC ports.

let emus = [];
let presets = [];
let editing = null; // id of the emulator being changed, null = new

const emuName = g => emus.find(e => e.id === g.emulator)?.name ?? t`Emulator entfernt`;
const loadEmus = async () => { emus = await invoke('emulators'); };

function fillEmu({ name = '', system = '', exe = '', args = '{rom}', folder = '' } = {}) {
  $('emuName').value = name;
  $('emuSystem').value = SYSTEMS[system] ?? system;
  $('emuExe').value = exe;
  $('emuArgs').value = args;
  $('emuFolder').value = folder;
}

function resetEmu() {
  editing = null;
  $('emuPreset').parentElement.hidden = false;
  $('emuReset').hidden = true;
  $('emuFormTitle').textContent = t`Emulator einrichten`;
  fillEmu(presets.find(p => p.key === $('emuPreset').value));
}

function editEmu(e) {
  editing = e.id;
  $('emuPreset').parentElement.hidden = true;
  $('emuReset').hidden = false;
  $('emuFormTitle').textContent = t`${e.name} ändern`;
  fillEmu(e);
}

function emuRow(e) {
  const remove = holdable(el('button', { textContent: t`Entfernen`, title: t`Die Einträge verschwinden aus der Bibliothek. Die Spieldateien bleiben.` }), () => run(async () => {
    await invoke('remove_emulator', { id: e.id });
    await refreshEmus();
    resetEmu();
  }));
  const count = games.filter(g => g.emulator === e.id).length;
  return el('li', {},
    el('span', {}, el('strong', { textContent: e.name }), el('small', { textContent: `${count === 1 ? t`1 Spiel` : t`${count} Spiele`} · ${e.folder}` })),
    el('button', { textContent: t`Ändern`, onclick: () => editEmu(e) }), remove);
}

async function refreshEmus() {
  await loadEmus();
  await refresh();
  $('emuList').replaceChildren(...emus.map(emuRow));
}

// --- what already lies on this PC ---

let finds = []; // [{ key, name, exe }], key = preset of an emulator, '' = a port
const FINDS_SEEN = 'findsSeen'; // programs whose line above the library was closed

/** Emulators still need the folder of their games, a port can join at once. */
const takeFind = f => f.key ? openEmus(f) : run(async () => {
  $('emus').close();
  await addFile(f.exe, 'port', f.name);
  await lookAround();
});
const findButton = f => el('button', { className: 'ghost', textContent: f.key ? t`Einrichten` : t`Hinzufügen`, onclick: () => takeFind(f) });

function renderFinds() {
  $('emuFound').hidden = !finds.length;
  $('emuFound').lastElementChild.replaceChildren(...finds.map(f => el('li', {}, el('span', {}, el('strong', { textContent: f.name }), el('small', { textContent: f.exe })), findButton(f))));
  const seen = JSON.parse(localStorage.getItem(FINDS_SEEN) ?? '[]');
  const [first, ...more] = finds.filter(f => !seen.includes(f.exe));
  $('found').hidden = !first;
  if (!first) return;
  $('found').replaceChildren(
    el('span', { className: 'words' },
      el('strong', { textContent: t`${first.name} auf deinem PC gefunden` }),
      el('small', { textContent: [first.exe, more.length ? t`und ${more.length} weitere` : ''].filter(Boolean).join(' · ') })),
    more.length ? el('button', { className: 'ghost', textContent: t`Alle ansehen`, onclick: () => openEmus() }) : findButton(first),
    el('button', { className: 'square', ariaLabel: t`Ausblenden`, title: t`Ausblenden`, onclick: () => {
      localStorage.setItem(FINDS_SEEN, JSON.stringify(finds.map(f => f.exe)));
      renderFinds();
    } }, icon('close')));
}

const lookAround = async () => {
  finds = await invoke('discover').catch(() => finds);
  renderFinds();
};
setTimeout(lookAround, 12000); // the start belongs to the user

function showEmuCount() {
  $('emuCount').textContent = emus.map(e => e.name).join(', ') || t`Vapor findet sie auf deinem PC meist von selbst`;
}

const foundText = n => !n ? t`Keine neuen Spiele gefunden.` : n === 1 ? t`1 neues Spiel gefunden.` : t`${n} neue Spiele gefunden.`;

/** `find`: fills in its program, only the folder of the games is missing then. */
const openEmus = (find = null) => run(async () => {
  if (web) show(null);
  presets = await invoke('emulator_presets');
  $('emuPreset').replaceChildren(
    ...presets.map(p => el('option', { value: p.key, textContent: p.name })),
    el('option', { value: '', textContent: t`Anderer Emulator` }));
  if (find) $('emuPreset').value = find.key;
  resetEmu();
  if (find) $('emuExe').value = find.exe;
  await refreshEmus();
  if (!$('emus').open) $('emus').showModal();
  if (find) $('emuFolderBtn').focus();
  else lookAround();
});
$('menuEmus').onclick = $('emuOpen').onclick = () => openEmus();
$('emuPreset').onchange = $('emuReset').onclick = resetEmu;
$('emuExeBtn').onclick = () => run(async () => {
  const exe = await open({ filters: [{ name: t`Programm`, extensions: ['exe'] }] });
  if (exe) $('emuExe').value = exe;
});
$('emuFolderBtn').onclick = () => run(async () => {
  const folder = await open({ directory: true });
  if (folder) $('emuFolder').value = folder;
});
$('emuForm').onsubmit = e => {
  e.preventDefault();
  run(async () => {
    // readonly fields are skipped by the browser's own check
    if (!$('emuExe').value || !$('emuFolder').value) throw t`Bitte Programm und Spieleordner auswählen`;
    const typed = $('emuSystem').value.trim();
    const system = Object.keys(SYSTEMS).find(k => SYSTEMS[k].toLowerCase() === typed.toLowerCase()) ?? typed;
    const n = await invoke('save_emulator', { id: editing, name: $('emuName').value, system, exe: $('emuExe').value, args: $('emuArgs').value, folder: $('emuFolder').value });
    await refreshEmus();
    resetEmu();
    say(foundText(n));
    lookAround();
  }, t`Suche Spiele …`);
};
$('emuScan').onclick = () => run(async () => {
  const n = await invoke('scan_emulators');
  await refreshEmus();
  say(foundText(n));
}, t`Suche Spiele …`);
$('portBtn').onclick = () => run(async () => {
  const path = await open({ filters: [{ name: t`Programm`, extensions: ['exe'] }] });
  if (!path) return;
  $('emus').close();
  await addFile(path, 'port');
});
$('emuClose').onclick = () => $('emus').close();
$('emus').onclose = () => { say(''); showEmuCount(); };
run(loadEmus);
