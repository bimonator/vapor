// Pixel art drawn in code: the tools, the ghost and the six worlds of the themes. Every canvas here is small and blown up by CSS.

const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');
const TAU = Math.PI * 2;
const dot = (pen, x, y, w, h, color) => { pen.fillStyle = color; pen.fillRect(Math.round(x), Math.round(y), w, h); };

/** Draws rows of letters, `colors` says what each letter looks like. Unknown letters stay empty. */
function sprite(pen, rows, colors, x, y) {
  rows.forEach((row, j) => [...row].forEach((c, i) => colors[c] && dot(pen, x + i, y + j, 1, 1, colors[c])));
}

/** Filled ellipse without soft edges. `color` may be a function of the row (-1 top, 1 bottom). */
function disc(pen, cx, cy, rx, color, ry = rx) {
  for (let y = -Math.floor(ry); y <= ry; y++) {
    const half = Math.round(rx * Math.sqrt(1 - (y / (ry + .5)) ** 2));
    dot(pen, Math.round(cx) - half, Math.round(cy) + y, half * 2 + 1, 1, typeof color === 'function' ? color(y / ry) : color);
  }
}

/** A bough along a curve through four points, `from` thick at the start and `to` at the end. */
function bough(pen, [a, b, c, d], from, to, color) {
  for (let i = 0; i <= 160; i++) {
    const t = i / 160;
    const u = 1 - t;
    const at = k => u ** 3 * a[k] + 3 * u * u * t * b[k] + 3 * u * t * t * c[k] + t ** 3 * d[k];
    disc(pen, at(0), at(1), from + (to - from) * t, color);
  }
}

/** Ground below a line: `top(x)` is its height, `color` the fill. */
function land(pen, x0, x1, bottom, top, color) {
  for (let x = x0; x < x1; x++) dot(pen, x, top(x), 1, bottom - Math.round(top(x)), color);
}

// The same numbers every time, so a world looks the same at every start.
function dice(seed) {
  return () => {
    seed = seed + 0x6D2B79F5 | 0;
    let t = Math.imul(seed ^ seed >>> 15, 1 | seed);
    t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t;
    return ((t ^ t >>> 14) >>> 0) / 4294967296;
  };
}

// --- one slow clock for all pixel art, it stands still while nobody looks ---

const clock = new Set();
let ticked = 0;
let artTime = 0;
function tick(now) {
  requestAnimationFrame(tick);
  if (now - ticked < 80 || reducedMotion.matches || document.body.classList.contains('away')) return;
  artTime += Math.min(now - ticked, 160) / 1000;
  ticked = now;
  for (const draw of clock) draw(artTime);
}
requestAnimationFrame(tick);

// --- the ghost ---

const MINI = [
  '...oooo...',
  '..owwwwo..',
  '.owwwwwwo.',
  'owwwwwwwwo',
  'owwwwwwwlo',
  'olwwwwwllo',
  '.omllllmo.',
  '..ooommo..',
  '....odo...',
];
const INK = '#17152e';
// Its shadows take the colour of the theme.
const ghostColors = () => THEMES[theme].ghost;

function miniGhost(pen, x, y, mood = 'open', look = 0) {
  sprite(pen, MINI, ghostColors(), x, y);
  if (mood === 'open') for (const i of [3, 6]) dot(pen, x + i + look, y + 3, 1, 2, INK);
  if (mood === 'happy') for (const i of [2, 6]) { dot(pen, x + i, y + 4, 1, 1, INK); dot(pen, x + i + 1, y + 3, 1, 1, INK); if (i === 2) dot(pen, x + 4, y + 4, 1, 1, INK); else dot(pen, x + 8, y + 4, 1, 1, INK); }
}

// --- the worlds. Each is painted into a corner of 150 x 110, `drift` may use the whole canvas ---

const CORNER = [150, 110];
const wrap = (v, n) => ((v % n) + n) % n;

function blossom(pen, x, y, white = '#fff4f6') {
  sprite(pen, ['.w.', 'wcw', '.w.'], { w: white, c: '#e8628c' }, x - 1, y - 1);
}

