import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../../lib/api', () => ({ commands: {} }));

import type { AppState, Counts } from '../../lib/api';
import { lastDays } from '../../lib/format';
import { setTable } from '../../lib/pricing';
import { data, ui } from '../state';
import { render } from './usage';
import page from '../../../index.html?raw';

const c = (n: number): Counts => ({ in: n, out: n, cr: 0, cw: 0, n: 1 });

describe('Activity › Chat', () => {
  beforeEach(() => {
    document.body.innerHTML = /<body>([\s\S]*)<script/.exec(page)?.[1] ?? '';
    setTable({ date: '2026-12-15', note: '', models: [{ re: 'sonnet', i: 1, o: 1, cr: 0, cw: 0 }] });
    ui.subtabs.usage = 'chat';
  });

  it('adds up what the chat has spent in the period, apart from the history', () => {
    const [before = '', today = ''] = lastDays(2);
    data.S = {
      usageErrors: { claude: 'unreadable' },
      usage: { claude: { [today]: { sonnet: c(9e6) } }, codex: {}, gemini: {} },
      chatUsage: { claude: { [today]: { sonnet: c(1e6) }, [before]: { sonnet: c(2e6) } }, codex: { [today]: { 'codex-default': c(500) } } },
    } as unknown as AppState;
    ui.range = 1;
    render();
    const cards = () => [...document.querySelectorAll('#chatTotals .total')].map((x) => x.querySelector('.num')?.textContent ?? '');
    expect(cards()).toHaveLength(3);
    expect(cards()[0]).toMatch(/^2(\.0)?\s?M ≈ \$2\.00/);
    expect(document.querySelector('#chatTotals')?.textContent).not.toContain('unreadable');
    // What has no known price is said, not counted as free.
    expect(document.querySelector('#chatTotal')?.textContent).toMatch(/2 answers · ≈ \$2\.00\*/);
    ui.range = 7;
    render();
    expect(document.querySelector('#chatTotal')?.textContent).toMatch(/3 answers · ≈ \$6\.00\*/);
  });
});
