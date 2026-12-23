// Players and prices on the game page. The history is Vapor's own: it measures once an hour while it runs.

const svg = (tag, attrs, ...children) => {
  const node = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
  node.append(...children);
  return node;
};

/** [seconds, value] pairs as places between 0 and 1, and the values at the bottom and the top. */
function spots(points) {
  const [from, to] = [points[0][0], points.at(-1)[0]];
  const values = points.map(p => p[1]);
  const [low, high] = [Math.min(...values), Math.max(...values)];
  return { low, high, at: points.map(([time, value]) => [(time - from) / (to - from || 1), high === low ? .5 : 1 - (value - low) / (high - low)]) };
}

/** Step: the value holds until the next point, as prices do. */
const linePath = (at, step) => at.map(([x, y], i) => `${i ? step ? `H${x * 100}V` : `L${x * 100} ` : `M${x * 100} `}${y * 100}`).join('');

const moment = secs => new Date(secs * 1000).toLocaleString(LOCALE, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });

/** One line with a crosshair for mouse and arrow keys. show writes a value. */
function graph(points, { name, show, step = false }) {
  const { low, high, at } = spots(points);
  const cross = el('i', { className: 'cross', hidden: true });
  const dot = el('i', { className: 'dot', hidden: true });
  const tip = el('small', { className: 'graph-tip', hidden: true });
  const picture = svg('svg', { viewBox: '0 0 100 100', preserveAspectRatio: 'none', 'aria-hidden': 'true' },
    svg('path', { class: 'grid-line', d: 'M0 0H100M0 100H100' }), svg('path', { class: 'line', d: linePath(at, step) }));
  let on = points.length - 1;
  const mark = i => {
    on = Math.max(0, Math.min(points.length - 1, i));
    const [x, y] = at[on];
    cross.hidden = dot.hidden = tip.hidden = false;
    cross.style.left = dot.style.left = `${x * 100}%`;
    dot.style.top = `${y * 100}%`;
    tip.style.left = `${x * 100}%`;
    tip.style.translate = `${-x * 100}%`; // stays inside at both ends
    tip.textContent = `${show(points[on][1])} · ${moment(points[on][0])}`;
  };
  const clear = () => { cross.hidden = dot.hidden = tip.hidden = true; };
  const plot = el('div', {
    className: 'plot', tabIndex: 0, role: 'img',
    ariaLabel: t`${name} vom ${day(points[0][0])} bis ${day(points.at(-1)[0])}: zwischen ${show(low)} und ${show(high)}, zuletzt ${show(points.at(-1)[1])}`,
    onpointermove: e => {
      const box = plot.getBoundingClientRect();
      const x = (e.clientX - box.left) / box.width;
      let near = 0;
      at.forEach((p, i) => { if (Math.abs(p[0] - x) < Math.abs(at[near][0] - x)) near = i; });
      mark(near);
    },
    onpointerleave: clear, onblur: clear, onfocus: () => plot.matches(':focus-visible') && mark(on),
    onkeydown: e => {
      const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
      if (!by) return;
      e.preventDefault();
      e.stopPropagation();
      mark(on + by);
    },
  }, picture, cross, dot, tip);
  return el('div', { className: 'graph' }, plot,
    el('div', { className: 'scale', ariaHidden: 'true' }, el('small', { textContent: show(high) }), el('small', { textContent: high === low ? '' : show(low) })),
    el('small', { textContent: moment(points[0][0]) }));
}

function renderMarket(m) {
  $('market').replaceChildren();
  if (!m || (m.online == null && !m.price && !m.shops.length)) return;
  const whole = n => n.toLocaleString(LOCALE);
  const money = cents => (cents / 100).toLocaleString(LOCALE, { style: 'currency', currency: m.history.currency });
  const { players, prices } = m.history;
  const body = [];
  if (m.online != null) {
    body.push(el('div', { className: 'figure' }, el('b', { textContent: whole(m.online) }), el('span', { textContent: t`spielen gerade auf Steam` })));
    body.push(players.length > 1 ? graph(players, { name: t`Spieler`, show: whole })
      : el('small', { textContent: t`Vapor misst ab jetzt jede Stunde mit, solange es läuft. Der Graph beginnt mit der zweiten Messung` }));
  }
  if (m.price) {
    const price = el('span', { className: 'price' });
    if (m.percent) price.append(el('span', { className: 'cut', textContent: t`−${m.percent} %` }), el('s', { textContent: m.base }));
    price.append(el('b', { textContent: m.price }), el('small', { textContent: t`auf Steam` }));
    body.push(price);
    // The price of today holds until now.
    if (prices.length > 1) body.push(el('div', { className: 'low' }, graph([...prices, [Math.floor(Date.now() / 1000), prices.at(-1)[1]]], { name: t`Preis`, show: money, step: true })));
  }
  if (m.shops.length) body.push(el('div', { className: 'badges' }, ...m.shops.map(s =>
    el('button', { className: 'shop', title: t`${s.name} im Browser öffnen`, onclick: () => openArticle(s.url) }, s.name, el('b', { textContent: s.price })))));
  if (m.lowest) body.push(el('small', { textContent: t`Tiefster Preis bisher: ${m.lowest[0]} am ${day(m.lowest[1])}` }));
  if (m.shops.length || m.lowest) body.push(el('small', { textContent: t`Andere Shops in US-Dollar, von CheapShark` }));
  $('market').append(el('h3', { textContent: t`Spieler und Preis` }), el('div', { className: 'panel' }, ...body));
}

/** Game of the day: the installed game that most people play on Steam today. */
let daily = null; // [game id, players]
async function loadDaily() {
  daily = await invoke('daily').catch(() => null);
  renderDaily();
}
function renderDaily() {
  const g = daily && games.find(x => x.id === daily[0]);
  const box = $('daily');
  const fresh = g && (box.hidden || box.dataset.id !== g.id);
  box.hidden = !g;
  if (!g) return;
  box.dataset.id = g.id;
  setImage($('dailyArt'), g.hero ?? g.cover, 224);
  $('dailyName').textContent = g.name;
  $('dailyCount').textContent = t`Heute bis zu ${daily[1].toLocaleString(LOCALE)} Spieler`;
  box.title = t`Von deinen installierten Spielen spielen dieses heute die meisten auf Steam`;
  if (fresh) tipCrown();
}
/** The crown is lifted to the right once, like a hat. */
function tipCrown() {
  if (reducedMotion.matches) return;
  $('daily').querySelector('.crown').animate([{ rotate: '-14deg' }, { rotate: '26deg', translate: '6px -6px', offset: .4 }, { rotate: '26deg', translate: '6px -6px', offset: .6 }, { rotate: '-14deg' }], { duration: 1100, delay: 400, easing: 'cubic-bezier(.3, 0, .2, 1)' });
}
$('daily').onclick = () => show($('daily').dataset.id);
$('daily').onpointerenter = tipCrown;
loadDaily();

const collect = () => invoke('collect', { country: FEED_COUNTRY }).then(loadDaily, () => {}); // no network: the next hour is soon enough
setTimeout(collect, 20000);
setInterval(collect, 3600000);