const WORLDS = {
  sakura: {
    still(pen, r) {
      const bark = '#1d1019';
      const boughs = [
        [[[150, 112], [128, 84], [152, 48], [112, 26]], 13, 4],
        [[[136, 62], [118, 50], [96, 62], [62, 50]], 6, 1],
        [[[118, 30], [92, 14], [66, 24], [26, 12]], 4, 1],
        [[[138, 48], [146, 26], [140, 12], [150, -4]], 6, 4],
        [[[134, 82], [116, 80], [108, 90], [88, 84]], 4, 1],
        [[[72, 21], [58, 28], [52, 32], [40, 32]], 1.5, 0],
        [[[92, 56], [82, 66], [76, 68], [66, 68]], 1.5, 0],
      ];
      for (const [path, a, b] of boughs) bough(pen, path.map(([x, y]) => [x - 1, y - 1]), a, b, '#6b4054');
      for (const [path, a, b] of boughs) bough(pen, path, a, b, bark);
      const clouds = [[28, 12, 11], [42, 32, 9], [50, 16, 10], [72, 12, 12], [94, 14, 11], [62, 50, 10], [80, 53, 8], [66, 69, 7], [100, 46, 7], [116, 12, 12], [136, 8, 12], [147, 26, 9], [90, 84, 8], [104, 82, 6], [146, 62, 7]];
      const shades = ['#c9587f', '#e57f9f', '#f59fb7', '#ffc2d0'];
      shades.forEach((color, k) => {
        for (const [x, y, size] of clouds) {
          for (let i = 0; i < size * 1.6; i++) {
            const [a, far] = [r() * TAU, Math.sqrt(r()) * size];
            disc(pen, x + Math.cos(a) * far * 1.3 - k * .5, y + Math.sin(a) * far * .62 - k * 1.5 + 2, 1 + r() * (2.4 - k * .4), color);
          }
        }
      });
      for (const [x, y, size] of clouds) for (let i = 0; i < size / 2.2; i++) blossom(pen, x + (r() - .5) * size * 2.2, y - 2 + (r() - .5) * size);
      miniGhost(pen, 106, 45, 'happy');
    },
    drift(pen, t, w, h) {
      for (let i = 0; i < 26; i++) {
        const speed = 7 + i % 5 * 2;
        const y = wrap(i * 47 + t * speed, h + 12) - 6;
        const x = wrap(w - i * 61 - t * speed * 1.3 + Math.sin(t * 1.2 + i) * 5, w * 1.2) - w * .1;
        const flat = Math.floor(t * 3 + i) % 3;
        dot(pen, x, y, flat === 1 ? 1 : 2, flat === 2 ? 1 : 2, ['#ffc2d0', '#f59fb7', '#fff4f6'][i % 3]);
      }
    },
  },

  nacht: {
    still(pen, r) {
      const row = (count, low, high, color, lit, chance, edge) => {
        let x = -2;
        for (let i = 0; i < count; i++) {
          const wide = 11 + Math.floor(r() * 13);
          // Low towards the middle of the window, high in the corner.
          const tall = (low + r() * (high - low)) * (.42 + .58 * Math.min(1, (x + wide) / 120));
          const top = Math.round(110 - tall);
          dot(pen, x, top, wide, tall + 1, color);
          dot(pen, x, top, wide, 1, edge);
          dot(pen, x + wide - 1, top, 1, tall, edge);
          if (r() > .5) dot(pen, x + 3, top - 3, 5, 3, color);
          if (r() > .6) dot(pen, x + wide - 5, top - 8, 1, 8, color);
          for (let wy = top + 4; wy < 108; wy += 4) for (let wx = x + 2; wx < x + wide - 3; wx += 3) if (r() < chance) dot(pen, wx, wy, 2, 1, lit[Math.floor(r() * lit.length)]);
          x += wide + (r() > .7 ? 2 : 0);
          if (x > 150) break;
        }
      };
      row(16, 60, 104, '#35386a', ['#6a5f9e', '#8a6aa8', '#565a9a'], .5, '#434780');
      row(16, 40, 84, '#22264f', ['#f08aa0', '#ffc77d', '#7f8fe0', '#d86a94'], .34, '#30356a');
      row(16, 18, 50, '#12142e', ['#ffcf8a', '#ff8f7a', '#ffe3b0'], .26, '#262a56');
      // billboard with the ghost, a tower sign and a noodle bar
      dot(pen, 97, 50, 1, 60, '#0b0d20'); dot(pen, 117, 50, 1, 60, '#0b0d20');
      dot(pen, 92, 38, 31, 19, '#0b0d20'); dot(pen, 93, 39, 29, 17, '#1b2350');
      for (let y = 40; y < 56; y += 2) dot(pen, 93, y, 29, 1, '#222c62');
      dot(pen, 134, 30, 9, 36, '#0b0d20');
      dot(pen, 45, 83, 23, 11, '#0b0d20');
      // the railway
      dot(pen, 0, 101, 150, 3, '#090a1a'); dot(pen, 0, 100, 150, 1, '#343a70');
      for (let x = 8; x < 150; x += 24) dot(pen, x, 104, 4, 6, '#090a1a');
    },
    live(pen, t) {
      const on = (i, off = .06) => Math.sin(t * 2.3 + i * 5) * Math.sin(t * 7.1 + i) < 1 - off * 4;
      miniGhost(pen, 102, 42 + Math.round(Math.sin(t * 2)), Math.floor(t / 4) % 3 === 1 ? 'happy' : 'open');
      if (on(1)) {
        sprite(pen, ['ppppp', 'p...p', 'ppppp', '..p..', 'ppppp', '.....', 'p.p.p', 'ppppp', 'p.p.p', '.....', 'ppppp', '..p..', '.ppp.', 'p.p.p', '.....', 'ppppp', 'p...p', 'p.p.p', 'ppppp'], { p: '#ff6fa8' }, 136, 33);
        dot(pen, 134, 30, 9, 1, '#ff6fa8'); dot(pen, 134, 65, 9, 1, '#ff6fa8');
      }
      if (on(2)) {
        dot(pen, 45, 83, 23, 1, '#6fd8e8'); dot(pen, 45, 93, 23, 1, '#6fd8e8');
        sprite(pen, ['....o.o....o...', '...o.o....o.o..', 'wwwwwwww..o.o..', '.wwwwww..ooooo.', '..wwww....o.o..', '...ww.....o.o..'], { w: '#ffcf8a', o: '#ff8f7a' }, 49, 85);
      }
      // red lamps on the roofs
      if (Math.floor(t * 1.2) % 2) { dot(pen, 138, 27, 1, 2, '#ff5d5d'); dot(pen, 100, 36, 1, 1, '#ff5d5d'); }
      // a window changes now and then
      for (let i = 0; i < 9; i++) if (Math.floor(t / (5 + i) + i) % 2) dot(pen, 6 + i * 16, 78 + i * 7 % 18, 2, 1, '#ffe3b0');
      const train = wrap(t, 14) * 34 - 70;
      if (train < 160) {
        dot(pen, train, 94, 62, 6, '#3a4182');
        dot(pen, train, 94, 62, 1, '#5a64b4');
        for (let i = 0; i < 12; i++) dot(pen, train + 2 + i * 5, 96, 3, 2, '#ffe3b0');
        dot(pen, train + 30, 94, 1, 6, '#12142e');
        dot(pen, train + 62, 97, 2, 1, '#fff6d8');
      }
    },
    drift(pen, t, w, h) {
      // fine rain, only in the corner side
      for (let i = 0; i < 30; i++) {
        const y = wrap(i * 53 + t * 90, h);
        const x = w - wrap(i * 37 + t * 12, w * .6);
        dot(pen, x, y, 1, 3, 'rgb(140 160 240 / .28)');
      }
    },
  },

  koi: {
    still(pen, r) {
      const shore = x => 110 - 84 * Math.sqrt(Math.max(0, 1 - ((x - 158) / 158) ** 2)) + Math.sin(x * .3) * 1.5 + Math.sin(x * .11) * 2;
      const bands = [[0, '#8ec45a'], [9, '#6db552'], [20, '#4aa554'], [34, '#2f9254'], [52, '#1d7c54'], [70, '#136850']];
      land(pen, 2, 150, 110, x => shore(x) - 2, '#24402f');
      land(pen, 2, 150, 110, x => shore(x) - 1, '#39603c');
      bands.forEach(([down, color], k) => land(pen, 4, 150, 110, x => Math.min(110, Math.max(shore(x) + 1, 27 + down + (k ? Math.sin(x * .18 + k) * 1.5 : 0))), color));
      // cairn
      for (const [y, half, tall] of [[58, 22, 5], [51, 18, 4], [45, 14, 4], [39, 10, 3], [34, 6, 3]]) {
        disc(pen, 124, y + 1, half + 1, '#1b222c', tall);
        disc(pen, 124, y, half, k => k < -.5 ? '#8d98a6' : k < .1 ? '#626d7c' : '#444e5c', tall - 1);
      }
      for (let i = 0; i < 9; i++) dot(pen, 124 - 18 + i * 1.5 + r() * 3, 64 + i * 1.5, 33 - i * 3, 1, i % 2 ? '#1d7c54' : '#17594a');
      miniGhost(pen, 119, 22, 'happy');
      // lily pads
      for (const [x, y, size] of [[62, 66, 7], [52, 72, 5], [96, 100, 8]]) {
        disc(pen, x, y + 1, size, '#0f5743', size * .42);
        disc(pen, x, y, size, '#7cc25a', size * .42);
        dot(pen, x + 1, y - 1, size, 1, '#2f9254');
      }
      sprite(pen, ['....w....', '.w.www.w.', '.wwpwpww.', 'wwpprppww', '.wwrrrww.', '..wwwww..'], { w: '#fffaf5', p: '#f8cdbf', r: '#e8502f' }, 58, 60);
      sprite(pen, ['...w...', 'w.wpw.w', 'wwprpww', '.wwrww.'], { w: '#fffaf5', p: '#f8cdbf', r: '#e8502f' }, 93, 96);
    },
    live(pen, t) {
      // ripples
      for (let i = 0; i < 9; i++) {
        const age = wrap(t * .35 + i * .37, 1);
        const wide = Math.round(3 + age * 9);
        dot(pen, 40 + i * 12 - wide / 2, 72 + i * 23 % 36, wide, 1, age < .5 ? '#8fd6a0' : '#3fa873');
      }
      const fish = (path, base, spot, back) => {
        const at = s => path(t - s * .11);
        const [tx, ty] = at(17);
        const [ux, uy] = at(20 + Math.sin(t * 6) * .5);
        for (const [s, r] of [[17, 1], [15, .6], [13, .8], [11, 1.3], [9, 1.9], [7, 3], [5, 3.4], [3, 3], [1, 1.7], [0, 1.2]]) disc(pen, at(s)[0] + 1, at(s)[1] + 3, r, back);
        // tail and side fins
        const side = (s, k, long, color) => {
          const [[x1, y1], [x2, y2]] = [at(s + 1), at(s - 1)];
          const far = Math.hypot(x2 - x1, y2 - y1) || 1;
          const [nx, ny] = [-(y2 - y1) / far * k, (x2 - x1) / far * k];
          for (let i = 0; i < long; i += .5) dot(pen, at(s)[0] + nx * (1.5 + i) - (x2 - x1) / far * i * .7, at(s)[1] + ny * (1.5 + i) - (y2 - y1) / far * i * .7, 2, 1, color);
        };
        for (const k of [-1, 1]) { side(5, k, 6, '#d9dde2'); side(16, k, 5, '#e9ecef'); side(15, k, 3, '#cfd5da'); }
        dot(pen, tx, ty, 2, 1, '#e9ecef'); dot(pen, ux, uy, 1, 1, '#e9ecef');
        for (let s = 16; s >= 0; s--) {
          const fat = [1.8, 2.5, 3, 3.4, 3.6, 3.6, 3.5, 3.3, 3, 2.7, 2.3, 1.9, 1.6, 1.3, 1, .8, .7][s];
          disc(pen, at(s)[0], at(s)[1], fat, spot[s] === 'r' ? '#ee4d24' : base);
        }
      };
      fish(k => [78 + Math.cos(k * .55) * 40, 88 + Math.sin(k * .55) * 13 + Math.sin(k * 3) * .8], '#fbfbfb', 'wrrrwwrrrwwrrwwww', '#0f5743');
      fish(k => [106 + Math.cos(2 - k * .42) * 34, 84 + Math.sin(2 - k * .42) * 14 + Math.sin(k * 3) * .8], '#fbfbfb', 'wwwrrrrwwwrrrwwww', '#0f5743');
      // reeds sway in front
      [[8, 32, 0], [13, 42, 1], [18, 26, 0], [128, 44, 0], [134, 56, 1], [139, 38, 0], [144, 62, 1], [148, 46, 0]].forEach(([x, tall, head], i) => {
        const lean = Math.sin(t * .9 + i * .7) * 2.5 + (x < 60 ? 3 : -4);
        for (let k = 0; k < tall; k++) dot(pen, x + lean * (k / tall) ** 2, 110 - k, k < tall * .6 ? 2 : 1, 1, i % 3 === 1 ? '#a9d25c' : i % 3 ? '#4f9a48' : '#1c5a45');
        if (head) { dot(pen, x + lean - 1, 110 - tall - 7, 3, 8, '#e8502f'); dot(pen, x + lean - 1, 110 - tall - 7, 1, 7, '#ff8a5c'); }
      });
    },
    drift(pen, t, w, h) {
      // fireflies
      for (let i = 0; i < 12; i++) {
        if (Math.sin(t * 1.6 + i * 2) < 0) continue;
        dot(pen, w - 20 - wrap(i * 41, w * .6) + Math.sin(t * .5 + i) * 9, h * .3 + wrap(i * 29, h * .55) + Math.cos(t * .7 + i) * 6, 1, 1, i % 2 ? '#e8ffa0' : '#c4f078');
      }
    },
  },

  wueste: {
    still(pen, r) {
      const glow = ['#ffe9a8', '#ffd98a', '#ffc470', '#ffab5e', '#ff9155', '#f97757', '#e8605c'];
      disc(pen, 104, 52, 33, k => glow[Math.min(6, Math.floor((k + 1) * 3.5))]);
      for (const [y, tall] of [[62, 1], [68, 1], [73, 2]]) dot(pen, 66, y, 80, tall, '#b9475a');
      // table mountains
      const mesa = (x, wide, top, color, light) => {
        for (let y = top; y < 90; y++) {
          const grow = Math.floor(Math.max(0, y - top - 9) * .6) + (y > top + 4 ? 1 : 0);
          dot(pen, x - grow, y, wide + grow * 2, 1, color);
          dot(pen, x - grow, y, Math.round(wide * .28), 1, light);
          if ((y - top) % 6 === 3) dot(pen, x - grow + 2, y, wide - 4, 1, light);
        }
      };
      mesa(28, 20, 60, '#8b3a55', '#a94c5b');
      mesa(120, 26, 50, '#7c3150', '#a04458');
      mesa(56, 9, 66, '#9a4358', '#b9575c');
      const dune = (f, color, shade) => {
        land(pen, 0, 150, 110, f, color);
        for (let x = 0; x < 150; x++) if (f(x + 1) > f(x)) dot(pen, x, f(x) + 1, 1, 3 + (f(x + 1) - f(x)) * 26, shade);
      };
      const rise = x => 9 * Math.max(0, 1 - x / 34) ** 2 * 3; // runs out flat to the left
      dune(x => 82 + Math.sin(x * .055 + 1) * 5 + rise(x), '#e88a4c', '#c9653f');
      dune(x => 91 + Math.sin(x * .042 + 3.4) * 6 + rise(x) * .7, '#d8733f', '#a94c3c');
      dune(x => 101 + Math.sin(x * .036 + 5) * 5 + rise(x) * .3, '#a9503c', '#7c3440');
      const cactus = (x, y, tall, thick) => {
        const [body, light, dark] = ['#2f6b4a', '#58996a', '#1d4738'];
        const stem = (sx, sy, high) => { dot(pen, sx, sy - high, thick, high, body); dot(pen, sx + 1, sy - high - 1, thick - 2, 1, body); dot(pen, sx + 1, sy - high + 1, 1, high - 1, light); dot(pen, sx + thick - 1, sy - high, 1, high, dark); };
        stem(x, y, tall);
        dot(pen, x - thick, y - tall * .4, thick, 3, body); stem(x - thick - 1, y - tall * .4 + 3, tall * .38);
        dot(pen, x + thick, y - tall * .55, thick, 3, body); stem(x + thick + 1, y - tall * .55 + 3, tall * .3);
        dot(pen, x + 1, y - tall - 2, 2, 1, '#ff8fa8');
      };
      cactus(130, 106, 42, 6);
      cactus(84, 99, 20, 4);
      cactus(36, 104, 13, 3);
      for (let i = 0; i < 24; i++) dot(pen, r() * 150, 98 + r() * 12, 2, 1, i % 2 ? '#c9653f' : '#7c3440');
      dot(pen, 98, 103, 9, 4, '#7c3440'); dot(pen, 99, 101, 6, 3, '#94484a');
    },
    live(pen, t) {
      // the ghost peeps out behind the stone
      const up = Math.sin(t * .5) > .3 ? 0 : 4;
      pen.save(); pen.beginPath(); pen.rect(90, 80, 30, 22); pen.clip();
      miniGhost(pen, 98, 94 + up);
      pen.restore();
      // tumbleweed
      const x = 170 - wrap(t, 17) * 16;
      if (x > -14) {
        const y = 97 - Math.abs(Math.sin(t * 2.4)) * 6;
        for (let i = 0; i < 14; i++) dot(pen, x + Math.cos(i * 1.7 - t * 4) * (1 + i % 5), y + Math.sin(i * 1.7 - t * 4) * (1 + i % 5), 1, 1, i % 3 ? '#8a5a34' : '#c58d52');
      }
      // two birds
      for (const [i, bx] of [wrap(t * 6, 190) - 20, wrap(t * 6 + 12, 190) - 20].entries()) {
        const flap = Math.floor(t * 4 + i) % 2;
        const y = 24 + i * 6 + Math.sin(t + i) * 2;
        dot(pen, bx - 2, y - flap, 2, 1, '#4a2036'); dot(pen, bx, y + 1 - flap, 1, 1, '#4a2036'); dot(pen, bx + 1, y - flap, 2, 1, '#4a2036');
      }
    },
    drift(pen, t, w, h) {
      for (let i = 0; i < 18; i++) dot(pen, w - wrap(i * 43 + t * (14 + i % 4 * 6), w * .8), h - 6 - i * 19 % (h * .4) + Math.sin(t + i) * 2, i % 3 ? 1 : 2, 1, 'rgb(255 200 140 / .6)');
    },
  },

  weltall: {
    behind: true, // stars do not shine through a planet
    still(pen, r) {
      const [cx, cy, size] = [112, 76, 34];
      const bands = ['#f3b6e0', '#d98fe0', '#e6a4e4', '#b36fd8', '#c584e2', '#8f56c8', '#a76bd6', '#7443b0'];
      const ring = (front) => {
        for (const [far, color] of [[1.9, '#6a4a9c'], [1.82, '#e9c8ff'], [1.74, '#b892e8'], [1.64, '#8c68c4'], [1.5, '#d3aef6']]) {
          for (let a = 0; a < TAU; a += .006) {
            if ((Math.sin(a) > 0) !== front) continue;
            const [x, y] = [Math.cos(a) * size * far, Math.sin(a) * size * far * .26];
            dot(pen, cx + x * .95 + y * .3, cy - x * .3 + y, 1, 1, color);
          }
        }
      };
      ring(false);
      for (let y = -size; y <= size; y++) {
        const half = Math.round(size * Math.sqrt(1 - (y / (size + .5)) ** 2));
        for (let x = -half; x <= half; x++) {
          const bent = y + x * .3 + Math.sin(x * .15) * 1.2;
          const base = bands[Math.floor(wrap(bent + size, 64) / 8)];
          // the shadow side is dithered in, as the old machines did
          const dark = (x * .8 + y * .62) / size + ((x + y) % 2 ? .08 : -.08);
          dot(pen, cx + x, cy + y, 1, 1, dark > .62 ? '#2a1850' : dark > .34 ? '#4e2c86' : dark < -.78 ? '#ffe0f6' : base);
        }
      }
      disc(pen, cx - 12, cy + 7, 6, '#ffd0ee', 2.5); disc(pen, cx - 12, cy + 7, 3, '#d98fe0', 1);
      ring(true);
      // a small cratered moon and its rubble
      disc(pen, 28, 92, 10, '#4a3d78'); disc(pen, 27, 91, 9, '#8d7fc0'); disc(pen, 25, 89, 6, '#b3a6de');
      disc(pen, 24, 88, 2, '#8d7fc0'); disc(pen, 31, 94, 1.5, '#665797'); disc(pen, 29, 87, 1, '#8d7fc0');
      for (let i = 0; i < 16; i++) dot(pen, 44 + r() * 40, 96 + r() * 13, 1 + r() * 2, 1 + r(), i % 2 ? '#665797' : '#8d7fc0');
      miniGhost(pen, 24, 73, 'open', 1);
      disc(pen, 126, 14, 6, '#1f6d7c'); disc(pen, 125, 13, 5, '#3fb4b8'); disc(pen, 124, 12, 3, '#8fe6d8');
    },
    live(pen, t) {
      // a moon runs around the planet and hides behind it
      const a = t * .5;
      const [x, y] = [112 + Math.cos(a) * 50 + Math.sin(a) * 4, 76 - Math.cos(a) * 16 + Math.sin(a) * 9];
      if (Math.sin(a) > 0 || Math.hypot(x - 112, y - 76) > 37) { disc(pen, x, y, 3, '#7a6a5a'); disc(pen, x - 1, y - 1, 2, '#ffe3b0'); }
      // rocket
      const k = wrap(t, 22) * 11 - 30;
      const [rx, ry] = [k, 62 - k * .34 + Math.sin(t * 2)];
      if (k < 170) {
        sprite(pen, ['..rr.......', '.wwwwwwww..', 'rwwwwbbwwrr', '.wwwwwwww..', '..rr.......'], { w: '#f4f0ff', r: '#ff6f9c', b: '#3fb4b8' }, rx, ry);
        for (let i = 1; i < 6; i++) if ((Math.floor(t * 12) + i) % 3) dot(pen, rx - i * 2, ry + 2, 2, 1, i < 3 ? '#ffe3b0' : '#ff9155');
      }
    },
    drift(pen, t, w, h) {
      for (let i = 0; i < 46; i++) {
        const [x, y] = [w - wrap(i * 67 + 11, w * .7), wrap(i * 41 + 7, h * .8)];
        const shine = Math.sin(t * (.6 + i % 4 * .3) + i * 3);
        if (shine < -.4) continue;
        if (i % 9 === 0 && shine > .3) { dot(pen, x - 1, y, 3, 1, '#cdb8ff'); dot(pen, x, y - 1, 1, 3, '#cdb8ff'); }
        dot(pen, x, y, 1, 1, shine > .5 ? '#ffffff' : '#a692d8');
      }
      const fall = wrap(t, 9);
      if (fall < .9) for (let i = 0; i < 12; i++) dot(pen, w * .9 - fall * 130 + i * 2, h * .06 + fall * 60 - i, 2, 1, `rgb(255 255 255 / ${1 - i / 12})`);
    },
  },

  winter: {
    still(pen, r) {
      const hill = (f, color, light) => { land(pen, 0, 150, 110, f, color); for (let x = 0; x < 150; x++) dot(pen, x, f(x), 1, 2, light); };
      const fall = x => 34 * Math.max(0, 1 - x / 60) ** 2;
      const pine = (x, y, tall, [dark, mid, snow]) => {
        dot(pen, x - 1, y - 3, 3, 4, '#3a2a30');
        const tiers = Math.max(3, Math.round(tall / 9));
        for (let k = 0; k < tiers; k++) {
          const [base, high] = [y - 3 - k * (tall - 3) / tiers * .86, (tall - 3) / tiers * 1.35];
          const wide = tall * .3 * (1 - k / tiers * .72);
          for (let i = 0; i < high; i++) {
            const half = Math.round(wide * (1 - i / high));
            dot(pen, x - half, base - i, half * 2 + 1, 1, dark);
            dot(pen, x - half, base - i, half, 1, mid);
            if (i > high * .45) dot(pen, x - half, base - i, Math.max(1, half * 1.5), 1, snow);
            else if (i < 1) for (let s = -half; s <= half; s += 3) dot(pen, x + s, base - i, 1, 1, snow);
          }
        }
      };
      const far = ['#2f6478', '#3a7788', '#8fc4cc'];
      const near = ['#17414f', '#23606a', '#e6f8f8'];
      hill(x => 72 + Math.sin(x * .05) * 6 + fall(x), '#6fa9b8', '#9fd0d8');
      for (const [x, tall] of [[44, 20], [58, 28], [70, 22], [92, 34], [104, 26], [118, 38], [134, 30], [146, 40]]) pine(x, 78 + Math.sin(x * .05) * 4 + fall(x) * .8, tall, far);
      hill(x => 88 + Math.sin(x * .045 + 2) * 5 + fall(x) * .6, '#a9d6de', '#d3eef1');
      // the hut
      dot(pen, 76, 74, 28, 18, '#5a3a34'); for (let y = 76; y < 92; y += 3) dot(pen, 76, y, 28, 1, '#452a2a');
      dot(pen, 96, 58, 5, 10, '#6d4a44'); dot(pen, 95, 57, 7, 2, '#f4fdfd');
      for (let i = 0; i < 13; i++) dot(pen, 72 + i * 1.4, 74 - i, 36 - i * 2.8, 1, i > 1 ? '#f4fdfd' : '#b9dfe5');
      dot(pen, 72, 75, 36, 1, '#7fb4c0');
      dot(pen, 92, 81, 7, 11, '#33201f'); dot(pen, 97, 86, 1, 1, '#ffd98a');
      dot(pen, 79, 79, 9, 8, '#33201f');
      for (const [x, tall] of [[14, 24], [28, 36], [122, 54], [142, 62]]) pine(x, 100 + fall(x) * .15, tall, near);
      hill(x => 100 + Math.sin(x * .06 + 1) * 3 + fall(x) * .2, '#e6f8f8', '#ffffff');
      for (let i = 0; i < 26; i++) dot(pen, r() * 150, 103 + r() * 7, 3, 1, '#c3e4ea');
      // snowman
      disc(pen, 56, 98, 6, '#ffffff'); disc(pen, 57, 99, 5, '#eaf8f8'); disc(pen, 56, 88, 4, '#ffffff');
      dot(pen, 54, 87, 1, 1, INK); dot(pen, 57, 87, 1, 1, INK); dot(pen, 55, 89, 4, 1, '#ff9155');
      dot(pen, 52, 84, 9, 1, '#2a3550'); dot(pen, 54, 80, 5, 4, '#2a3550'); dot(pen, 52, 92, 9, 1, '#e8605c'); dot(pen, 59, 93, 2, 4, '#e8605c');
    },
    live(pen, t) {
      const warm = Math.sin(t * 3) + Math.sin(t * 7.3) > -.8 ? '#ffd98a' : '#ffc470';
      dot(pen, 80, 80, 7, 6, warm); dot(pen, 83, 80, 1, 6, '#33201f'); dot(pen, 80, 82, 7, 1, '#33201f');
      dot(pen, 78, 88, 11, 1, 'rgb(255 217 138 / .4)');
      for (let i = 0; i < 6; i++) {
        const age = wrap(t * .22 + i / 6, 1);
        disc(pen, 98 + Math.sin(age * 5 + i) * 2 + age * 9, 55 - age * 30, 1 + age * 2.6, `rgb(220 240 244 / ${(.8 * (1 - age)).toFixed(2)})`);
      }
      // the ghost comes by on its sledge
      const x = wrap(t, 16) * 17 - 24;
      if (x < 160) {
        const y = 86 + Math.sin(x * .06 + 1) * 3;
        miniGhost(pen, x, y, 'happy');
        dot(pen, x - 1, y + 9, 13, 2, '#e8605c'); dot(pen, x + 12, y + 8, 1, 2, '#e8605c'); dot(pen, x - 1, y + 12, 14, 1, '#7a4a34');
        for (let i = 0; i < 4; i++) dot(pen, x - 3 - i * 2, y + 11 - wrap(t * 9 + i * 2, 4), 1, 1, '#ffffff');
      }
    },
    drift(pen, t, w, h) {
      for (let i = 0; i < 60; i++) {
        const speed = 8 + i % 4 * 4;
        const size = i % 7 ? 1 : 2;
        dot(pen, wrap(i * 59 + Math.sin(t * .8 + i) * 5 - t * 3, w), wrap(i * 37 + t * speed, h), size, size, i % 4 ? 'rgb(255 255 255 / .75)' : '#ffffff');
      }
    },
  },
};

