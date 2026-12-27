// Runs before the page is drawn, so it never flashes the wrong look: the
// theme chosen with the button (else the system's) and the choices of the
// Appearance panel, kept in this browser. app.js calls `dcLook.apply` again
// when a choice changes.
(() => {
  const root = document.documentElement;
  const allowed = {
    accent: /^(blurple|violet|pink|red|orange|amber|green|teal|sky|mono|#[0-9a-f]{6})$/,
    density: /^(comfortable|compact)$/,
    radius: /^(round|soft|sharp)$/,
    size: /^(small|normal|large)$/,
    glow: /^(on|off)$/,
    lines: /^(on|off)$/,
    motion: /^(on|off)$/,
    contrast: /^(normal|high)$/,
    preview: /^(side|below)$/,
  };

  /** Dark or light text on a color, from its brightness. */
  const textOn = (hex) => {
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
    const lum = (c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
    return 0.2126 * lum(r) + 0.7152 * lum(g) + 0.0722 * lum(b) > 0.35 ? '#111' : '#fff';
  };

  const read = () => {
    let theme = null;
    let look = {};
    try {
      theme = localStorage.getItem('theme');
      look = JSON.parse(localStorage.getItem('look') || '{}') || {};
    } catch {}
    return { theme, look: typeof look === 'object' ? look : {} };
  };

  const apply = () => {
    const { theme, look } = read();
    root.dataset.theme = theme === 'light' || theme === 'dark'
      ? theme
      : matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
    root.style.removeProperty('--accent');
    root.style.removeProperty('--on-accent');
    for (const [key, pattern] of Object.entries(allowed)) {
      const value = typeof look[key] === 'string' ? look[key].toLowerCase() : '';
      delete root.dataset[key];
      if (!pattern.test(value)) continue;
      if (key === 'accent' && value.startsWith('#')) {
        // A custom color: a variable set through the CSSOM (allowed by the CSP).
        root.style.setProperty('--accent', value);
        root.style.setProperty('--on-accent', textOn(value));
        root.dataset.accent = 'custom';
      } else {
        root.dataset[key] = value;
      }
    }
  };

  apply();
  window.dcLook = { apply, read };
})();
