// node tests/library.test.mjs
import assert from 'node:assert';
import { readFileSync } from 'node:fs';
const read = name => readFileSync(new URL(`../frontend/${name}.js`, import.meta.url), 'utf8').replaceAll('\r', '');
const app = read('app');
const part = (source, start) => source.match(new RegExp(`^${start}[\\s\\S]*?\\n}`, 'm'))[0];

const shelves = new Function(`const t = String.raw;\n${app.match(/^const SOURCES.*$/m)[0]}\nconst systemName = g => g.system;\n${part(app, 'function shelves')}\nreturn shelves;`)();
const game = (name, source, more) => ({ name, source, system: '', missing: false, ...more });
const parts = shelves([
  game('Own', 'manual'), game('Gone', 'steam', { missing: true }), game('Here', 'steam'), game('Epic', 'epic'),
  game('Zelda', 'manual', { system: 'N64' }), game('Loose', 'emulator'),
]).map(([title, list]) => [title, ...list.map(g => g.name)]);
assert.deepEqual(parts, [['Steam', 'Here', 'Gone'], ['Epic Games', 'Epic'], ['N64', 'Zelda'], ['Eigene Spiele', 'Own', 'Loose']]);

console.log('ok');
