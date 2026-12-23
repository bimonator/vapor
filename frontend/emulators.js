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

const foundText = n => !n ? t`Keine neuen Spiele gefunden.` : n === 1 ? t`1 neues Spiel gefunden.` : t`${n} neue Spiele gefunden.`;

$('menuEmus').onclick = () => run(async () => {
  if (web) show(null);
  presets = await invoke('emulator_presets');
  $('emuPreset').replaceChildren(
    ...presets.map(p => el('option', { value: p.key, textContent: p.name })),
    el('option', { value: '', textContent: t`Anderer Emulator` }));
  resetEmu();
  await refreshEmus();
  $('emus').showModal();
});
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
$('emus').onclose = () => say('');
run(loadEmus);
