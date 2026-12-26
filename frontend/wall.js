// The wall behind "Was zock ich heute": the user's own library as tilted rows of banners, drifting slowly.

const WALL_ROWS = 7;
const WALL_SIZE = [276, 129]; // as in styles.css
const WALL_TILES = 7; // per row, laid twice so that a row can drift without an end
let wallKey = null; // the pictures that hang there

/** Banner with the logo of the game, painted once in the size it is seen: full banners would need hundreds of MB. */
async function wallTile(g) {
  const pictures = await Promise.all([g.hero ?? g.cover, g.hero && g.logo].map(async file => {
    if (!file) return null;
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.src = picture(file, 400 / devicePixelRatio);
    return img.decode().then(() => img, () => null);
  }));
  const [back, logo] = pictures;
  if (!back) return null;
  const canvas = el('canvas', { width: WALL_SIZE[0], height: WALL_SIZE[1] });
  const pen = canvas.getContext('2d');
  const put = (img, scale, x, y) => pen.drawImage(img, (WALL_SIZE[0] - img.naturalWidth * scale) * x, (WALL_SIZE[1] - img.naturalHeight * scale) * y, img.naturalWidth * scale, img.naturalHeight * scale);
  put(back, Math.max(WALL_SIZE[0] / back.naturalWidth, WALL_SIZE[1] / back.naturalHeight), .6, .3);
  if (logo?.naturalWidth) {
    pen.shadowColor = 'rgb(0 0 0 / .8)';
    pen.shadowBlur = 12;
    put(logo, Math.min(174 / logo.naturalWidth, 75 / logo.naturalHeight), .5, .5);
  }
  return canvas;
}

/** Its pictures are only worth their memory while they are seen. */
function clearWall() {
  wallKey = null;
  $('wall').replaceChildren();
}

async function renderWall() {
  const list = games.filter(g => (g.hero || g.cover) && !g.hidden && !g.shelved);
  const key = list.map(g => g.id + g.hero + g.logo).join();
  if (key === wallKey) return;
  wallKey = key;
  $('wall').replaceChildren();
  if (!list.length) return;
  const mixed = shuffled(list);
  const picks = Array.from({ length: WALL_ROWS * WALL_TILES }, (_, i) => mixed[i % mixed.length]);
  const rows = Array.from({ length: WALL_ROWS }, () => el('div', { className: 'wall-row' }));
  $('wall').append(el('div', {}, ...rows));
  const places = picks.map((_, i) => {
    const pair = [el('span'), el('span')];
    pair.forEach(node => { node.style.transitionDelay = `${Math.random() * .4}s`; });
    return { row: rows[i % WALL_ROWS], pair };
  });
  for (const half of [0, 1]) for (const { row, pair } of places) row.append(pair[half]);
  const painted = new Map(); // a small library hangs the same picture several times
  for (const [i, g] of picks.entries()) {
    if (!painted.has(g.id)) painted.set(g.id, await wallTile(g));
    if (key !== wallKey) return; // the library changed meanwhile
    const canvas = painted.get(g.id);
    if (!canvas) continue;
    for (const node of places[i].pair) {
      const copy = el('canvas', { width: WALL_SIZE[0], height: WALL_SIZE[1] });
      copy.getContext('2d').drawImage(canvas, 0, 0);
      node.append(copy);
      node.className = 'here';
    }
  }
}

/** The wall rushes while the ghost deals and calms down with the last card. */
function wallSpeed(rate) {
  for (const a of $('wall').getAnimations({ subtree: true })) if (a.animationName === 'drift') a.updatePlaybackRate(rate);
}
