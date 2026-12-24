import { beforeEach, describe, expect, it, vi } from 'vitest';

const back = vi.hoisted((): { said: () => Promise<string>; got: string[]; ready: boolean[] } => ({
  said: () => Promise.resolve(''),
  got: [],
  ready: [],
}));
vi.mock('../lib/api', () => ({
  errorText: (e: unknown) => (e as Error).message,
  commands: {
    chatDictate: (audio: string) => (back.got.push(audio), back.said()),
    chatListen: (on: boolean) => (back.ready.push(on), Promise.resolve(null)),
  },
}));

import { initVoice } from './voice';

/** A recorder that gives "hi" when it stops. */
class Recorder extends EventTarget {
  state = 'inactive';
  mimeType = 'audio/webm';
  start() {
    this.state = 'recording';
  }
  stop() {
    this.state = 'inactive';
    this.dispatchEvent(Object.assign(new Event('dataavailable'), { data: new Blob(['hi']) }));
    this.dispatchEvent(new Event('stop'));
  }
}
const ended = vi.fn();
const mic = vi.fn(() => Promise.resolve({ getTracks: () => [{ stop: ended }] }));
const host = { ready: vi.fn(() => true), text: vi.fn(), notice: vi.fn() };
let button: HTMLButtonElement;
let voice: ReturnType<typeof initVoice>;
let clock = 0;
const settle = () => new Promise((r) => setTimeout(r, 20));

beforeEach(() => {
  vi.clearAllMocks();
  host.ready.mockReturnValue(true);
  back.got = [];
  back.ready = [];
  back.said = () => Promise.resolve('buy milk');
  clock = 1000;
  vi.spyOn(Date, 'now').mockImplementation(() => clock);
  vi.stubGlobal('MediaRecorder', Recorder);
  Object.defineProperty(navigator, 'mediaDevices', { value: { getUserMedia: mic }, configurable: true });
  button = document.createElement('button');
  button.innerHTML = '<span></span>';
  voice = initVoice(button, host);
});

describe('the microphone', () => {
  it('writes what is said', async () => {
    button.click();
    await settle();
    expect(button.dataset.state).toBe('listening');
    clock += 3000;
    button.click();
    await settle();
    expect(back.got).toEqual([btoa('hi')]);
    // It gets ready while the user speaks.
    expect(back.ready).toEqual([true]);
    expect(host.text).toHaveBeenCalledWith('buy milk');
    expect(ended).toHaveBeenCalled();
    expect(button.dataset.state).toBe('idle');
  });

  it('forgets what is discarded and a click by mistake', async () => {
    expect(voice.cancel()).toBe(false);
    button.click();
    await settle();
    clock += 3000;
    expect(voice.cancel()).toBe(true);
    await settle();
    button.click();
    await settle();
    clock += 100;
    button.click();
    await settle();
    expect(back.got).toEqual([]);
    expect(back.ready).toEqual([true, false, true, false]);
    expect(ended).toHaveBeenCalledTimes(2);
    expect(button.dataset.state).toBe('idle');
  });

  it('says what is missing', async () => {
    host.ready.mockReturnValue(false);
    button.click();
    await settle();
    expect(mic).not.toHaveBeenCalled();
    host.ready.mockReturnValue(true);
    mic.mockRejectedValueOnce(new DOMException('', 'NotAllowedError'));
    button.click();
    await settle();
    expect(host.notice).toHaveBeenLastCalledWith(expect.stringContaining('permission'));
    mic.mockRejectedValueOnce(new DOMException('', 'NotFoundError'));
    button.click();
    await settle();
    expect(host.notice).toHaveBeenLastCalledWith('No microphone was found.');
    back.said = () => Promise.reject(new Error('No words were heard'));
    button.click();
    await settle();
    clock += 3000;
    button.click();
    await settle();
    expect(host.notice).toHaveBeenLastCalledWith('No words were heard');
    expect(button.disabled).toBe(false);
  });
});
