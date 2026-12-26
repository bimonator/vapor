// "Was zock ich heute": a stack of cards. Pull the top one off to either side, or let the ghost deal down to a surprise.

const MOODS = [
  [t`Ballern`, ['shooter', 'action', 'fighting']],
  [t`Geschichte erleben`, ['story', 'rpg', 'adventure']],
  [t`Welt erkunden`, ['openworld', 'survival']],
  [t`Grübeln`, ['strategy', 'puzzle', 'simulation']],
  [t`Gruseln`, ['horror']],
  [t`Gas geben`, ['racing', 'sports']],
  [t`Hüpfen`, ['platformer']],
  [t`Mit Freunden`, ['multi', 'coop']],
];
/** Ready to play: here and not packed. */
const ready = () => games.filter(g => !g.missing && !g.archive && !g.shelved);
const inMood = keys => ready().filter(g => !keys || g.labels.some(label => keys.includes(label)));

let pile = []; // the games on the stack, the top one first
let cards = []; // the nodes of the first few
let mood = null; // the chosen entry of MOODS
let deal = 0; // counts the surprises, an old one stops when something else happens
const SHOWN = 5;

function shuffled(list) {
  const out = [...list];
  for (let i = out.length - 1; i > 0; i--) {
    const k = Math.floor(Math.random() * (i + 1));
    [out[i], out[k]] = [out[k], out[i]];
  }
  return out;
}

const deckCard = g => el('div', { className: 'deck-card' }, g.cover ? artImg(g.cover, 336, { loading: 'eager', draggable: false }) : el('span', { textContent: g.name }));

/** Every card lies a little further to the side than the one above. */
function stack() {
  cards.forEach((node, i) => {
    node.style.zIndex = SHOWN - i;
    node.style.transform = `translate(${i * 5}px, ${i * 4}px) rotate(${i * 1.6}deg)`;
  });
}

function showTop() {
  const g = pile[0];
  $('tipName').textContent = g.name;
  $('tipMeta').textContent = g.playtime ? t`${formatTime(g.playtime)} gespielt` : t`Noch nicht gespielt`;
}

function lay(games) {
  pile = games;
  cards = pile.slice(0, SHOWN).map(deckCard);
  $('deck').replaceChildren(...cards);
  stack();
  showTop();
}

/** The top card flies off to one side (-1 or 1) and goes back in at the bottom. windup: it leans back first, a card from the hand is moving already. */
function throwCard(side, windup = false) {
  if (pile.length < 2) return stack();
  const node = cards.shift();
  const from = node.style.transform;
  node.style.pointerEvents = 'none';
  node.style.zIndex = SHOWN + 1;
  const lean = windup ? [{ transform: `translate(${side * -26}px, 4px) rotate(${side * -5}deg)`, opacity: 1, offset: .34, easing: 'cubic-bezier(.5, 0, .75, .4)' }] : [];
  node.animate([{ transform: from, opacity: 1, easing: windup ? 'cubic-bezier(.3, 0, .3, 1)' : 'cubic-bezier(.3, 0, .6, 1)' }, ...lean, { opacity: 1, offset: .7 }, { transform: `translate(${side * 460}px, 40px) rotate(${side * 28}deg)`, opacity: 0 }],
    { duration: reducedMotion.matches ? 0 : windup ? 560 : 380, fill: 'forwards' }).finished.then(() => node.remove());
  pile.push(pile.shift());
  const last = deckCard(pile[Math.min(SHOWN, pile.length) - 1]);
  cards.push(last);
  $('deck').append(last);
  stack();
  showTop();
}

/** By hand: whatever the ghost is doing, it stops. */
function pull(side, windup = true) {
  deal++;
  dealer('open');
  throwCard(side, windup);
}

