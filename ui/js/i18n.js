'use strict';
// ==========================================================================
// Vértice — Interface language (English / Spanish)
// ==========================================================================
// The choice lives in the backend (settings.json, see src-tauri/src/i18n.rs) so the tray,
// notifications and dialogs follow it too; it reaches the pages in the state as `lang`.
// localStorage keeps a copy only to paint the first frame in the right language.
//
// In scripts:  L('English text', 'Texto en español')
// In HTML:     write the English text and add the Spanish one in data-es (inner HTML), or in
//              data-es-title / data-es-aria-label / data-es-help / data-es-placeholder for
//              those attributes. apply() switches every marked element.

window.I18n = (() => {
  const ATTRS = ['title', 'aria-label', 'data-help', 'placeholder'];
  const english = new WeakMap(); // element -> { html, attrs } as written in the HTML
  let lang = localStorage.getItem('lang') === 'es' ? 'es' : 'en';

  const L = (en, es) => (lang === 'es' ? es : en);
  const locale = () => (lang === 'es' ? 'es-ES' : 'en-US');

  function apply(root = document) {
    document.documentElement.lang = lang;
    const marked = root.querySelectorAll('[data-es], [data-es-title], [data-es-aria-label], [data-es-help], [data-es-placeholder]');
    for (const el of marked) {
      if (!english.has(el)) {
        const attrs = {};
        for (const a of ATTRS) if (el.hasAttribute(a)) attrs[a] = el.getAttribute(a);
        english.set(el, { html: el.innerHTML, attrs });
      }
      const orig = english.get(el);
      if (el.hasAttribute('data-es')) el.innerHTML = lang === 'es' ? el.dataset.es : orig.html;
      for (const a of ATTRS) {
        const key = `data-es-${a.replace(/^data-/, '')}`;
        if (!el.hasAttribute(key)) continue;
        el.setAttribute(a, lang === 'es' ? el.getAttribute(key) : (orig.attrs[a] || ''));
      }
    }
  }

  // Returns true when the language changed.
  function set(next) {
    next = next === 'es' ? 'es' : 'en';
    if (next === lang) return false;
    lang = next;
    localStorage.setItem('lang', lang);
    apply();
    return true;
  }

  window.L = L;
  document.addEventListener('DOMContentLoaded', () => apply());
  return { L, locale, apply, set, get lang() { return lang; } };
})();
