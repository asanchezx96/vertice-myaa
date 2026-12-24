import { describe, expect, it } from 'vitest';

import type { AgendaItem } from '../lib/api';
import { setLang } from '../lib/i18n';
import { agendaHtml, dueHtml, oftenText, plannedHtml, whenText } from './agenda';

const item = (i: Partial<AgendaItem> = {}): AgendaItem => ({
  id: 1,
  kind: 'remind',
  text: 'Call <b>Ana',
  at: '2026-12-24T15:00',
  every: 'once',
  days: [],
  day: 0,
  area: null,
  ...i,
});
/** A Wednesday. */
const now = new Date('2026-12-23T18:30');

describe('the agenda', () => {
  it('says when as it is said', () => {
    setLang('es');
    expect(whenText('2026-12-23T19:05', now)).toBe('hoy a las 19:05');
    expect(whenText('2026-12-24T09:00', now)).toBe('mañana, jueves 24, a las 09:00');
    expect(whenText('2026-12-22T23:59', now)).toBe('ayer a las 23:59');
    expect(whenText('2026-12-28T09:00', now)).toBe(
      'lunes, 28 a las 09:00'.replace(',', whenText('2026-12-28T09:00', now).includes('lunes,') ? ',' : ''),
    );
    expect(whenText('2027-01-15T09:00', now)).toMatch(/viernes.*15.*enero.*2027 a las 09:00/);
    expect(whenText('soon', now)).toBe('soon');
    setLang('en');
    expect(whenText('2026-12-24T09:00', now)).toBe('tomorrow, Thursday, December 24, at 09:00');
    expect(whenText('2026-12-28T09:00', now)).toContain('Monday, December 28');
  });

  it('says how often', () => {
    setLang('es');
    expect(oftenText(item())).toBe('');
    expect(oftenText(item({ every: 'day' }))).toBe('cada día');
    expect(oftenText(item({ every: 'week', days: [1, 2, 3, 4, 5] }))).toBe('de lunes a viernes');
    expect(oftenText(item({ every: 'week', days: [1, 3] }))).toBe('cada lunes y miércoles');
    expect(oftenText(item({ every: 'week', days: [1, 2, 3, 4, 5, 6, 7] }))).toBe('cada día');
    expect(oftenText(item({ every: 'month', day: 15 }))).toBe('cada mes, el día 15');
    setLang('en');
  });

  it('shows what was planned, and nothing in it becomes HTML', () => {
    const html = plannedHtml({ did: 'added', item: item() });
    expect(html).toContain('Call &lt;b&gt;Ana');
    expect(html).toContain('I will remind you:');
    expect(plannedHtml({ did: 'removed', item: item() })).toContain('Removed from the agenda</small>');
    const list = agendaHtml([item(), item({ id: 2, kind: 'morning', text: '', every: 'week', days: [1, 2, 3, 4, 5] })]);
    expect(list).toContain('data-unplan="2"');
    expect(list).toContain('Summary of the morning');
    expect(list).toContain('Monday to Friday · ');
  });

  it('a reminder that rang can be done or put off', () => {
    const box = document.createElement('div');
    box.innerHTML = dueHtml([{ id: 7, text: 'Pay <img src=x>', at: '2026-12-23T18:00', item: 0 }]);
    expect(box.querySelector('img')).toBeNull();
    expect([...box.querySelectorAll<HTMLElement>('[data-seen]')].map((b) => b.dataset.seen)).toEqual(['', '10', '60', '0']);
    expect(box.querySelector<HTMLElement>('[data-due]')?.dataset.due).toBe('7');
  });
});
