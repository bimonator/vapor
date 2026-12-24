// News page: articles of many sites, offers and free games. Everything from outside is shown as text only.

const FEED_COUNTRY = new Intl.Locale(navigator.language).region ?? (LANG === 'de' ? 'DE' : 'US');
let feed = null;
let feedView = 'all';
let feedLoaded = 0;

// Steam pages open in the launcher, everything else in the browser.
const openArticle = url => /^https:\/\/store\.steampowered\.com\//.test(url) ? openLink(url) : run(() => invoke('open_article', { url }));

function ago(secs) {
  const minutes = Math.round((Date.now() / 1000 - secs) / 60);
  const format = new Intl.RelativeTimeFormat(LANG, { numeric: 'auto' });
  if (minutes < 60) return format.format(-Math.max(minutes, 1), 'minute');
  if (minutes < 24 * 60) return format.format(-Math.round(minutes / 60), 'hour');
  if (minutes < 7 * 24 * 60) return format.format(-Math.round(minutes / 1440), 'day');
  return day(secs);
}

function feedImage(url, className) {
  const spare = () => el('span', { className }, icon('news'));
  if (!url) return spare();
  const img = el('img', { src: url, alt: '', loading: 'lazy', className, referrerPolicy: 'no-referrer' });
  img.onerror = () => img.replaceWith(spare());
  return img;
}

/** Steam game an offer or article is about: from the shop link, else a game of the library named in the title. */
function gameIn(url, title) {
  const id = /^https:\/\/store\.steampowered\.com\/app\/(\d+)/.exec(url)?.[1];
  if (id) return Number(id);
  const named = games.filter(g => g.steam_id && g.name.length > 3 && title.toLowerCase().includes(g.name.toLowerCase()));
  return named.sort((a, b) => b.name.length - a.name.length)[0]?.steam_id;
}

const trailers = new Map(); // appid -> promise of the clip's address or null
/** While the pointer rests on a card, the short clip of its game plays silently on top of the picture. */
function withClip(card, appid, shot = '.shot') {
  if (!appid) return card;
  let clip = null;
  let waits = 0;
  const stop = () => {
    clearTimeout(waits);
    clip?.remove();
    clip = null;
  };
  card.addEventListener('pointerleave', stop);
  card.addEventListener('pointerenter', () => {
    if (reducedMotion.matches) return;
    stop();
    waits = setTimeout(async () => {
      if (!trailers.has(appid)) trailers.set(appid, invoke('trailer', { appid }).catch(() => null));
      const src = await trailers.get(appid);
      const under = card.querySelector(shot);
      if (!src || clip || !under || !card.matches(':hover')) return;
      clip = el('video', { className: 'clip', muted: true, loop: true, autoplay: true, playsInline: true, src });
      const video = clip;
      video.onplaying = () => video.classList.add('on');
      Object.assign(video.style, { left: `${under.offsetLeft}px`, top: `${under.offsetTop}px`, width: `${under.offsetWidth}px`, height: `${under.offsetHeight}px` });
      under.after(video);
    }, 300);
  });
  return card;
}

const article = (a, className) => withClip(el('button', { className, onclick: () => openArticle(a.url) },
  feedImage(a.image, 'shot'),
  el('span', { className: 'words' },
    el('small', { textContent: `${a.source} · ${ago(a.date)}` }),
    el('strong', { textContent: a.title }),
    el('span', { className: 'excerpt', textContent: a.text.length > 20 ? a.text : '' }))), gameIn(a.url, a.title));

function offer(o) {
  const until = o.until ? t`bis ${new Date(o.until * 1000).toLocaleDateString(LOCALE, { day: 'numeric', month: 'long' })}` : '';
  const price = el('span', { className: 'price' });
  if (o.percent && o.percent < 100) price.append(el('span', { className: 'cut', textContent: t`−${o.percent} %` }));
  if (/[1-9]/.test(o.base)) price.append(el('s', { textContent: o.base }));
  price.append(el('b', { textContent: o.price || t`Kostenlos` }));
  return withClip(el('button', { className: 'offer', title: o.title, onclick: () => openArticle(o.url) },
    feedImage(o.image, 'shot'),
    el('span', { className: 'words' },
      el('strong', { textContent: o.title }),
      el('small', { textContent: [o.shop, until].filter(Boolean).join(' · ') }),
      price)), gameIn(o.url, o.title));
}

function feedSection(title, className, nodes) {
  return nodes.length ? [el('section', {}, el('h2', { textContent: title }), el('div', { className }, ...nodes))] : [];
}

