// The scripts share one global scope: a name declared twice stops the whole second file.
import { readFileSync } from 'node:fs';
import { Script } from 'node:vm';

const at = new URL('../frontend/', import.meta.url);
const files = [...readFileSync(new URL('index.html', at), 'utf8').matchAll(/<script src="([^"]+)"/g)].map(m => m[1]);
if (files.length < 10) throw new Error('scripts not found in index.html');
new Script(files.map(f => readFileSync(new URL(f, at), 'utf8')).join('\n;'));
console.log('ok');
