// What is planned, in the chat window: what an answer left in the agenda, the reminders that have
// rung and are still to be done, and the list of what is to come. The backend keeps it and rings
// (src-tauri/src/agenda.rs).
import type { AgendaChange, AgendaDue, AgendaItem } from '../lib/api';
import { esc } from '../lib/format';
import { lang, locale, t } from '../lib/i18n';

const CLOCK = '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/></svg>';
/** The snoozes of a reminder, in minutes; 0 is tomorrow at the same time. */
const SNOOZES = [10, 60, 0] as const;

const dayOf = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();

/** "2026-12-24T15:00" as it is said: "tomorrow, Thursday, December 24, at 15:00". */
export function whenText(at: string, now = new Date()): string {
  const d = new Date(at);
  if (Number.isNaN(d.getTime())) return at;
  const w = t.agenda;
  const hour = d.toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit', hour12: false });
  const days = Math.round((dayOf(d) - dayOf(now)) / 86_400_000);
  // Without the month, English says "23 Wednesday".
  const near = Math.abs(days) < 7 && lang() === 'es';
  const day = d.toLocaleDateString(locale(), {
    weekday: 'long',
    day: 'numeric',
    ...(near ? {} : { month: 'long' }),
    ...(d.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' }),
  });
  if (days === 0) return w.today(hour);
  if (days === 1) return w.tomorrow(day, hour);
  if (days === -1) return w.yesterday(hour);
  return w.on(day, hour);
}

/** How often it repeats, "" if it does not. */
export function oftenText(i: Pick<AgendaItem, 'every' | 'days' | 'day'>): string {
  const w = t.agenda;
  if (i.every === 'once') return '';
  if (i.every === 'day' || i.days.length === 7) return w.everyDay;
  if (i.every === 'month') return w.everyMonth(i.day);
  if (i.days.join() === '1,2,3,4,5') return w.workdays;
  // The 1st of January of 2024 was a Monday.
  const name = (d: number) => new Date(2024, 0, d).toLocaleDateString(locale(), { weekday: 'long' });
  return w.everyWeek(new Intl.ListFormat(locale(), { type: 'conjunction' }).format(i.days.map(name)));
}

const nameOf = (i: AgendaItem) => (i.kind === 'morning' || i.kind === 'report' ? t.agenda.kinds[i.kind] : i.text);
const timing = (i: AgendaItem) => [oftenText(i), whenText(i.at)].filter(Boolean).join(' · ');

/** What an answer did in the agenda, among what it filed. */
export function plannedHtml(c: AgendaChange): string {
  const w = t.agenda;
  const what = c.did === 'removed' ? w.removed : c.did === 'changed' ? w.changed : w.added[c.item.kind];
  return `<li class="planned ${c.did}"><div>${CLOCK}<b>${esc(nameOf(c.item))}</b></div><small>${esc(what)}${c.did === 'removed' ? '' : ` ${esc(timing(c.item))}`}</small></li>`;
}

/** The reminders that have rung, until they are done or put off. */
export function dueHtml(list: readonly AgendaDue[]): string {
  const w = t.agenda;
  const one = (d: AgendaDue) =>
    `<section class="due" data-due="${d.id}" aria-label="${esc(w.reminder)}"><header>${CLOCK}<small>${esc(w.reminder)} · ${esc(whenText(d.at))}</small></header><p>${esc(d.text)}</p>
      <div class="row"><button type="button" class="btn small primary" data-seen>${esc(w.done)}</button>${SNOOZES.map(
        (m) => `<button type="button" class="btn small ghost" data-seen="${m}">${esc(w.snooze[m])}</button>`,
      ).join('')}</div></section>`;
  return list.map(one).join('');
}

/** What is to come. */
export function agendaHtml(items: readonly AgendaItem[]): string {
  const w = t.agenda;
  const row = (i: AgendaItem) =>
    `<li><span>${i.kind === 'remind' ? '' : `<small class="chip">${esc(w.byItself)}</small> `}${esc(nameOf(i))}<small>${esc(timing(i))}</small></span><button type="button" class="ib" data-unplan="${i.id}" title="${esc(w.remove)}" aria-label="${esc(`${w.remove}: ${nameOf(i)}`)}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 6 12 12M18 6 6 18"/></svg></button></li>`;
  return `<b>${esc(w.title)}</b><ul>${items.map(row).join('')}</ul>`;
}
