// Custom picker (replaces <select>): a trigger button plus a floating list.
// Inside a <form> the value travels in a hidden input named `name`, so FormData works.
// On change the .pick element fires a bubbling `pick` event with detail { value }.
import { esc } from './format';

export interface PickOption {
  v: string;
  label: string;
  hint?: string;
  badge?: string;
  color?: string;
  disabled?: boolean;
}

export interface PickerSpec {
  name?: string;
  value?: string;
  tag?: string;
  options: PickOption[];
  /** Extra attributes for the .pick element (already escaped). */
  attrs?: string;
}

export type PickEvent = CustomEvent<{ value: string }>;

const optHtml = (
  o: PickOption,
  sel: boolean,
) => `<button type="button" role="option" class="pick-opt${sel ? ' on' : ''}" data-v="${esc(o.v)}" aria-selected="${sel}"${o.disabled ? ' disabled' : ''}>
      <span class="dot" style="background:${o.color ?? 'transparent'}"></span>
      <span class="pick-txt"><span class="pick-label">${esc(o.label)}</span>${o.hint ? `<span class="pick-hint">${esc(o.hint)}</span>` : ''}</span>
      ${o.badge ? `<span class="pick-badge">${esc(o.badge)}</span>` : ''}</button>`;

export function pickerHtml({ name = '', value = '', tag = '', options, attrs = '' }: PickerSpec): string {
  const cur = options.find((o) => o.v === value) ?? options[0];
  if (!cur) return '';
  return `<div class="pick" ${attrs}>
      ${name ? `<input type="hidden" name="${esc(name)}" value="${esc(cur.v)}">` : ''}
      <button type="button" class="pick-btn" aria-haspopup="listbox" aria-expanded="false">
        ${tag ? `<span class="pick-tag">${esc(tag)}</span>` : ''}
        <span class="dot" style="background:${cur.color ?? 'transparent'}"></span>
        <span class="pick-cur">${esc(cur.label)}</span><span class="pick-car" aria-hidden="true"></span></button>
      <div class="pick-list" role="listbox" hidden>${options.map((o) => optHtml(o, o === cur)).join('')}</div></div>`;
}

// While open, the list lives at the top of the page (or of the open <dialog>, which sits
// above everything else) so no panel can clip or cover it; it goes back when closed.
let open: { p: HTMLElement; list: HTMLElement } | null = null;

const btnOf = (p: HTMLElement) => p.querySelector<HTMLElement>('.pick-btn');

function place(p: HTMLElement, list: HTMLElement) {
  const r = btnOf(p)?.getBoundingClientRect();
  if (!r) return;
  list.style.minWidth = `${r.width}px`;
  const h = list.offsetHeight;
  const below = innerHeight - r.bottom - 8;
  list.style.left = `${Math.max(8, Math.min(r.left, innerWidth - list.offsetWidth - 8))}px`;
  list.style.top = `${h > below && r.top > below ? r.top - h - 4 : r.bottom + 4}px`;
}

export function closePicker(): void {
  if (!open) return;
  const { p, list } = open;
  open = null;
  list.hidden = true;
  p.appendChild(list);
  p.classList.remove('open');
  btnOf(p)?.setAttribute('aria-expanded', 'false');
}

function show(p: HTMLElement) {
  closePicker();
  const list = p.querySelector<HTMLElement>('.pick-list');
  if (!list) return;
  open = { p, list };
  (p.closest('dialog') ?? document.body).appendChild(list);
  list.hidden = false;
  p.classList.add('open');
  btnOf(p)?.setAttribute('aria-expanded', 'true');
  place(p, list);
  (list.querySelector<HTMLElement>('.pick-opt.on:not(:disabled)') ?? list.querySelector<HTMLElement>('.pick-opt:not(:disabled)'))?.focus({
    preventScroll: true,
  });
}

function choose(opt: HTMLElement) {
  if (!open) return;
  const { p, list } = open;
  const v = opt.dataset.v ?? '';
  list.querySelectorAll('.pick-opt').forEach((o) => {
    o.classList.toggle('on', o === opt);
    o.setAttribute('aria-selected', String(o === opt));
  });
  const cur = p.querySelector('.pick-cur');
  if (cur) cur.textContent = opt.querySelector('.pick-label')?.textContent ?? '';
  const dot = p.querySelector<HTMLElement>('.pick-btn .dot');
  const optDot = opt.querySelector<HTMLElement>('.dot');
  if (dot && optDot) dot.style.background = optDot.style.background;
  const input = p.querySelector<HTMLInputElement>('input[type=hidden]');
  if (input) input.value = v;
  closePicker();
  btnOf(p)?.focus();
  p.dispatchEvent(new CustomEvent('pick', { bubbles: true, detail: { value: v } }));
}

/** Wires the pickers of the page (once). */
export function initPickers(): void {
  // Capture phase: handled before the page's own click handler, which then ignores it.
  document.addEventListener(
    'click',
    (ev) => {
      const target = ev.target as Element;
      if (open?.list.contains(target)) {
        ev.stopPropagation();
        const opt = target.closest<HTMLButtonElement>('.pick-opt');
        if (opt && !opt.disabled) choose(opt);
        return;
      }
      const btn = target.closest('.pick-btn');
      if (!btn) {
        closePicker();
        return;
      }
      ev.stopPropagation();
      const p = btn.closest<HTMLElement>('.pick');
      if (!p) return;
      if (open?.p === p) closePicker();
      else show(p);
    },
    true,
  );

  document.addEventListener(
    'keydown',
    (ev) => {
      if (!open) return;
      const opts = [...open.list.querySelectorAll<HTMLElement>('.pick-opt:not(:disabled)')];
      const i = opts.indexOf(document.activeElement as HTMLElement);
      if (ev.key === 'Escape') {
        ev.preventDefault();
        ev.stopPropagation();
        const b = btnOf(open.p);
        closePicker();
        b?.focus();
      } else if (ev.key === 'ArrowDown') {
        ev.preventDefault();
        opts[Math.min(i + 1, opts.length - 1)]?.focus({ preventScroll: true });
      } else if (ev.key === 'ArrowUp') {
        ev.preventDefault();
        opts[Math.max(i - 1, 0)]?.focus({ preventScroll: true });
      } else if (ev.key === 'Tab') closePicker();
    },
    true,
  );

  addEventListener('resize', closePicker);
  addEventListener(
    'scroll',
    (ev) => {
      if (open && !open.list.contains(ev.target as Node)) closePicker();
    },
    true,
  );
  // A re-render can drop the .pick that owns the open list: drop the list with it.
  new MutationObserver(() => {
    if (open && !open.p.isConnected) {
      open.list.remove();
      open = null;
    }
  }).observe(document.body, { childList: true, subtree: true });
  document.addEventListener('close', closePicker, true); // a <dialog> closing
}