function renderPick() {
  renderWall();
  deal++;
  dealer('open');
  const list = ready();
  const moods = MOODS.filter(([, keys]) => inMood(keys).length);
  if (!moods.includes(mood)) mood = null;
  $('pickNone').hidden = list.length > 0;
  $('pickTable').hidden = $('surprise').hidden = !list.length;
  $('moods').replaceChildren(...moods.map(entry => chip(entry[0], entry === mood, { onclick: () => {
    mood = entry === mood ? null : entry; // a second click takes it back
    renderPick();
  } })));
  if (list.length) lay(shuffled(inMood(mood?.[1])));
}

/** Puts the surprise where it lies on top after `throws` cards. The top card stays, it is thrown first. */
function seat(list, surprise, throws) {
  const out = list.filter(g => g !== surprise);
  out.splice(throws % list.length, 0, surprise);
  return out;
}

async function surpriseMe() {
  const round = ++deal;
  if (pile.length > 1) {
    const surprise = pile[1 + Math.floor(Math.random() * (pile.length - 1))];
    let throws = reducedMotion.matches ? 1 : Math.max(9, Math.min(16, pile.length - 1));
    if (throws % pile.length === 0) throws++; // that is the card on top now
    lay(seat(pile, surprise, throws));
    dealer('dealing');
    for (let i = 0; i < throws; i++) {
      throwCard(i % 2 ? 1 : -1, i === 0);
      if (i === 0) await new Promise(done => setTimeout(done, 200)); // let it lean back
      // Quick at first, slower towards the last card.
      await new Promise(done => setTimeout(done, 60 + 200 * (i / throws) ** 4));
      if (round !== deal) return;
    }
  }
  dealer('happy');
  cards[0].classList.add('tip');
}

// The top card follows the hand. Far enough or fast enough and it is gone, else it slides back.
let grip = null;
$('deck').onpointerdown = e => {
  if (e.button !== 0) return;
  deal++;
  if ($('dealer').className === 'dealing') dealer('open');
  grip = { x: e.clientX, y: e.clientY, at: e.timeStamp, node: cards[0] };
  $('deck').setPointerCapture(e.pointerId);
};
$('deck').onpointermove = e => {
  if (!grip) return;
  const x = e.clientX - grip.x;
  grip.node.classList.add('held');
  grip.node.style.transform = `translate(${x}px, ${(e.clientY - grip.y) * .4}px) rotate(${x * .06}deg)`;
};
$('deck').onpointerup = $('deck').onpointercancel = e => {
  if (!grip) return;
  const { x: from, at, node } = grip;
  const x = e.clientX - from;
  grip = null;
  node.classList.remove('held');
  if (e.type === 'pointercancel') return stack();
  if (Math.abs(x) < 6) { stack(); return show(pile[0].id); }
  if (Math.abs(x) > 90 || Math.abs(x) / Math.max(e.timeStamp - at, 1) > .5) pull(Math.sign(x), false);
  else stack();
};
document.addEventListener('keydown', e => {
  const side = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
  if (!side || tab !== 'pick' || web || !pile.length || e.target.closest('input, select, dialog, [popover]')) return;
  e.preventDefault();
  pull(side, !e.repeat);
});

$('pickTab').onclick = () => show('pick');
$('surprise').onclick = surpriseMe;
$('deckLeft').onclick = () => pull(-1);
$('deckRight').onclick = () => pull(1);
$('tipPlay').onclick = () => play(pile[0].id, $('tipPlay'));
$('tipOpen').onclick = () => show(pile[0].id);

// The ghost sits on the stack, follows the cards and is happy about the last one.
const dealerArt = ghost();
$('dealer').append(dealerArt);
enliven(dealerArt, $('dealer'));
function dealer(state) {
  $('dealer').className = state;
  wallSpeed(state === 'dealing' ? 8 : 1);
  dealerArt.dataset.mood = state === 'happy' ? 'happy' : 'open';
  if (state === 'happy' && !reducedMotion.matches) ACTS.hop(dealerArt);
}
