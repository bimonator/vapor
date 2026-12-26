// Puts together what people download: target/Vapor-Setup.exe. Needs Inno Setup 6 (winget install JRSoftware.InnoSetup).
// Before: cargo build --release --features tauri/custom-protocol. The four programs and their *-LICENSE.txt lie in Vapor/ (THIRD_PARTY.md says where from).
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

process.chdir(join(import.meta.dirname, '..'));
const TOOLS = {
  legendary: '6be77857dc0a6dd33ea7442ce8b5291944ec6da53757f81ca95b57ce794baf5b',
  gogdl: 'ae91ff7fd5dab8d1231b374cfe6f4c8802cee26a20016f2f34b527df033f1861',
  viiper: '813509c17016934e0ed9349c4ff03ab1ad8ba23503aa8c3a9c1b4120f4abdd7f',
  presentmon: '809c339627136cb618b1c702a330045614d90bed42a9a4c74f0d817d8142845a',
};
const sha256 = file => createHash('sha256').update(readFileSync(file)).digest('hex');

const out = 'target/package/Vapor';
rmSync('target/package', { recursive: true, force: true });
mkdirSync(join(out, 'licenses'), { recursive: true });
mkdirSync(join(out, 'tools'));
cpSync('target/release/game-launcher.exe', join(out, 'Vapor.exe'));
cpSync('target/release/WebView2Loader.dll', join(out, 'WebView2Loader.dll'));
for (const [name, sum] of Object.entries(TOOLS)) {
  const file = `Vapor/${name}.exe`;
  if (sha256(file) !== sum) throw new Error(`${file} is not the version named in THIRD_PARTY.md`);
  cpSync(file, join(out, 'tools', `${name}.exe`));
  cpSync(`Vapor/${name === 'viiper' ? 'VIIPER' : name}-LICENSE.txt`, join(out, 'licenses', `${name}.txt`));
}
cpSync('README.md', join(out, 'README.md'));
cpSync('LICENSE', join(out, 'licenses/Vapor.txt'));
cpSync('licenses/WebView2.txt', join(out, 'licenses/WebView2.txt'));
cpSync('THIRD_PARTY.md', join(out, 'licenses/THIRD_PARTY.md'));

// The Rust libraries inside Vapor.exe ask for their notices to come along. Same text: named once with all its libraries.
const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--filter-platform', 'x86_64-pc-windows-gnu'], { maxBuffer: 2 ** 28, stdio: ['ignore', 'pipe', 'ignore'] }));
const used = new Set(meta.resolve.nodes.map(n => n.id));
const texts = new Map();
for (const p of meta.packages.filter(p => p.source && used.has(p.id))) {
  const dir = dirname(p.manifest_path);
  const files = readdirSync(dir, { withFileTypes: true }).filter(f => f.isFile() && /^(licen[cs]e|copying|notice|unlicense|copyright)/i.test(f.name));
  const found = files.length ? files.map(f => readFileSync(join(dir, f.name), 'utf8').replaceAll('\r', '').trim()) : [`License: ${p.license}\nAuthors: ${p.authors.join(', ') || 'see source'}\nSource: ${p.repository}`];
  for (const text of found) texts.set(text, [...(texts.get(text) ?? []), `${p.name} ${p.version}`]);
}
writeFileSync(join(out, 'licenses/Rust libraries.txt'), [...texts].map(([text, names]) => `${names.join(', ')}\n\n${text}\n`).join(`\n${'='.repeat(80)}\n\n`));

const version = meta.packages.find(p => p.name === 'game-launcher').version;
const compiler = [join(process.env.LOCALAPPDATA, 'Programs'), process.env['ProgramFiles(x86)']].map(dir => join(dir, 'Inno Setup 6/ISCC.exe')).find(existsSync);
if (!compiler) throw new Error('Inno Setup 6 is missing');
execFileSync(compiler, ['/Qp', `/DVersion=${version}`, 'scripts/setup.iss'], { stdio: 'inherit' });
