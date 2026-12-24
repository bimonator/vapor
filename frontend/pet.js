// The ghost: a puffy little blob with five lobes. It sits on the cards of "Was zock ich heute" and flies in at the start.

let ghosts = 0;

/** A new ghost as SVG. data-mood is its face: open or happy. */
function ghost() {
  const id = `ghost${ghosts++}`;
  const holder = document.createElement('div');
  // Blur and threshold melt the circles into one shape, a wider blur of it is the height that gets the light.
  holder.innerHTML = `<svg class="spook" viewBox="0 0 100 100" data-mood="open" aria-hidden="true">
    <filter id="${id}" x="-15%" y="-15%" width="130%" height="135%" color-interpolation-filters="sRGB">
      <feGaussianBlur in="SourceAlpha" stdDeviation="2.4"/>
      <feComponentTransfer result="shape"><feFuncA type="linear" slope="14" intercept="-6.5"/></feComponentTransfer>
      <feGaussianBlur in="shape" stdDeviation="6"/>
      <feDiffuseLighting surfaceScale="9" diffuseConstant="1.05" lighting-color="#fff"><feDistantLight azimuth="235" elevation="58"/></feDiffuseLighting>
      <feColorMatrix values=".66 0 0 0 .34  0 .68 0 0 .33  0 0 .5 0 .51  0 0 0 1 0" result="lit"/>
      <feGaussianBlur in="shape" stdDeviation="3"/>
      <feSpecularLighting surfaceScale="5" specularConstant=".7" specularExponent="26" lighting-color="#fff" result="shine"><feDistantLight azimuth="235" elevation="52"/></feSpecularLighting>
      <feMerge result="skin"><feMergeNode in="lit"/><feMergeNode in="shine"/></feMerge>
      <feComposite in="skin" in2="shape" operator="in"/>
    </filter>
    <g filter="url(#${id})">
      <circle class="lobe" cx="50.0" cy="30.0" r="19"/><circle class="lobe" cx="70.9" cy="45.2" r="19"/><circle class="lobe" cx="62.9" cy="69.8" r="19"/><circle class="lobe" cx="37.1" cy="69.8" r="19"/><circle class="lobe" cx="29.1" cy="45.2" r="19"/><circle cx="50" cy="52" r="25"/>
    </g>
    <g class="gaze"><g class="eyes">
      <g class="open"><ellipse cx="39" cy="50" rx="5.2" ry="7.4"/><ellipse cx="61" cy="50" rx="5.2" ry="7.4"/><circle cx="37.6" cy="46.6" r="1.6"/><circle cx="59.6" cy="46.6" r="1.6"/></g>
      <path class="happy" d="M33 53q6-9 12 0M55 53q6-9 12 0"/>
    </g></g>
  </svg>`;
  return holder.firstElementChild;
}

const ACTS = {
  blink: node => node.querySelector('.eyes').animate({ scale: ['1 1', '1 .08', '1 1'] }, { duration: 190, easing: 'ease-in-out' }),
  look: node => node.querySelector('.eyes').animate({ translate: ['0', '-6px', '-6px', '6px', '6px', '0'], offset: [0, .12, .42, .56, .88, 1] }, { duration: 2000, easing: 'ease-in-out' }),
  hop: node => node.animate([
    { transform: 'none' }, { transform: 'scale(1.07, .92)', offset: .12 }, { transform: 'translateY(-12%) scale(.96, 1.05)', offset: .3 }, { transform: 'scale(1.06, .93)', offset: .48 },
    { transform: 'translateY(-6%) scale(.98, 1.03)', offset: .66 }, { transform: 'scale(1.03, .97)', offset: .84 }, { transform: 'none' },
  ], { duration: 900, easing: 'ease-in-out' }),
  /** Breathes in with the eyes to the left, squeezes itself together with the eyes to the right. */
  puff(node) {
    const time = { duration: 1000, easing: 'ease-in-out' };
    for (const lobe of node.querySelectorAll('.lobe')) {
      const r = lobe.r.baseVal.value;
      lobe.animate({ r: [r, r + 4, r + 3, r - 3, r].map(n => `${n}px`), offset: [0, .28, .42, .7, 1] }, time);
    }
    node.querySelector('.eyes').animate({ translate: ['0', '-6px', '-6px', '6px', '6px', '0'], offset: [0, .2, .42, .62, .82, 1] }, time);
    return node.animate({ transform: ['none', 'scale(1.06)', 'scale(1.05)', 'scale(.94, .97)', 'none'], offset: [0, .28, .42, .7, 1] }, time);
  },
};

/** The mark in the title bar looks left, looks right and spins once: the eyes leave the round body on one side and come back on the other. */
function greet() {
  const [mark, eyes] = [document.querySelector('.mark-ghost'), document.querySelector('.mark-eyes')];
  if (reducedMotion.matches || eyes.getAnimations().length) return;
  const time = { duration: 1500, easing: 'linear' };
  eyes.animate([
    { translate: '0', easing: 'ease-in-out' }, { translate: '-9px', offset: .12 }, { translate: '-9px', offset: .28, easing: 'ease-in-out' },
    { translate: '9px', offset: .42 }, { translate: '9px', offset: .56, easing: 'ease-in' },
    { translate: '58px', offset: .7, easing: 'step-end' }, { translate: '-58px', offset: .701, easing: 'cubic-bezier(.2, .8, .3, 1)' }, { translate: '0' },
  ], time);
  mark.animate([
    { scale: '1' }, { scale: '1', offset: .54, easing: 'ease-in-out' }, { scale: '1.1 .88', offset: .62, easing: 'ease-out' },
    { scale: '.94 1.1', translate: '0 -3px', offset: .74, easing: 'ease-in-out' }, { scale: '1.05 .95', offset: .88, easing: 'ease-out' }, { scale: '1' },
  ], time);
}
$('menuBtn').addEventListener('pointerenter', greet);

/** Lets a ghost do something now and then, and puff itself up when the pointer comes by. */
function enliven(node, home) {
  let busy = null;
  const act = name => {
    if (reducedMotion.matches || node.dataset.mood !== 'open' || busy?.playState === 'running') return;
    busy = ACTS[name](node);
  };
  const names = ['blink', 'look', 'blink', 'hop', 'blink', 'look'];
  let turn = 0;
  (function wait() {
    setTimeout(() => {
      if (!document.hidden && !document.body.classList.contains('away') && node.checkVisibility()) act(names[turn++ % names.length]);
      wait();
    }, 2200 + Math.random() * 3600);
  })();
  home.addEventListener('pointerenter', () => act('puff'));
}