function renderFeed() {
  if (!feed) return;
  const source = $('feedSource').value;
  const articles = feed.articles.filter(a => !source || a.source === source);
  const offers = feed.offers.filter(o => !source || o.shop === source);
  const free = feed.free.filter(o => !source || o.shop === source);
  for (const b of document.querySelectorAll('[data-view]')) b.ariaPressed = String(b.dataset.view === feedView);
  slide(document.querySelector('.segments'));
  const wide = feedView === 'offers';
  const [lead, ...rest] = articles;
  const stories = lead ? [el('section', {}, article(lead, 'lead'), el('div', { className: 'stories' }, ...rest.map(a => article(a, 'story'))))] : [];
  const deals = [
    ...feedSection(t`Gerade kostenlos`, wide ? 'offers wide' : 'offers', (wide ? free : free.slice(0, 5)).map(offer)),
    ...feedSection(t`Angebote`, wide ? 'offers wide' : 'offers', (wide ? offers : offers.slice(0, 12)).map(offer)),
  ];
  const both = feedView === 'all' && stories.length && deals.length;
  $('feed').className = both ? 'split' : '';
  $('feed').replaceChildren(
    ...(wide ? [] : stories),
    ...(feedView === 'articles' ? [] : [el('div', { className: 'deals' }, ...deals)]));
  const nothing = wide ? !deals.length : feedView === 'articles' ? !stories.length : !stories.length && !deals.length;
  $('feedNote').textContent = nothing ? t`Hier gibt es gerade nichts.`
    : feed.failed.length ? t`Nicht erreichbar: ${feed.failed.join(', ')}` : '';
}

function renderFeedSources() {
  const select = $('feedSource');
  const chosen = select.value;
  const names = [...new Set([...feed.articles.map(a => a.source), ...feed.offers.map(o => o.shop), ...feed.free.map(o => o.shop)])].sort(new Intl.Collator(LANG).compare);
  select.replaceChildren(el('option', { value: '', textContent: t`Alle Quellen` }), ...names.map(n => el('option', { value: n, textContent: n })));
  select.value = names.includes(chosen) ? chosen : '';
}

// --- a new free game is worth a line above the library, once ---

const SEEN_FREE = 'seenFree';
function unseen(free, seen) {
  return free.filter(o => !seen.includes(o.url));
}

function renderBreaking(free) {
  const news = unseen(free, JSON.parse(localStorage.getItem(SEEN_FREE) ?? '[]'));
  $('breaking').hidden = !news.length;
  if (!news.length) return;
  const done = () => {
    localStorage.setItem(SEEN_FREE, JSON.stringify(free.map(o => o.url)));
    $('breaking').hidden = true;
  };
  const [first, ...more] = news;
  $('breaking').replaceChildren(
    feedImage(first.image, 'shot'),
    el('span', { className: 'words' },
      el('strong', { textContent: t`${first.title} gibt es gerade kostenlos` }),
      el('small', { textContent: [first.shop, more.length ? t`und ${more.length} weitere` : ''].filter(Boolean).join(' · ') })),
    el('button', { className: 'ghost', textContent: more.length ? t`Alle ansehen` : t`Ansehen`, onclick: () => {
      done();
      if (!more.length) return openArticle(first.url);
      feedView = 'offers';
      show('news');
    } }),
    el('button', { className: 'square', ariaLabel: t`Ausblenden`, title: t`Ausblenden`, onclick: done }, icon('close')));
}

const lookForFree = () => invoke('feed', { lang: LANG, country: FEED_COUNTRY, fresh: false }).then(f => renderBreaking(f.free)).catch(() => {});
setTimeout(lookForFree, 8000);
setInterval(lookForFree, 3600000);

/** The news of the last visit, without offers that are over by now. */
function lastFeed() {
  const old = kept(`feed ${LANG}`);
  const runs = o => !o.until || o.until > Date.now() / 1000;
  return old && { ...old, offers: old.offers.filter(runs), free: old.free.filter(runs) };
}

async function loadFeed(fresh = false) {
  if (feed && !fresh && Date.now() - feedLoaded < 15 * 60000) return renderFeed();
  $('feedRefresh').disabled = true;
  $('feedNote').textContent = '';
  slide(document.querySelector('.segments'));
  feed ??= lastFeed();
  if (feed) {
    renderFeedSources();
    renderFeed();
  } else {
    $('feed').className = '';
    $('feed').replaceChildren(...skeleton('feed-lead'), el('div', { className: 'stories' }, ...skeleton('feed-story', 8)));
  }
  try {
    feed = await invoke('feed', { lang: LANG, country: FEED_COUNTRY, fresh });
    feedLoaded = Date.now();
    keep(`feed ${LANG}`, feed);
    if (tab === 'news') {
      renderFeedSources();
      renderFeed();
    }
  } catch (e) {
    if (!feed) $('feed').replaceChildren();
    $('feedNote').textContent = tr(String(e));
  }
  $('feedRefresh').disabled = false;
}

$('feedRefresh').onclick = () => loadFeed(true);
$('feedSource').onchange = renderFeed;
for (const b of document.querySelectorAll('[data-view]')) b.onclick = () => { feedView = b.dataset.view; renderFeed(); };
