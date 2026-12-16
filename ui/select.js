'use strict';
// Custom picker (replaces <select>): a trigger button plus a floating list.
//   pickerHtml({ name, value, tag, options: [{ v, label, hint, badge, color, disabled }], attrs })
// Inside a <form> the value travels in a hidden input named `name`, so FormData works.
// On change the .pick element fires a bubbling `pick` event with detail { value }.
const Picker = (() => {
  const e = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

  const optHtml = (o, sel) => `<button type="button" role="option" class="pick-opt${sel ? ' on' : ''}" data-v="${e(o.v)}" aria-selected="${sel}"${o.disabled ? ' disabled' : ''}>
      <span class="dot" style="background:${o.color || 'transparent'}"></span>
      <span class="pick-txt"><span class="pick-label">${e(o.label)}</span>${o.hint ? `<span class="pick-hint">${e(o.hint)}</span>` : ''}</span>
      ${o.badge ? `<span class="pick-badge">${e(o.badge)}</span>` : ''}</button>`;

  function html({ name = '', value = '', tag = '', options, attrs = '' }) {
    const cur = options.find((o) => o.v === value) || options[0];
    return `<div class="pick" ${attrs}>
      ${name ? `<input type="hidden" name="${e(name)}" value="${e(cur.v)}">` : ''}
      <button type="button" class="pick-btn" aria-haspopup="listbox" aria-expanded="false">
        ${tag ? `<span class="pick-tag">${e(tag)}</span>` : ''}
        <span class="dot" style="background:${cur.color || 'transparent'}"></span>
        <span class="pick-cur">${e(cur.label)}</span><span class="pick-car" aria-hidden="true"></span></button>
      <div class="pick-list" role="listbox" hidden>${options.map((o) => optHtml(o, o === cur)).join('')}</div></div>`;
  }

  // While open, the list lives at the top of the page (or of the open <dialog>, which sits
  // above everything else) so no panel can clip or cover it; it goes back when closed.
  let open = null; // { p: the .pick element, list }

  function place({ p, list }) {
    const r = p.querySelector('.pick-btn').getBoundingClientRect();
    list.style.minWidth = `${r.width}px`;
    const h = list.offsetHeight, below = innerHeight - r.bottom - 8;
    list.style.left = `${Math.max(8, Math.min(r.left, innerWidth - list.offsetWidth - 8))}px`;
    list.style.top = `${h > below && r.top > below ? r.top - h - 4 : r.bottom + 4}px`;
  }

  function close() {
    if (!open) return;
    const { p, list } = open;
    open = null;
    list.hidden = true;
    p.appendChild(list);
    p.classList.remove('open');
    p.querySelector('.pick-btn').setAttribute('aria-expanded', 'false');
  }

  function show(p) {
    close();
    const list = p.querySelector('.pick-list');
    open = { p, list };
    (p.closest('dialog') || document.body).appendChild(list);
    list.hidden = false;
    p.classList.add('open');
    p.querySelector('.pick-btn').setAttribute('aria-expanded', 'true');
    place(open);
    (list.querySelector('.pick-opt.on:not(:disabled)') || list.querySelector('.pick-opt:not(:disabled)'))?.focus({ preventScroll: true });
  }

  function choose(opt) {
    const { p, list } = open, v = opt.dataset.v;
    list.querySelectorAll('.pick-opt').forEach((o) => { o.classList.toggle('on', o === opt); o.setAttribute('aria-selected', o === opt); });
    p.querySelector('.pick-cur').textContent = opt.querySelector('.pick-label').textContent;
    p.querySelector('.pick-btn .dot').style.background = opt.querySelector('.dot').style.background;
    const input = p.querySelector('input[type=hidden]');
    if (input) input.value = v;
    close();
    p.querySelector('.pick-btn').focus();
    p.dispatchEvent(new CustomEvent('pick', { bubbles: true, detail: { value: v } }));
  }

  // Capture phase: handled before the page's own click handler, which then ignores it.
  document.addEventListener('click', (ev) => {
    if (open && open.list.contains(ev.target)) {
      ev.stopPropagation();
      const opt = ev.target.closest('.pick-opt');
      return opt && !opt.disabled ? choose(opt) : undefined;
    }
    const btn = ev.target.closest('.pick-btn');
    if (!btn) return close();
    ev.stopPropagation();
    const p = btn.closest('.pick');
    return open && open.p === p ? close() : show(p);
  }, true);

  document.addEventListener('keydown', (ev) => {
    if (!open) return;
    const opts = [...open.list.querySelectorAll('.pick-opt:not(:disabled)')];
    const i = opts.indexOf(document.activeElement);
    if (ev.key === 'Escape') { ev.preventDefault(); ev.stopPropagation(); const b = open.p.querySelector('.pick-btn'); close(); b.focus(); }
    else if (ev.key === 'ArrowDown') { ev.preventDefault(); opts[Math.min(i + 1, opts.length - 1)]?.focus({ preventScroll: true }); }
    else if (ev.key === 'ArrowUp') { ev.preventDefault(); opts[Math.max(i - 1, 0)]?.focus({ preventScroll: true }); }
    else if (ev.key === 'Tab') close();
  }, true);

  addEventListener('resize', close);
  addEventListener('scroll', (ev) => { if (open && !open.list.contains(ev.target)) close(); }, true);
  // A re-render can drop the .pick that owns the open list: drop the list with it.
  new MutationObserver(() => { if (open && !open.p.isConnected) { open.list.remove(); open = null; } })
    .observe(document.body, { childList: true, subtree: true });
  document.addEventListener('close', () => close(), true); // a <dialog> closing

  return { html, close };
})();
