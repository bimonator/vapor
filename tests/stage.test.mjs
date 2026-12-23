// node tests/stage.test.mjs
import assert from 'node:assert';
import { readFileSync } from 'node:fs';
const source = readFileSync(new URL('../frontend/stage.js', import.meta.url), 'utf8');
const mainColor = new Function(`${source.match(/function mainColor[\s\S]*?\n}/)[0]}; return mainColor;`)();
const picture = (...colors) => new Uint8ClampedArray(colors.flatMap(([color, times]) => Array(times).fill([...color, 255]).flat()));

assert.deepEqual(mainColor(picture([[200, 20, 20], 10], [[20, 20, 200], 3])), [200, 20, 20]);
assert.deepEqual(mainColor(picture([[90, 90, 90], 100], [[30, 160, 60], 5])), [30, 160, 60]); // grey does not count
assert.deepEqual(mainColor(picture([[200, 20, 40], 5])), [200, 20, 40]); // hue just below red
assert.equal(mainColor(picture([[128, 128, 128], 20])), null);
console.log('ok');
