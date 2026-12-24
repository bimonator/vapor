// Disk space panel on the game page. Shown as: compress = Platz sparen, move = Auf andere Platte, freeze = Einpacken, restore = Entpacken or Zurücklegen.

/** From `whole` GB on without decimals. */
const gb = (bytes, whole = Infinity) => bytes < 2 ** 30 ? `${Math.ceil(bytes / 2 ** 20)} MB` : `${(bytes / 2 ** 30).toLocaleString(LOCALE, { maximumFractionDigits: bytes < whole * 2 ** 30 ? 1 : 0 })} GB`;
let working = false; // one job at a time, the backend refuses a second one
let squeezing = false; // Vapor makes games smaller on its own. It stops as soon as the user wants something.
let job = null; // last progress of either: { id, name, what, done, all, speed, left }
let finished = null; // [game id, bytes freed] of the last compression, stands in the panel until another page is opened
const jobShare = () => job.all ? Math.min(100, Math.floor(job.done / job.all * 100)) : 0;

const storageJob = (action, title) => run(async () => {
  const id = current;
  const name = currentGame().name;
  let target = null;
  if (title) {
    target = await open({ directory: true, title });
    if (!target) return;
  }
  working = true;
  job = { id, name, what: '', done: 0, all: 0, speed: 0, left: null };
  if (id === current) loadStorage();
  try {
    const freed = await invoke('storage_run', { id, action, target });
    if (action === 'compress') finished = [id, freed];
    say(action === 'compress' ? doneText(name, freed) : t`${name}: fertig`);
  } finally {
    working = false;
    job = null;
    await refresh();
    if (current) loadStorage();
  }
});

// Below that Windows found nothing worth mentioning.
const doneText = (name, freed) => freed < 2 ** 20 ? t`${name} ist fertig, kleiner geht es nicht` : t`${name} ist fertig: ${gb(freed)} gespart`;
/** The space as a pile of floppy disks: 1.44 MB and 3.3 mm each. Too little for a pile: nothing. */
function floppies(bytes) {
  const metres = bytes / 1474560 * .0033;
  return bytes < 2 ** 30 ? '' : t`Auf Disketten wäre das ein Stapel von ${Math.round(metres).toLocaleString(LOCALE)} Metern`;
}
function leftText(secs) {
  if (secs == null) return t`Restzeit wird berechnet`;
  return secs < 60 ? t`noch etwa ${Math.max(5, Math.ceil(secs / 5) * 5)} Sekunden` : t`noch etwa ${Math.ceil(secs / 60)} Min.`;
}

/** The panel while a job runs. Built once and then only filled, so the bar glides. */
function jobBox() {
  const fill = el('i');
  const bar = el('i', { className: 'bar', role: 'progressbar', ariaValueMin: '0', ariaValueMax: '100' }, fill);
  const [share, what, amount, speed, left] = ['b', 'span', 'span', 'span', 'small'].map(tag => el(tag));
  const box = [el('div', { className: 'figure' }, share, what), bar, el('div', { className: 'job-row' }, amount, speed), left];
  box[0].paint = () => {
    share.textContent = `${jobShare()} %`;
    what.textContent = tr(job.what);
    fill.style.width = `${jobShare()}%`;
    bar.ariaValueNow = String(jobShare());
    amount.textContent = job.all ? t`${gb(job.done)} von ${gb(job.all)}` : '';
    speed.textContent = job.speed ? t`${Math.round(job.speed / 2 ** 20).toLocaleString(LOCALE)} MB/s auf dem Laufwerk` : '';
    left.textContent = leftText(job.left);
  };
  box[0].paint();
  return box;
}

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
  const { worth } = s;
  const idle = idleText(g);
  const saves = worth ? t` Spart etwa ${gb(s.saves)}.` : '';
  const saved = [t`${gb(s.size - s.disk)} gespart`, floppies(s.size - s.disk)].filter(Boolean).join('. ');
  return [
    ...(finished?.[0] === g.id ? [el('strong', { className: 'done-line', textContent: doneText(g.name, finished[1]) })] : []),
    line(used),
    ...(compressed ? [small(saved)] : []),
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
  const busy = () => working || job?.id === id;
  if (job?.id === id) return show(...jobBox());
  if (working) return show(el('div', { className: 'muted', textContent: t`Gerade ist ein anderes Spiel dran, Fortschritt steht unten.` }));
  // Measuring reads the whole folder, so the last sizes stand there meanwhile. The backend checks again before it does anything.
  const answer = invoke('storage_info', { id });
  const paint = s => s.state === 'none' ? $('storage').replaceChildren() : show(...storageBody(currentGame(), s));
  if (!paintTwice(`storage ${id}`, answer, () => id === current && !busy(), paint,
    () => answer.catch(e => show(el('div', { className: 'muted', textContent: tr(String(e)) }))))) show(...skeleton('text-line', 2));
}

let jobText = '';
listen('storage-progress', ({ payload }) => {
  const other = job?.id !== payload.id;
  // The last one can arrive after its job has ended.
  if (working || squeezing) job = payload;
  const text = t`${payload.name}: ${tr(payload.what)} … ${Math.floor(payload.done / (payload.all || 1) * 100)} %, ${leftText(payload.left)}`;
  // What Vapor does on its own must not push a message aside.
  if (!squeezing || working || ['', jobText].includes($('status').textContent)) say(jobText = text);
  if (!current || !job) return;
  if (other) loadStorage();
  else document.querySelector('#storage .figure')?.paint?.();
});

// --- on its own, settings ---
const wantsSqueeze = () => localStorage.getItem('squeeze') === 'on';

function showSaved() {
  const small = games.filter(g => g.saved && !g.missing);
  const bytes = small.reduce((sum, g) => sum + g.saved, 0);
  $('squeezeSwitch').checked = wantsSqueeze();
  $('savedRow').hidden = bytes < 2 ** 20;
  $('savedSum').textContent = small.length === 1 ? t`${gb(bytes)} gespart bei 1 Spiel` : t`${gb(bytes)} gespart bei ${small.length} Spielen`;
  $('savedPile').textContent = floppies(bytes);
}

async function squeezeAll() {
  if (!wantsSqueeze() || squeezing || working) return;
  squeezing = true;
  let done = [0, 0];
  try {
    done = await invoke('storage_auto');
  } finally {
    squeezing = false;
    if (!working) {
      job = null;
      const [bytes, count] = done;
      if (['', jobText].includes($('status').textContent)) say(count ? t`Automatisch verkleinert: ${gb(bytes)} gespart` : '');
    }
    await refresh();
    showSaved();
    if (current) loadStorage();
  }
}
const squeezeQuietly = () => squeezeAll().catch(e => { lastError = String(e); });
$('squeezeSwitch').onchange = e => run(async () => {
  localStorage.setItem('squeeze', e.target.checked ? 'on' : 'off');
  if (e.target.checked) squeezeQuietly();
  else await invoke('storage_stop');
});
setTimeout(squeezeQuietly, 60000); // the start belongs to the user
setInterval(squeezeQuietly, 3600000);
