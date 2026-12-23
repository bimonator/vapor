// Themes: a colour for the whole window and a pixel world in the free corner of the game page. Chosen at the first start, later in the settings.

const shade = (o, m, l, d) => ({ o, w: '#ffffff', l, m, d });
const THEMES = {
  nacht: { name: t`Nachtstadt`, color: '#8fa6ff', ghost: shade('#2a2a62', '#a9b0f5', '#dcdffc', '#8a93ea'), sky: ['#1b2046', '#262a58', '#38356a', '#54427a', '#75507f'] },
  sakura: { name: t`Kirschblüte`, color: '#ff9fbd', ghost: shade('#5a2745', '#f7a9c4', '#fde0ea', '#ee86aa'), sky: ['#5f93d2', '#83a9de', '#afc0e8', '#e0d5ea', '#fbe0d8', '#fcc9a4', '#f9a893'] },
  koi: { name: t`Koi-Teich`, color: '#8fd16f', ghost: shade('#1d4a38', '#a4dba0', '#dff5dc', '#7cc47c'), sky: ['#16332a', '#1b3d2f', '#214836'] },
  wueste: { name: t`Wüste`, color: '#ffa866', ghost: shade('#5a2a3a', '#f8bd92', '#fde6d6', '#f09a6c'), sky: ['#4a2550', '#7a3358', '#b4495c', '#e66d5a', '#fb9a5e'] },
  weltall: { name: t`Weltall`, color: '#bba0ff', ghost: shade('#352668', '#c3adf8', '#e8dffd', '#a88cf0'), sky: ['#0e0a24', '#130d2f', '#1a113c'] },
  winter: { name: t`Winterwald`, color: '#7fdcdc', ghost: shade('#1c4a5a', '#a5dfe4', '#def6f8', '#7ccad2'), sky: ['#16324a', '#1f4a62', '#2f6b7e', '#5a97a2'] },
  standard: { name: t`Standard`, color: '#7fbf7a', tone: '#c2c6ca', ghost: shade('#26302a', '#b9c9bb', '#e9efe9', '#93ab97') }, // grey with green controls, no world
};
let theme = localStorage.getItem('theme');
const themeChosen = Object.hasOwn(THEMES, theme ?? '');
if (!themeChosen) theme = 'standard';

let paintScene = null;
/** As big as the free column allows, in whole steps: half pixels would blur. */
function sizeScene() {
  const room = $('world').clientWidth;
  if (!room) return;
  const scale = Math.max(1, Math.min(Math.floor(room / SCENE[0]), Math.floor(innerHeight * .5 / SCENE[1])));
  const [width, rows] = SCENE;
  Object.assign($('scene'), { width, height: rows });
  $('scene').style.width = `${width * scale}px`;
  paintScene = painter($('scene'), theme);
  paintScene(artTime);
}
new ResizeObserver(sizeScene).observe($('world'));
clock.add(t => $('world').offsetParent && paintScene?.(t));

function setTheme(name) {
  theme = name;
  const { color, tone = color } = THEMES[name];
  document.documentElement.style.setProperty('--theme', color);
  document.documentElement.style.setProperty('--tone', tone);
  document.body.classList.toggle('plain', name === 'standard');
  $('themeName').textContent = name === 'standard' ? t`Keins` : THEMES[name].name;
  sizeScene();
}
setTheme(theme);

let previews = [];
function openThemes() {
  previews = [];
  $('themeList').replaceChildren(...Object.entries(THEMES).filter(([, { sky }]) => sky).map(([name, { name: title, color, sky }]) => {
    const canvas = Object.assign(document.createElement('canvas'), { width: 160, height: 112 });
    const paint = painter(canvas, name, sky);
    paint(artTime);
    previews.push(paint);
    const node = el('button', { className: 'theme', ariaPressed: String(name === theme), onclick: () => chooseTheme(name) }, canvas, el('span', { textContent: title }));
    node.style.setProperty('--own', color);
    return node;
  }));
  $('noTheme').ariaPressed = String(theme === 'standard');
  $('themes').showModal();
}
function chooseTheme(name) {
  localStorage.setItem('theme', name);
  setTheme(name);
  $('themes').close();
}
/** Once at the first start. Whatever closes it, without a yes there is no theme. */
async function askTheme() {
  const closed = box => new Promise(done => box.addEventListener('close', done, { once: true }));
  localStorage.setItem('theme', theme);
  $('themeAsk').showModal();
  await closed($('themeAsk'));
  if ($('themeAsk').returnValue !== 'yes') return;
  openThemes();
  await closed($('themes'));
}
$('noTheme').onclick = () => chooseTheme('standard');
$('themes').onclose = () => {
  previews = [];
};
clock.add(t => { for (const paint of previews) paint(t); });
$('themeBtn').onclick = openThemes;
