// Disk space panel on the game page. Shown as: compress = Platz sparen, move = Auf andere Platte, freeze = Einpacken, restore = Entpacken or Zurücklegen.

/** From `whole` GB on without decimals. */
const gb = (bytes, whole = Infinity) => bytes < 2 ** 30 ? `${Math.ceil(bytes / 2 ** 20)} MB` : `${(bytes / 2 ** 30).toLocaleString(LOCALE, { maximumFractionDigits: bytes < whole * 2 ** 30 ? 1 : 0 })} GB`;
let working = false; // one job at a time, the backend refuses a second one

const storageJob = (action, title) => run(async () => {
  const id = current;
  const name = currentGame().name;
  let target = null;
  if (title) {
    target = await open({ directory: true, title });
    if (!target) return;
  }
  working = true;
  if (id === current) loadStorage();
  try {
    await invoke('storage_run', { id, action, target });
    say(t`${name}: fertig`);
  } finally {
    working = false;
    await refresh();
    if (current) loadStorage();
  }
});

function idleText(g) {
  if (!g.last_played) return t`Noch nie gespielt`;
  const months = Math.floor((Date.now() / 1000 - g.last_played) / (30 * 86400));
  return months >= 3 ? t`Seit ${months} Monaten nicht gespielt` : '';
}

function storageBody(g, s) {
  const button = (text, action, title) => el('button', { textContent: text, disabled: working, onclick: () => storageJob(action, title) });
  const line = text => el('div', { textContent: text });
  const small = text => el('small', { textContent: text });
  const choice = (text, action, does, title) => el('div', { className: 'choice-row' }, button(text, action, title), small(does));
  const compressed = s.disk < s.size;
  const used = compressed ? t`${gb(s.disk)} belegt statt ${gb(s.size)}` : t`${gb(s.size)} belegt`;
  if (s.state === 'unset') {
    return [small(t`Vapor kann hier Platz sparen, muss dafür aber wissen, in welchem Ordner das Spiel liegt.`),
      el('button', { textContent: t`Spielordner festlegen`, onclick: chooseDir })];
  }
  if (s.state === 'frozen') {
    return [line(t`Eingepackt: ${gb(s.disk)} statt ${gb(s.size)}`), small(s.place),
      choice(t`Entpacken`, 'restore', t`Danach wieder spielbar. Braucht ${gb(s.size)} freien Platz.`)];
  }
  if (s.state === 'moved') {
    return [line(s.size ? t`Liegt auf einer anderen Platte, ${used}` : t`Liegt auf einer anderen Platte, die gerade nicht angeschlossen ist`), small(s.place),
      choice(t`Zurücklegen`, 'restore', t`Kommt zurück an den alten Platz.`)];
  }
  const worth = s.saves > Math.max(2 ** 30, s.size * 0.05);
  const idle = idleText(g);
  const saves = worth ? t` Spart etwa ${gb(s.saves)}.` : '';
  return [
    line(used),
    ...(idle ? [small(`${idle}.`)] : []),
    ...(s.ntfs && (worth || !compressed) ? [compressed
      ? choice(t`Wieder Platz sparen`, 'compress', t`Ein Update hat das Spiel wieder größer gemacht.${saves}`)
      : choice(t`Platz sparen`, 'compress', t`Windows speichert die Dateien kleiner. Du spielst ganz normal weiter.${saves || t` Lohnt sich hier kaum.`}`)] : []),
    ...(compressed ? [choice(t`Platz sparen aus`, 'uncompress', t`Speichert die Dateien wieder in voller Größe.`)] : []),
    choice(t`Auf andere Platte`, 'move', t`Zieht das Spiel um. Bleibt spielbar, lädt auf einer langsamen Platte länger.`, t`Ordner auf einer anderen Platte wählen`),
    choice(t`Einpacken`, 'freeze', t`Für Spiele, die du lange nicht spielst. Wird so klein wie möglich, muss vor dem Spielen aber erst entpackt werden.`, t`Ordner für das eingepackte Spiel wählen`),
  ];
}

const chooseDir = () => run(async () => {
  const id = current;
  const dir = await open({ directory: true, title: t`Ordner des Spiels wählen`, defaultPath: currentGame().path.replace(/[\\/][^\\/]*$/, '') });
  if (!dir) return;
  await invoke('set_dir', { id, dir });
  await refresh();
  if (id === current) loadStorage();
});

function loadStorage() {
  const id = current;
  if (currentGame().missing) return $('storage').replaceChildren();
  const show = (...body) => $('storage').replaceChildren(el('h3', { textContent: t`Speicherplatz` }), el('div', { className: 'panel' }, ...body));
  // Sizes change while a job runs, so nothing is measured then.
  if (working) return show(el('div', { className: 'muted', textContent: t`Wird bearbeitet, Fortschritt steht unten.` }));
  // Measuring reads the whole folder, so the last sizes stand there meanwhile. The backend checks again before it does anything.
  const answer = invoke('storage_info', { id });
  const paint = s => s.state === 'none' ? $('storage').replaceChildren() : show(...storageBody(currentGame(), s));
  if (!paintTwice(`storage ${id}`, answer, () => id === current && !working, paint,
    () => answer.catch(e => show(el('div', { className: 'muted', textContent: tr(String(e)) }))))) show(...skeleton('text-line', 2));
}

listen('storage-progress', e => say(e.payload));
