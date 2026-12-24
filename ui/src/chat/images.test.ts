import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../lib/api', () => ({ commands: {} }));

import { initShots, pastedImages } from './images';

const file = (name: string, type = 'image/png') => new File(['x'], name, { type });
const pasted = (files: File[], text = '') => ({ files, getData: () => text }) as unknown as DataTransfer;

describe('pasted images', () => {
  const said: string[] = [];
  /** How to end the reading of each image, by its name. */
  let reading: Record<string, (ok: boolean) => void> = {};
  const read = (f: File) =>
    new Promise<string>((ok, no) => (reading[f.name] = (good) => (good ? ok(`data:image/png;base64,${f.name}`) : no(new Error()))));
  function start() {
    document.body.innerHTML = '<div id="shots"></div>';
    const box = document.getElementById('shots') as HTMLElement;
    return { box, shots: initShots(box, { changed: () => undefined, notice: (x) => said.push(x) }, read) };
  }
  beforeEach(() => {
    said.length = 0;
    reading = {};
  });

  it('what brings text is text, though it carries a picture of itself', () => {
    expect(pastedImages(pasted([file('a'), file('b', 'text/csv')])).map((f) => f.name)).toEqual(['a']);
    expect(pastedImages(pasted([file('cells')], 'A1\tB1'))).toEqual([]);
    expect(pastedImages(null)).toEqual([]);
  });

  it('a message sent at once waits for them, in the order they were pasted', async () => {
    const { box, shots } = start();
    shots.add([file('a')]);
    shots.add([file('b')]);
    expect(shots.any()).toBe(true);
    const sent = shots.take();
    reading.b?.(true);
    reading.a?.(true);
    expect(await sent).toEqual(['data:image/png;base64,a', 'data:image/png;base64,b']);
    expect([shots.any(), box.hidden]).toEqual([false, true]);
  });

  it('one can be taken out, one that cannot be read is said, and there is a limit', async () => {
    const { box, shots } = start();
    shots.put(['data:1', 'data:2']);
    box.querySelector<HTMLElement>('[data-i="0"]')?.click();
    shots.add([file('bad')]);
    reading.bad?.(false);
    expect(await shots.take()).toEqual(['data:2']);
    expect(said.at(-1)).toMatch(/cannot be read/);
    shots.put(Array.from({ length: 8 }, (_, i) => `data:${i}`));
    expect(said.at(-1)).toMatch(/6 images/);
    expect(await shots.take()).toHaveLength(6);
  });
});
