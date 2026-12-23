// Panel enhancements. Every page works without this script; it adds:
// - a "Recovering connection" screen while the panel restarts (redeploys);
// - a bar for unsaved changes on settings forms, with Save and Cancel;
// - a confirmation before saving a role pick that looks like a mistake
//   (a staff role given to members, a member role trusted as staff);
// - page changes without a reload for the bot tabs, the server menu and
//   saving settings: only the page content is swapped;
// - one sub-part at a time in long sections, and a search above long lists;
// - Add and Remove buttons for repeatable rows (links, buttons);
// - previews of Discord messages that follow the form as you type.
(() => {
  'use strict';

  document.documentElement.classList.add('js');
  const offlinePage = document.querySelector('[data-offline]') !== null;
  let leaving = false;
  const $ = (tag, cls, text) => {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text) node.textContent = text;
    return node;
  };

  // ------------------------------------------------------------ connection

  // Answers from the panel carry this header; a proxy error page does not.
  const isPanel = (response) => response.ok && response.headers.has('x-dc-panel');
  const healthy = async () => {
    try {
      return isPanel(await fetch('/healthz', { cache: 'no-store' }));
    } catch {
      return false;
    }
  };

  let overlay = null;
  let waiting = null;
  const showOverlay = () => {
    if (overlay) return;
    overlay = $('div', 'recovering');
    overlay.setAttribute('role', 'alert');
    const card = $('div', 'recovering-card');
    card.append(
      $('span', 'spinner'),
      $('strong', '', 'Recovering connection to the panel'),
      $('span', 'muted', 'The panel is restarting. This page comes back by itself.'),
    );
    overlay.append(card);
    document.body.append(overlay);
    document.documentElement.classList.add('offline');
  };
  const hideOverlay = () => {
    overlay?.remove();
    overlay = null;
    document.documentElement.classList.remove('offline');
  };

  /** Resolves once the panel answers again. */
  const waitForPanel = () => {
    waiting ??= new Promise((resolve) => {
      const retry = async () => {
        if (await healthy()) {
          waiting = null;
          resolve();
        } else {
          setTimeout(retry, 2000);
        }
      };
      retry();
    });
    return waiting;
  };

  const lost = async () => {
    showOverlay();
    await waitForPanel();
    hideOverlay();
  };

  const RELOADS = 'dc-offline-reloads';
  const storage = {
    get: () => { try { return Number(sessionStorage.getItem(RELOADS) || 0); } catch { return 0; } },
    set: (n) => { try { sessionStorage.setItem(RELOADS, String(n)); } catch { /* private mode */ } },
    clear: () => { try { sessionStorage.removeItem(RELOADS); } catch { /* private mode */ } },
  };

  if (offlinePage) {
    // A placeholder shown by the service worker: load the real page once the
    // panel answers again. If the placeholder keeps coming back while the
    // panel answers, the service worker is at fault: remove it.
    waitForPanel().then(async () => {
      const reloads = storage.get();
      if (reloads >= 2) {
        storage.clear();
        try {
          const registrations = await navigator.serviceWorker?.getRegistrations() ?? [];
          await Promise.all(registrations.map((registration) => registration.unregister()));
        } catch { /* nothing to remove */ }
      } else {
        storage.set(reloads + 1);
      }
      location.reload();
    });
  } else {
    storage.clear();
    setInterval(async () => {
      if (!overlay && document.visibilityState === 'visible' && !(await healthy())) lost();
    }, 5000);
  }

  // ------------------------------------------------------------ risky roles

  /** Picked roles that look like a mistake, as sentences. */
  const riskyPicks = (form) => {
    const found = [];
    for (const box of form.querySelectorAll('[data-warn]')) {
      const kind = box.dataset.warn;
      const where = box.dataset.warnLabel || 'this setting';
      const picked = box.tagName === 'SELECT'
        ? [...box.selectedOptions].filter((option) => option.value)
        : [...box.querySelectorAll('input:checked')];
      for (const item of picked) {
        const reason = kind === 'give' ? item.dataset.giveRisk : item.dataset.staffRisk;
        if (!reason) continue;
        const name = item.dataset.role ? `@${item.dataset.role}` : item.textContent.trim();
        const line = kind === 'give'
          ? `${name} in “${where}”: members get it, and ${reason}.`
          : `${name} in “${where}”: it gets staff rights, but ${reason}.`;
        if (!found.includes(line)) found.push(line);
      }
    }
    return found;
  };

  /** Asks before saving risky picks; resolves to true to save anyway. */
  const confirmRisks = (lines) => new Promise((resolve) => {
    const dialog = $('dialog', 'confirm');
    dialog.setAttribute('aria-labelledby', 'confirm-title');
    const title = $('h2', '', 'Is this role right?');
    title.id = 'confirm-title';
    const intro = $('p', 'muted', 'These choices are often a typo. Check them before saving:');
    const list = $('ul', 'confirm-list');
    for (const line of lines) list.append($('li', '', line));
    const back = $('button', 'btn ghost', 'Go back');
    const go = $('button', 'btn danger', 'Save anyway');
    back.type = 'button';
    go.type = 'button';
    const actions = $('div', 'confirm-actions');
    actions.append(back, go);
    dialog.append(title, intro, list, actions);
    document.body.append(dialog);
    const close = (answer) => {
      dialog.close();
      dialog.remove();
      resolve(answer);
    };
    back.addEventListener('click', () => close(false));
    go.addEventListener('click', () => close(true));
    dialog.addEventListener('cancel', (event) => {
      event.preventDefault();
      close(false);
    });
    dialog.showModal();
    back.focus();
  });

  // Never post a form to a panel that is down: the changes would be lost.
  let confirmedSubmit = false;
  document.addEventListener('submit', async (event) => {
    if (confirmedSubmit) return;
    const form = event.target;
    const submitter = event.submitter;
    event.preventDefault();
    const risks = riskyPicks(form);
    if (risks.length > 0 && !(await confirmRisks(risks))) return;
    if (!(await healthy())) {
      await lost();
    }
    if (form.dataset.track !== undefined && (await submitInPlace(form, submitter))) return;
    confirmedSubmit = true;
    if (form.dataset.track !== undefined) leaving = true;
    form.requestSubmit(submitter && submitter.form === form ? submitter : undefined);
    confirmedSubmit = false;
  });

  // Offline page for navigations while the panel restarts.
  if ('serviceWorker' in navigator && window.isSecureContext) {
    navigator.serviceWorker.register('/sw.js').catch(() => {});
  }

  // ------------------------------------------------------------ in-place navigation

  const scriptsOf = (doc) => [...doc.querySelectorAll('script[src]')].map((s) => s.getAttribute('src')).join(' ');
  const pageScripts = scriptsOf(document);
  const ownPage = (url) => url.origin === location.origin
    && !/^\/(auth|activity|verify|assets)(\/|$)/.test(url.pathname)
    && !/\/(export|preview)(\/|$)/.test(url.pathname);

  /**
   * Puts a fetched page in place of this one. False: load it the normal way.
   * `mode`: 'nav' keeps the reader near where they were, 'save' keeps the
   * form exactly where it was, null leaves the scroll alone (back, forward).
   */
  const swapIn = async (response, mode) => {
    if (!response.headers.has('x-dc-panel')) return false;
    const url = new URL(response.url);
    if (!ownPage(url) || !(response.headers.get('content-type') || '').includes('text/html')) return false;
    const doc = new DOMParser().parseFromString(await response.text(), 'text/html');
    if (scriptsOf(doc) !== pageScripts || doc.querySelector('[data-offline]')) return false;
    const mainTop = () => document.querySelector('main')?.getBoundingClientRect().top ?? 0;
    const before = mainTop();
    const scroll = window.scrollY;
    const apply = () => {
      teardownPage();
      document.title = doc.title;
      document.body.className = doc.body.className;
      document.body.replaceChildren(...doc.body.childNodes);
      setupPage();
      if (mode === 'save') {
        // The content stays put even if a notice appeared above it.
        window.scrollTo(0, Math.max(0, window.scrollY + mainTop() - before));
      } else if (mode === 'nav') {
        // Stay where the reader was, but not below the start of the new page.
        const anchor = document.querySelector('.guild-layout, main');
        const top = anchor ? anchor.getBoundingClientRect().top + window.scrollY - 16 : 0;
        window.scrollTo(0, Math.max(0, Math.min(scroll, top)));
      }
      if (mode === 'save') toast(document.querySelector('.head .notice'));
    };
    const motion = !window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (motion && document.startViewTransition) {
      await document.startViewTransition(apply).updateCallbackDone;
    } else {
      apply();
    }
    return url;
  };

  /** A copy of the page notice at the bottom, for a few seconds. */
  const toast = (notice) => {
    if (!notice) return;
    const box = notice.cloneNode(true);
    box.classList.add('toast');
    box.removeAttribute('role');
    box.setAttribute('aria-hidden', 'true');
    document.body.append(box);
    setTimeout(() => box.classList.add('gone'), 3200);
    setTimeout(() => box.remove(), 3600);
  };

  // Hovering a menu entry starts loading its page; the click then uses it.
  const early = new Map();
  const fetchPage = (href) => {
    const ready = early.get(href);
    early.delete(href);
    return ready ?? fetch(href, { headers: { 'x-dc-swap': '1' } });
  };
  const preload = (event) => {
    const link = event.target.closest?.('.tabs a[href], .side-nav a[href], a[data-swap]');
    if (!link || link.href === location.href || early.has(link.href) || state.tracked.some(state.isDirty)) return;
    const promise = fetch(link.href, { headers: { 'x-dc-swap': '1' } });
    promise.catch(() => {});
    early.set(link.href, promise);
    setTimeout(() => { if (early.get(link.href) === promise) early.delete(link.href); }, 10000);
  };
  document.addEventListener('pointerover', preload);
  document.addEventListener('focusin', preload);

  let loading = 0;
  const busy = (on) => {
    loading += on ? 1 : -1;
    document.documentElement.classList.toggle('loading', loading > 0);
  };

  const go = async (href, push) => {
    busy(true);
    try {
      const response = await (push ? fetchPage(href) : fetch(href, { headers: { 'x-dc-swap': '1' } }));
      const url = await swapIn(response, push ? 'nav' : null);
      if (!url) return location.assign(href);
      if (push) history.pushState({ swap: true }, '', url.href);
      else if (url.href !== location.href) history.replaceState({ swap: true }, '', url.href);
      focusLink(url);
    } catch {
      location.assign(href);
    } finally {
      busy(false);
    }
  };

  /** Keyboard focus on the menu entry of the new page. */
  const focusLink = (url) => {
    const link = [...document.querySelectorAll('.tabs a, .side-nav a')]
      .find((a) => a.href === url.href);
    link?.focus({ preventScroll: true });
  };

  document.addEventListener('click', (event) => {
    if (event.defaultPrevented || event.button !== 0
      || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    const link = event.target.closest('.tabs a[href], .side-nav a[href], a[data-swap]');
    if (!link || link.target || link.hasAttribute('download')) return;
    const url = new URL(link.href);
    if (!ownPage(url) || !window.DOMParser || !history.pushState) return;
    // Unsaved changes: the browser's own "Leave the page?" question.
    if (state.tracked.some(state.isDirty)) return;
    event.preventDefault();
    if (url.href === location.href) return;
    go(url.href, true);
  });

  history.replaceState({ swap: true }, '', location.href);
  window.addEventListener('popstate', (event) => {
    if (event.state?.swap) go(location.href, false);
  });

  /** Saves a settings form and shows the answer, without a reload. */
  const submitInPlace = async (form, submitter) => {
    if (!window.DOMParser || !history.pushState) return false;
    const action = new URL(form.action || location.href);
    if (!ownPage(action) || (form.method || 'get').toLowerCase() !== 'post') return false;
    const data = new FormData(form, submitter && submitter.form === form ? submitter : undefined);
    const body = form.enctype === 'multipart/form-data' ? data : new URLSearchParams(data);
    busy(true);
    try {
      const response = await fetch(action, { method: 'POST', body, headers: { 'x-dc-swap': '1' } });
      // Not a panel page (a file, a sign-in): reload the page it went to.
      const url = await swapIn(response, 'save');
      if (!url) {
        leaving = true;
        location.assign(response.url || location.href);
        return true;
      }
      if (url.href !== location.href) history.pushState({ swap: true }, '', url.href);
      return true;
    } catch {
      // The panel did not answer: post the form the usual way.
      return false;
    } finally {
      busy(false);
    }
  };

  // ------------------------------------------------------------ page parts

  // Everything below is set up again after an in-place page change.
  const state = { tracked: [], isDirty: () => false, bar: null, retry: 0 };

  const teardownPage = () => {
    early.clear();
    state.bar?.remove();
    clearTimeout(state.retry);
    state.tracked = [];
    state.bar = null;
    state.current = null;
  };

  // Theme switch: one listener for every page.
  document.addEventListener('click', (event) => {
    if (!event.target.closest('[data-theme-toggle]')) return;
    const next = document.documentElement.dataset.theme === 'light' ? 'dark' : 'light';
    document.documentElement.dataset.theme = next;
    try {
      localStorage.setItem('theme', next);
    } catch {}
  });

  window.addEventListener('beforeunload', (event) => {
    if (leaving || !state.tracked.some(state.isDirty)) return;
    event.preventDefault();
    // Older browsers show the dialog only when this is set.
    event.returnValue = '';
  });

  // Shake the bar when someone tries to leave through a link.
  document.addEventListener('click', (event) => {
    const link = event.target.closest('a[href]');
    if (!link || !state.current || !state.bar || link.target === '_blank') return;
    state.bar.classList.remove('shake');
    void state.bar.offsetWidth;
    state.bar.classList.add('shake');
  });

  const setupPage = () => {
    // Side color of the Discord previews (set from data-accent: no inline style).
    document.querySelectorAll('[data-accent]').forEach((box) => {
      if (/^#[0-9a-f]{6}$/.test(box.dataset.accent)) box.style.borderLeftColor = box.dataset.accent;
    });

    // Patch notes: a dot on the button until the newest notes were opened.
    const seenNotes = document.querySelector('[data-notes-seen]');
    try {
      if (seenNotes) localStorage.setItem('notes-seen', seenNotes.dataset.notesSeen);
      const seen = localStorage.getItem('notes-seen');
      document.querySelectorAll('[data-notes]').forEach((link) => {
        link.classList.toggle('unseen', link.dataset.notes !== seen);
      });
    } catch {}

    // Import review.
    document.querySelectorAll('[data-review]').forEach((section) => {
      const all = section.querySelector('[data-review-all]');
      const boxes = [...section.querySelectorAll('input[name="accept"]')];
      const refresh = () => {
        boxes.forEach((box) => box.closest('.review-row').classList.toggle('refused', !box.checked));
        const ticked = boxes.filter((box) => box.checked).length;
        all.checked = ticked === boxes.length;
        all.indeterminate = ticked > 0 && ticked < boxes.length;
      };
      all.addEventListener('change', () => {
        boxes.forEach((box) => { box.checked = all.checked; });
        refresh();
      });
      boxes.forEach((box) => box.addEventListener('change', refresh));
    });

    // Sub-parts of a long section: one at a time, picked in the side menu.
    const parts = [...document.querySelectorAll('[data-part]')];
    if (parts.length > 1) {
      const links = [...document.querySelectorAll('[data-part-link]')];
      const show = (id, scroll) => {
        const target = parts.find((part) => part.dataset.part === id) ?? parts[0];
        parts.forEach((part) => { part.hidden = part !== target; });
        links.forEach((link) => link.classList.toggle('active', link.dataset.partLink === target.dataset.part));
        if (scroll) target.closest('form')?.scrollIntoView({ block: 'start', behavior: 'smooth' });
      };
      links.forEach((link) => link.addEventListener('click', (event) => {
        event.preventDefault();
        history.replaceState(history.state, '', `#part-${link.dataset.partLink}`);
        show(link.dataset.partLink, true);
      }));
      // A required field left empty in a hidden part: show that part.
      parts.forEach((part) => part.addEventListener('invalid', () => show(part.dataset.part, false), true));
      show(location.hash.replace('#part-', ''), false);
    }

    // Long lists of boxes: a search field above them.
    document.querySelectorAll('.checks-list').forEach((list) => {
      const boxes = [...list.querySelectorAll('label.check')];
      if (boxes.length < 13) return;
      const search = $('input', 'checks-filter');
      search.type = 'search';
      search.placeholder = `Search ${boxes.length} items…`;
      search.setAttribute('aria-label', 'Search the list');
      search.addEventListener('input', () => {
        const wanted = search.value.trim().toLowerCase();
        boxes.forEach((box) => { box.hidden = wanted !== '' && !box.textContent.toLowerCase().includes(wanted); });
      });
      // No name: not sent with the form, not an unsaved change.
      list.before(search);
    });

    // Repeatable rows: empty rows wait behind the Add button.
    document.querySelectorAll('[data-rows]').forEach((box) => {
      const items = [...box.querySelectorAll('[data-row]')];
      const add = box.querySelector('[data-row-add]');
      const controls = (item) => [...item.querySelectorAll('input, select, textarea')];
      const empty = (item) => controls(item).every((control) => control.value.trim() === '');
      const sync = () => {
        items.forEach((item) => { item.hidden = empty(item); });
        if (items.every((item) => item.hidden)) items[0].hidden = false;
        add.hidden = items.every((item) => !item.hidden);
      };
      add.addEventListener('click', () => {
        const next = items.find((item) => item.hidden);
        if (!next) return;
        next.hidden = false;
        add.hidden = items.every((item) => !item.hidden);
        controls(next)[0]?.focus();
      });
      box.addEventListener('click', (event) => {
        const remove = event.target.closest('[data-row-remove]');
        if (!remove) return;
        const item = remove.closest('[data-row]');
        controls(item).forEach((control) => {
          if (control.tagName === 'SELECT') control.selectedIndex = 0;
          else control.value = '';
        });
        if (items.filter((other) => !other.hidden).length > 1) item.hidden = true;
        add.hidden = items.every((other) => !other.hidden);
        item.closest('form')?.dispatchEvent(new Event('input', { bubbles: true }));
      });
      box.closest('form')?.addEventListener('reset', () => setTimeout(sync));
      sync();
    });

    // Live previews: parts of the Discord preview follow the form fields.
    const liveForm = document.querySelector('form[data-track]');
    const live = [...document.querySelectorAll('[data-live], [data-live-buttons]')];
    if (liveForm && live.length) {
      const fill = (text, node) => {
        let vars = {};
        try {
          vars = JSON.parse(node.dataset.liveVars || '{}');
        } catch {}
        for (const [key, value] of Object.entries(vars)) text = text.split(key).join(value);
        return text;
      };
      const update = () => {
        const data = new FormData(liveForm);
        live.forEach((node) => {
          if (node.dataset.live) {
            const value = data.get(node.dataset.live);
            if (typeof value === 'string') node.textContent = fill(value, node) || node.dataset.liveEmpty || '';
          } else {
            const [labels, urls] = node.dataset.liveButtons.split(',');
            const texts = data.getAll(labels);
            const links = data.getAll(urls);
            node.replaceChildren(...texts.flatMap((text, index) => {
              const ok = String(text).trim() && /^https:\/\/\S+$/.test(String(links[index] || '').trim());
              return ok ? [$('span', 'dbtn', `${String(text).trim()} ↗`)] : [];
            }), ...[...node.querySelectorAll('[data-live-keep]')]);
            node.hidden = node.children.length === 0;
          }
        });
      };
      liveForm.addEventListener('input', update);
      liveForm.addEventListener('change', update);
      liveForm.addEventListener('reset', () => setTimeout(update));
    }

    // Discord asked to slow down: the error page reloads after a few seconds.
    const retry = document.querySelector('[data-retry]');
    if (retry) {
      const seconds = Number(retry.dataset.retry) || 5;
      state.retry = setTimeout(() => location.reload(), seconds * 1000);
    }

    // Unsaved changes.
    const tracked = [...document.querySelectorAll('form[data-track]')];
    if (tracked.length === 0) return;

    const snapshot = (form) => {
      const parts = [];
      for (const [name, value] of new FormData(form)) {
        if (name === 'csrf') continue;
        parts.push(`${name}=${value instanceof File ? `${value.name}:${value.size}` : value}`);
      }
      return parts.join('\n');
    };
    const initial = new Map(tracked.map((form) => [form, snapshot(form)]));
    const isDirty = (form) => initial.has(form) && snapshot(form) !== initial.get(form);
    state.tracked = tracked;
    state.isDirty = isDirty;
    state.current = null;

    const bar = $('div', 'savebar');
    bar.setAttribute('role', 'status');
    const message = $('span', 'savebar-text', 'You have unsaved changes');
    const cancel = $('button', 'btn ghost', 'Cancel');
    const save = $('button', 'btn primary', 'Save');
    cancel.type = 'button';
    save.type = 'button';
    const actions = $('div', 'savebar-actions');
    actions.append(cancel, save);
    bar.append(message, actions);
    document.body.append(bar);
    state.bar = bar;

    const refresh = (form) => {
      if (form) state.current = isDirty(form) ? form : state.current === form ? null : state.current;
      state.current ??= tracked.find(isDirty) ?? null;
      bar.classList.toggle('show', state.current !== null);
    };

    for (const form of tracked) {
      form.addEventListener('input', () => refresh(form));
      form.addEventListener('change', () => refresh(form));
    }

    cancel.addEventListener('click', () => {
      if (!state.current) return;
      state.current.reset();
      const form = state.current;
      state.current = null;
      refresh(form);
    });
    save.addEventListener('click', () => {
      if (!state.current) return;
      if (!state.current.reportValidity()) return;
      state.current.requestSubmit();
    });
  };

  setupPage();
})();
