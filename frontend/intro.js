// Start: the ghost floats in and flies to its place in the title bar, while the veil fades from the library.

(async () => {
  const node = $('intro');
  const reopen = sessionStorage.getItem('open');
  sessionStorage.removeItem('open');
  if (reopen) show(reopen);
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  // Not again after a reload, and not for a window nobody sees.
  if (sessionStorage.getItem('started') || localStorage.getItem('intro') === 'off' || still || document.hidden || await appWindow.isMinimized()) return node.remove();
  sessionStorage.setItem('started', '1');

  const wait = ms => new Promise(done => setTimeout(done, ms));
  const skip = new Promise(done => {
    for (const type of ['pointerdown', 'keydown']) window.addEventListener(type, done, { once: true });
  });
  const [w, h] = [innerWidth, innerHeight];
  const size = Math.min(w, h) * .42;
  const art = ghost();
  art.style.width = art.style.height = `${size}px`;
  node.append(art);
  const veil = node.firstElementChild;
  const at = (x, y, scale) => `translate(${x - size / 2}px, ${y - size / 2}px) scale(${scale})`;
  const move = (what, frames, duration, easing) => what.animate(frames, { duration, easing, fill: 'forwards' }).finished;

  const play = async () => {
    move(art, [{ opacity: 0 }, { opacity: 1 }], 200, 'linear');
    await move(art, [{ transform: at(w * .56, h * .64, 1.6) }, { transform: at(w / 2, h / 2, 1) }], 480, 'cubic-bezier(.22, 1, .36, 1)');
    // Usually long done. A slow disk gets a second, then the library shows without its picture.
    await Promise.race([loaded.then(() => wait(20)).then(() => backdropReady), wait(1000)]);
    move(veil, [{ opacity: 1 }, { opacity: 0 }], 320, 'linear');
    // It becomes the small mark in the corner.
    const home = document.querySelector('.brand .mark-ghost').getBoundingClientRect();
    await move(art, [{ transform: at(w / 2, h / 2, 1) }, { transform: at(home.x + home.width / 2, home.y + home.height / 2, home.width / size) }], 420, 'cubic-bezier(.6, 0, .2, 1)');
  };
  try {
    const skipped = await Promise.race([play().then(() => false), skip.then(() => true)]);
    if (skipped) await move(node, [{ opacity: 1 }, { opacity: 0 }], 160, 'linear');
  } finally {
    node.remove(); // whatever happens, it must not cover the library
  }
})().catch(() => $('intro')?.remove()).then(async () => {
  await loaded.catch(() => {});
  if (!themeChosen) await askTheme();
  await askFolder();
  showTips();
});
