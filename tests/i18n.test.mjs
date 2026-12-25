// node tests/i18n.test.mjs
import assert from 'node:assert';
import { readFileSync, readdirSync } from 'node:fs';
const read = name => readFileSync(new URL(`../frontend/${name}`, import.meta.url), 'utf8');
const source = read('i18n.js').split('// The texts written in index.html.')[0];
const load = lang => new Function('localStorage', 'navigator', 'document', `${source}; return { t, tr, EN };`)({ getItem: () => lang }, { language: 'de-DE' }, { documentElement: {} });
const { t, tr, EN } = load('en');
const de = load('de');

assert.equal(t`${3} von ${'{}'}`, '3 of {}');
assert.equal(de.t`${3} von ${5}`, '3 von 5');
assert.equal(tr('Zu wenig Platz auf D:: 12 GB nötig, 3 GB frei'), 'Not enough space on D:: 12 GB needed, 3 GB free');
assert.equal(t`${'Portal (2)'}: ${40} %, ${5} MB/s, noch ${'x'}`, 'Portal (2): 40%, 5 MB/s, x left');
assert.equal(tr('error sending request'), 'error sending request');
assert.equal(de.tr('Link nicht erlaubt'), 'Link nicht erlaubt');

// Every text has as many values in English, and every text in the code has its English one.
const holes = text => text.split('{}').length;
for (const [key, text] of Object.entries(EN)) assert.equal(holes(key), holes(text), key);
const value = /\$\{(?:[^{}`]|`[^`]*`|\{[^}]*\})*\}/g;
for (const file of readdirSync(new URL('../frontend', import.meta.url)).filter(f => f.endsWith('.js') && f !== 'i18n.js')) {
  for (const [, text] of read(file).matchAll(/\bt`((?:[^`$]|\$\{(?:[^{}`]|`[^`]*`|\{[^}]*\})*\})*)`/g)) assert(EN[text.replace(value, '{}')], `${file}: ${text}`);
}
console.log('ok');