/** Fills a canvas with a world. Returns what draws the next frame. `sky` paints a background for the little previews. */
const SCENE = [200, 116];
/** Without a sky the world crumbles into single pixels to the left and at the top, so it has no edge on the page. */
function crumble(w, h) {
  const mask = Object.assign(document.createElement('canvas'), { width: w, height: h });
  const pen = mask.getContext('2d');
  const order = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      if (Math.min(x / 70, y / 24) * 17 > order[y % 4 * 4 + x % 4] + 1) dot(pen, x, y, 1, 1, '#000');
    }
  }
  return mask;
}
function painter(canvas, name, sky = null) {
  const world = WORLDS[name];
  const pen = canvas.getContext('2d');
  const { width: w, height: h } = canvas;
  const [ox, oy] = [w - CORNER[0], h - CORNER[1]];
  const still = Object.assign(document.createElement('canvas'), { width: w, height: h });
  const base = still.getContext('2d');
  const air = pen => sky?.forEach((color, i) => dot(pen, 0, h / sky.length * i, w, h, color));
  const mask = sky ? null : crumble(w, h);
  base.translate(ox, oy);
  world.still(base, dice(7));
  return t => {
    pen.clearRect(0, 0, w, h);
    air(pen);
    if (world.behind) world.drift(pen, t, w, h);
    pen.drawImage(still, 0, 0);
    pen.save();
    pen.translate(ox, oy);
    world.live?.(pen, t);
    pen.restore();
    if (!world.behind) world.drift(pen, t, w, h);
    if (!mask) return;
    pen.globalCompositeOperation = 'destination-in';
    pen.drawImage(mask, 0, 0);
    pen.globalCompositeOperation = 'source-over';
  };
}
