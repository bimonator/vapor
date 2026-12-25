// node tests/play.test.mjs
import assert from 'node:assert';
import { readFileSync } from 'node:fs';
const read = name => readFileSync(new URL(`../frontend/${name}.js`, import.meta.url), 'utf8').replaceAll('\r', '');
const load = (file, start, end, name) => new Function(`${read(file).match(new RegExp(`^${start}[\\s\\S]*?${end}`, 'm'))[0]}; return ${name};`)();

const padFit = load('pads', 'function padFit', '\\n}', 'padFit');
const game = (source, labels, labelled = 'steam2') => ({ source, labels, labelled });
assert.equal(padFit('playstation', game('steam', ['controller', 'playstation'])), 'fits');
assert.equal(padFit('playstation', game('steam', ['controller'])), 'steam');
assert.equal(padFit('playstation', game('epic', ['controller'])), 'xbox');
assert.equal(padFit('nintendo', game('steam', ['playstation'])), 'steam');
assert.equal(padFit('xbox', game('gog', ['controller'])), 'fits');
assert.equal(padFit('xbox', game('steam', ['single'])), 'none');
assert.equal(padFit('xbox', game('manual', [], '')), 'unknown');
assert.equal(padFit('xbox', game('emulator', [], '')), 'emulator');

const spots = load('market', 'function spots', '\\n}', 'spots');
const linePath = load('market', 'const linePath', ';\\n', 'linePath');
assert.deepEqual(spots([[0, 10], [5, 30], [10, 20]]), { low: 10, high: 30, at: [[0, 1], [.5, 0], [1, .5]] });
assert.deepEqual(spots([[7, 4]]).at, [[0, .5]]);
assert.equal(linePath([[0, 1], [.5, 0]], false), 'M0 100L50 0');
assert.equal(linePath([[0, 1], [.5, 0]], true), 'M0 100H50V0');

const rows = load('game', 'function rows', '\\n}', 'rows');
assert.deepEqual(rows([200, 200, 200], [430, 180]), [[15, 15, 0], [0, 20]]); // two boxes next to a tall one, then one each
assert.deepEqual(rows([200], [430, 180]), [[0], [0, 0]]); // no news below: nothing to line up with
assert.deepEqual(rows([1500, 200], [400, 300, 300, 400, 210]), [[0, 10], [25, 25, 25, 25, 0]]); // an opened article
assert.deepEqual(rows([], [100]), [[], [0]]);

const goals = load('game', 'const GOALS', '\\n}', 'goals');
const done = g => goals(g).filter(x => x.share === 1).map(x => `${x.kind} ${x.goal}`);
assert.deepEqual(done({ starts: 0, playtime: 0 }), []);
assert.deepEqual(done({ starts: 0, playtime: 3600 }), ['starts 1', 'hours 1']); // played before Vapor counted starts
assert.deepEqual(done({ starts: 10, playtime: 36000 }), ['starts 1', 'starts 10', 'hours 1', 'hours 10']);

const fresh = load('feed', 'function unseen', '\\n}', 'unseen');
assert.deepEqual(fresh([{ url: 'a' }, { url: 'b' }], ['a']).map(o => o.url), ['b']);
const aboutAi = load('feed', 'function aboutAi', '\\n}', 'aboutAi');
assert(!aboutAi({ title: 'Stealth neu erfunden', text: 'Die KI der Wachen' }) && aboutAi({ title: 'Neues Studio', text: 'setzt auf generative KI' }));
assert.deepEqual(['Valve erlaubt KI in Spielen', 'New AI tool for artists', 'Studio nutzt künstliche Intelligenz', 'Tekken: Kick des Jahres', 'Said no to MAIN quest', 'AIR 2'].map(title => aboutAi({ title })), [true, true, true, false, false, false]);

console.log('ok');
