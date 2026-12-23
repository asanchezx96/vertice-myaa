// Images pasted in the chat: the ones waiting above the box to go with the next message, and the
// ones of the messages, which the backend keeps in files and gives by their name.
import { commands } from '../lib/api';
import { esc } from '../lib/format';
import { t } from '../lib/i18n';

/** The backend takes no more in one message (MAX_IMAGES in chat.rs). */
const MAX = 6;
/** Larger ones are made smaller: the models see no more detail and it would only take longer. */
const MAX_SIDE = 2500;
const MAX_BYTES = 4 << 20;
const KEPT = /^image\/(png|jpeg|gif|webp)$/;

/** The images of what is pasted. Cells or text also bring a picture of themselves: they are text. */
export function pastedImages(data: DataTransfer | null): File[] {
  if (!data || data.getData('text/plain').trim()) return [];
  return [...data.files].filter((f) => f.type.startsWith('image/'));
}

const asUrl = (file: Blob) =>
  new Promise<string>((ok, no) => {
    const r = new FileReader();
    r.onload = () => ok(r.result as string);
    r.onerror = () => no(r.error ?? new Error());
    r.readAsDataURL(file);
  });

/** As a `data:` URL, in a format and a size that every agent takes. */
async function prepare(file: File): Promise<string> {
  const bmp = await createImageBitmap(file);
  const scale = Math.min(1, MAX_SIDE / Math.max(bmp.width, bmp.height));
  if (scale === 1 && KEPT.test(file.type) && file.size <= MAX_BYTES) return asUrl(file);
  const c = document.createElement('canvas');
  c.width = Math.round(bmp.width * scale);
  c.height = Math.round(bmp.height * scale);
  c.getContext('2d')?.drawImage(bmp, 0, 0, c.width, c.height);
  bmp.close();
  const png = c.toDataURL('image/png');
  return png.length * 0.75 <= MAX_BYTES ? png : c.toDataURL('image/jpeg', 0.9);
}

/** The images waiting for the message to be sent, in `box`. */
export function initShots(box: HTMLElement, host: { changed: () => void; notice: (text: string) => void }, read = prepare) {
  let list: string[] = [];
  /** The ones still being read. */
  let coming: Promise<unknown> = Promise.resolve();
  let left = 0;

  function render(): void {
    box.hidden = !list.length;
    box.innerHTML = list
      .map(
        (url, i) =>
          `<span class="shot"><img src="${esc(url)}" alt="${esc(t.chat.image)}" /><button type="button" data-i="${i}" title="${esc(t.chat.dropImage)}" aria-label="${esc(t.chat.dropImage)}">×</button></span>`,
      )
      .join('');
    host.changed();
  }
  function put(urls: string[]): void {
    list = [...list, ...urls];
    if (list.length > MAX) host.notice(t.chat.tooManyImages(MAX));
    list = list.slice(0, MAX);
    render();
  }

  box.addEventListener('click', (e) => {
    const i = (e.target as Element).closest<HTMLElement>('[data-i]')?.dataset.i;
    if (i === undefined) return;
    list.splice(Number(i), 1);
    render();
  });

  return {
    add(files: File[]): void {
      host.notice('');
      left += files.length;
      host.changed();
      const all = Promise.all(files.map((f) => read(f).catch(() => '')));
      // One after another, to keep the order in which they were pasted.
      coming = Promise.all([all, coming]).then(([urls]) => {
        left -= files.length;
        if (urls.includes('')) host.notice(t.chat.badImage);
        put(urls.filter(Boolean));
      });
    },
    put,
    any: (): boolean => list.length + left > 0,
    /** The ones to send: they are no longer waiting. */
    async take(): Promise<string[]> {
      await coming;
      const out = list;
      list = [];
      render();
      return out;
    },
  };
}

/** The images of a message, to be filled by `fillImages`. */
export const imagesHtml = (names: readonly string[]): string =>
  names.length
    ? `<div class="shots">${names.map((i) => `<button type="button" class="shot" data-zoom title="${esc(t.chat.zoom)}"><img data-image="${esc(i)}" alt="${esc(t.chat.image)}" /></button>`).join('')}</div>`
    : '';

const loaded = new Map<string, Promise<string>>();

/** Asks for the images on the page that are not there yet. Each one is asked for once. */
export function fillImages(root: ParentNode): void {
  for (const img of root.querySelectorAll<HTMLImageElement>('img[data-image]:not([src])')) {
    const name = img.dataset.image ?? '';
    const url = loaded.get(name) ?? commands.chatImage(name);
    loaded.set(name, url);
    url.then(
      (u) => (img.src = u),
      () => loaded.delete(name),
    );
  }
}
