// Disk space panel on the game page. Shown as: compress = Spiel verkleinern, uncompress = Volle Größe, move = Auf andere Platte, freeze = Einpacken, restore = Entpacken or Zurücklegen.

/** From `whole` GB on without decimals. */
const gb = (bytes, whole = Infinity) => bytes < 2 ** 30 ? `${Math.ceil(bytes / 2 ** 20)} MB` : `${(bytes / 2 ** 30).toLocaleString(LOCALE, { maximumFractionDigits: bytes < whole * 2 ** 30 ? 1 : 0 })} GB`;
let working = false; // one job at a time, the backend refuses a second one
let squeezing = false; // Vapor makes games smaller on its own. It stops as soon as the user wants something.
let queued = false; // the user asked for all games: goes on after a pause and says at the end what came of it
let waiting = false; // paused because a game or another job is running
let stopping = false; // called off, the file that is being worked on is finished first
let job = null; // last progress of either: { id, name, what, done, all, speed, left, round }
let round = null; // how far all games together are, stays during a pause: { at, of, done, all, left }
let finished = null; // [game id, bytes freed] of the last compression, stands in the panel until another page is opened
const jobShare = (j = job) => j?.all ? Math.min(100, Math.floor(j.done / j.all * 100)) : 0;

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
  paintJob();
  if (id === current) loadStorage();
  try {
    const freed = await invoke('storage_run', { id, action, target });
    if (action === 'compress') finished = [id, freed];
    say(action === 'compress' ? doneText(name, freed) : t`${name}: fertig`);
  } finally {
    working = false;
    stale = true;
    job = null;
    paintJob();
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
  const mins = Math.ceil(secs / 60);
  if (mins >= 60) return t`noch etwa ${Math.floor(mins / 60)} Std. ${mins % 60} Min.`;
  return secs < 60 ? t`noch etwa ${Math.max(5, Math.ceil(secs / 5) * 5)} Sekunden` : t`noch etwa ${mins} Min.`;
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

// --- the drive as a bar ---
let drives = kept('drives') ?? [];
let stale = false; // a game changed its size, so everything has to be counted again

function driveBox(d, frees) {
  const inGames = d.games.reduce((sum, g) => sum + g.size, 0);
  const gain = Math.min(frees, inGames);
  const largest = d.games.slice(0, 3).map(g => `${g.name} (${gb(g.size)})`).join(', ');
  const after = gain ? t`Nach dem Verkleinern wären ${gb(d.free + gain)} frei` : '';
  const parts = [
    ['games', t`Spiele in Vapor`, inGames - gain, d.games.length === 1 ? largest : t`${d.games.length} Spiele, am größten: ${largest}`],
    ['frees', t`Wird beim Verkleinern frei`, gain, after],
    ['programs', t`Programme`, d.programs, t`Installierte Programme, ohne die Spiele in Vapor`],
    ['rest', t`Alles andere`, Math.max(0, d.total - d.free - inGames - d.programs), t`Eigene Dateien, Windows und Spiele, die Vapor nicht kennt`],
    ['free', t`Frei`, d.free, after || t`${Math.round(d.free / d.total * 100)} % vom Laufwerk`],
  ].filter(([, , size]) => size > 0);
  const note = el('small', { textContent: after });
  const nodes = [];
  const lit = (kind, text) => {
    for (const node of nodes) node.classList.toggle('on', node.dataset.part === kind);
    note.textContent = text;
  };
  const part = (node, kind, text) => {
    node.dataset.part = kind;
    node.onpointerenter = node.onfocus = () => lit(kind, text);
    node.onpointerleave = node.onblur = () => lit(null, after);
    nodes.push(node);
    return node;
  };
  return [
    el('div', { className: 'drive-head' }, el('b', { textContent: t`Laufwerk ${d.mount.replace('\\', '')}` }), el('span', { textContent: t`${gb(d.free)} von ${gb(d.total)} frei` })),
    el('div', { className: 'drive-bar', ariaHidden: 'true' }, ...parts.map(([kind, , size, text]) => {
      const node = part(el('i'), kind, text);
      node.style.setProperty('--share', size / d.total);
      return node;
    })),
    el('ul', {}, ...parts.map(([kind, name, size, text]) => part(el('li', { tabIndex: 0 }, el('span', { textContent: name }), el('b', { textContent: gb(size) })), kind, text))),
    note];
}

/** The drive `path` lies on, empty until it is measured. `frees`: bytes that the offered compression would give back. */
function driveSlot(path, frees = 0) {
  const node = el('div', { className: 'drive' });
  node.paint = () => {
    const d = drives.find(d => path.toUpperCase().startsWith(d.mount));
    node.hidden = !d;
    if (d) node.replaceChildren(...driveBox(d, frees));
  };
  node.paint();
  return node;
}

/** Shows what was measured last, then what is true now. Without an answer the bar just stays away. */
async function measureDrives() {
  const fresh = stale;
  stale = false;
  const paint = () => {
    $('driveBars').replaceChildren(...drives.map(d => driveSlot(d.mount)));
    document.querySelector('#storage .drive')?.paint?.();
  };
  paint();
  const now = await invoke('drives', { fresh }).catch(() => null);
  if (!now || JSON.stringify(now) === JSON.stringify(drives)) return;
  drives = now;
  keep('drives', drives);
  paint();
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
    return [line(t`Eingepackt: ${gb(s.disk)} statt ${gb(s.size)}`), small(s.place), driveSlot(s.place),
      choice(t`Entpacken`, 'restore', t`Danach wieder spielbar. Braucht ${gb(s.size)} freien Platz.`)];
  }
  if (s.state === 'moved') {
    return [line(s.size ? t`Liegt auf einer anderen Platte, ${used}` : t`Liegt auf einer anderen Platte, die gerade nicht angeschlossen ist`), small(s.place), driveSlot(s.place),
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
    driveSlot(g.dir, worth ? s.saves : 0),
    ...(s.ntfs && (worth || !compressed) ? [compressed
      ? choice(t`Wieder verkleinern`, 'compress', t`Ein Update hat das Spiel wieder größer gemacht.${saves}`)
      : choice(t`Spiel verkleinern`, 'compress', t`Windows speichert die Dateien kleiner. Du spielst ganz normal weiter.${saves || t` Lohnt sich hier kaum.`}`)] : []),
    ...(compressed ? [choice(t`Volle Größe`, 'uncompress', t`Speichert die Dateien wieder in voller Größe.`)] : []),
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
  measureDrives();
  // Measuring reads the whole folder, so the last sizes stand there meanwhile. The backend checks again before it does anything.
  const answer = invoke('storage_info', { id });
  const paint = s => s.state === 'none' ? $('storage').replaceChildren() : show(...storageBody(currentGame(), s));
  if (!paintTwice(`storage ${id}`, answer, () => id === current && !busy(), paint,
    () => answer.catch(e => show(el('div', { className: 'muted', textContent: tr(String(e)) }))))) show(...skeleton('text-line', 2));
}

/** The strip above the footer. With several games it counts all of them, the page of a game shows its own share. */
function paintJob() {
  const paused = waiting && !working;
  const all = working ? null : round;
  const now = paused ? null : job;
  const sum = all ?? now;
  // What Vapor does on its own only shows up once there is something to do.
  $('jobBar').hidden = !(queued || now || (squeezing && all));
  $('squeezeNow').disabled = queued;
  const what = stopping && !working ? t`Hört nach dieser Datei auf` : paused ? t`Pause, geht nach dem Spielen weiter` : now ? tr(now.what) : t`Sucht Spiele, bei denen es sich lohnt`;
  $('jobName').textContent = now?.name ?? t`Spiele verkleinern`;
  $('jobWhat').textContent = [all && t`Spiel ${all.at} von ${all.of}`, what].filter(Boolean).join(' · ');
  $('jobNumbers').replaceChildren(...(sum ? [
    `${jobShare(sum)} %`,
    sum.all ? t`${gb(sum.done)} von ${gb(sum.all)}` : '',
    now?.speed ? t`${Math.round(now.speed / 2 ** 20).toLocaleString(LOCALE)} MB/s auf dem Laufwerk` : '',
    paused ? '' : leftText(sum.left),
  ] : []).filter(Boolean).map(text => el('span', { textContent: text })));
  $('jobFill').style.width = `${jobShare(sum)}%`;
  $('jobFill').parentElement.ariaValueNow = String(jobShare(sum));
  $('jobStop').hidden = !squeezing || working;
  $('jobStop').disabled = stopping;
}
$('jobStop').onclick = () => run(async () => {
  stopping = true;
  paintJob();
  await invoke('storage_stop');
});

listen('storage-progress', ({ payload }) => {
  const other = job?.id !== payload.id;
  // The page was loaded anew while a round was running.
  if (payload.round && !squeezing) squeezing = queued = true;
  // The last one can arrive after its job has ended.
  if (!working && !squeezing) return;
  job = payload;
  if (payload.round) [round, waiting] = [payload.round, false];
  paintJob();
  if (!current) return;
  if (other) loadStorage();
  else document.querySelector('#storage .figure')?.paint?.();
});
listen('storage-wait', () => {
  if (!squeezing) return;
  waiting = true;
  if (!working) job = null;
  paintJob();
  if (current && !working) loadStorage();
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

async function squeezeAll(patient) {
  if (!squeezing && working && !patient) return;
  // Already at it on its own: then that round becomes the one the user asked for.
  squeezing = true;
  queued ||= patient;
  paintJob();
  try {
    await invoke('storage_auto', { patient });
  } catch (e) {
    await squeezed(null);
    throw e;
  }
}
/** The end of a round. `sum`: { freed, count, failed }, null = it could not run. */
async function squeezed(sum) {
  const [asked, stopped] = [queued, stopping];
  squeezing = queued = waiting = stopping = false;
  stale ||= sum?.count > 0;
  round = null;
  if (!working) job = null;
  paintJob();
  if (sum) {
    const { freed, count, failed } = sum;
    const saved = count === 1 ? t`${gb(freed)} gespart bei 1 Spiel` : t`${gb(freed)} gespart bei ${count} Spielen`;
    if (asked) say([count ? saved : stopped ? '' : t`Kein Spiel lässt sich noch lohnend verkleinern`, failed.length ? t`Nicht alle Dateien geschafft: ${failed.join(', ')}` : ''].filter(Boolean).join('. '));
    else if (count && !$('status').textContent) say(t`Automatisch verkleinert: ${gb(freed)} gespart`);
  }
  await refresh();
  showSaved();
  if (current) loadStorage();
}
listen('storage-done', ({ payload }) => squeezed(payload));
const squeezeQuietly = () => wantsSqueeze() && squeezeAll(false).catch(e => { lastError = String(e); });
$('squeezeNow').onclick = () => run(() => squeezeAll(true));
$('squeezeSwitch').onchange = e => run(async () => {
  localStorage.setItem('squeeze', e.target.checked ? 'on' : 'off');
  if (e.target.checked) squeezeQuietly();
  else if (!queued) await invoke('storage_stop');
});
setTimeout(squeezeQuietly, 60000); // the start belongs to the user
setInterval(squeezeQuietly, 3600000);
