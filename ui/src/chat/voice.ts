// The microphone of the chat: what the user says is turned into text in this computer, by what
// transcribes the recordings (src-tauri/src/speech.rs), and left in the box for them to look over.
import { commands, errorText } from '../lib/api';
import { t } from '../lib/i18n';

/** It stops by itself after this long: it is for a message, not for a meeting. */
const MAX_MS = 5 * 60_000;
/** Shorter than this was a click by mistake. */
const MIN_MS = 400;

const base64 = (b: Blob) =>
  new Promise<string>((ok, no) => {
    const r = new FileReader();
    r.onload = () => ok((r.result as string).split(',')[1] ?? '');
    r.onerror = () => no(r.error ?? new Error());
    r.readAsDataURL(b);
  });

export interface VoiceHost {
  /** Whether there is something to transcribe with; if not, it offers it. */
  ready: () => boolean;
  /** What was heard. */
  text: (said: string) => void;
  notice: (text: string) => void;
}

export function initVoice(button: HTMLButtonElement, host: VoiceHost) {
  let rec: MediaRecorder | null = null;
  let state: 'idle' | 'asking' | 'listening' | 'writing' = 'idle';
  let clock = 0;
  let drop = false;
  /** What listens, getting ready. */
  let ready: Promise<unknown> = Promise.resolve();

  function render(secs = 0): void {
    const c = t.chat.voice;
    button.dataset.state = state;
    button.disabled = state === 'asking' || state === 'writing';
    button.title = state === 'listening' ? c.stop : state === 'writing' ? c.writing : c.start;
    button.setAttribute('aria-label', button.title);
    button.setAttribute('aria-pressed', String(state === 'listening'));
    const time = button.querySelector('span');
    if (time)
      time.textContent =
        state === 'listening' ? `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, '0')}` : state === 'writing' ? '…' : '';
  }

  function set(to: typeof state): void {
    state = to;
    render();
  }

  async function finish(parts: Blob[], ms: number, type: string): Promise<void> {
    if (drop || ms < MIN_MS || !parts.length) {
      void ready.then(() => commands.chatListen(false)).catch(() => undefined);
      return set('idle');
    }
    set('writing');
    try {
      await ready;
      host.text(await commands.chatDictate(await base64(new Blob(parts, { type }))));
    } catch (e) {
      host.notice(errorText(e));
    }
    set('idle');
  }

  async function start(): Promise<void> {
    host.notice('');
    if (!host.ready()) return;
    set('asking');
    let mic: MediaStream;
    try {
      mic = await navigator.mediaDevices.getUserMedia({ audio: true });
    } catch (e) {
      // Windows or the user said no, or there is none.
      host.notice(e instanceof DOMException && e.name === 'NotFoundError' ? t.chat.voice.none : t.chat.voice.denied);
      return set('idle');
    }
    const parts: Blob[] = [];
    const began = Date.now();
    drop = false;
    const r = new MediaRecorder(mic);
    rec = r;
    r.addEventListener('dataavailable', (e) => {
      if (e.data.size) parts.push(e.data);
    });
    r.addEventListener('stop', () => {
      clearInterval(clock);
      // The light of the microphone goes off at once.
      for (const track of mic.getTracks()) track.stop();
      rec = null;
      void finish(parts, Date.now() - began, r.mimeType);
    });
    r.start();
    // If it cannot get ready now, it will be seen when there is something to write.
    ready = commands.chatListen(true).catch(() => undefined);
    set('listening');
    clock = window.setInterval(() => {
      const ms = Date.now() - began;
      render(Math.floor(ms / 1000));
      if (ms > MAX_MS) stop();
    }, 500);
  }

  function stop(): void {
    if (rec?.state === 'recording') rec.stop();
  }

  button.addEventListener('click', () => {
    if (state === 'listening') stop();
    else if (state === 'idle') void start();
  });
  render();

  return {
    render: () => render(),
    /** Stops listening without writing anything; `false` if it was not listening. */
    cancel(): boolean {
      if (state !== 'listening') return false;
      drop = true;
      stop();
      return true;
    },
  };
}
