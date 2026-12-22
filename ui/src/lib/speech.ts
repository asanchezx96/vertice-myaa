// The options to turn recordings into text (src-tauri/src/speech.rs), as they are shown.
import type { SpeechOption } from '../bindings';
import { locale, t } from './i18n';

const size = (mb: number) =>
  mb >= 1000 ? `${(mb / 1000).toLocaleString(locale(), { maximumFractionDigits: 1 })} GB` : `${mb.toLocaleString(locale())} MB`;

export const optionName = (id: string): string => t.chatSettings.option[id] ?? id;

/** How long it takes and what is left to download. */
export function optionCost(o: SpeechOption): string {
  const s = t.chatSettings;
  return [s.minutes(o.minutes.toLocaleString(locale()), o.measured), o.download_mb ? s.download(size(o.download_mb)) : '']
    .filter(Boolean)
    .join(' · ');
}
