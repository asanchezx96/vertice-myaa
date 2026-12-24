// Quick note (Ctrl+Alt+J): one box to write down whatever comes up without leaving what one is
// doing. It goes to the chat as if written there, about everything whatever the chat is limited
// to, and what became of it is told with a notice.
import '../../quick.css';

import { commands, errorText } from '../lib/api';
import { chatBy, loadChatPrefs } from '../lib/chatPrefs';
import { apply as applyTexts, setLang } from '../lib/i18n';

const q = document.querySelector('#q') as HTMLTextAreaElement;
const warn = document.querySelector('#warn') as HTMLElement;
let sending = false;

const close = () => void commands.quickClose();

function grow(): void {
  q.style.height = 'auto';
  q.style.height = `${q.scrollHeight}px`;
}

async function send(): Promise<void> {
  const text = q.value.trim();
  if (sending || !text) return;
  sending = true;
  try {
    const folders = await commands.foldersGet().catch(() => null);
    await commands.chatSend(chatBy(loadChatPrefs(), folders, null), text, [], []);
    close();
  } catch (e) {
    warn.textContent = errorText(e);
    warn.hidden = false;
  }
  sending = false;
}

q.addEventListener('input', () => {
  warn.hidden = true;
  grow();
});
document.addEventListener('keydown', (e) => {
  if (e.isComposing) return;
  if (e.key === 'Escape') close();
  else if (e.key === 'Enter' && !e.shiftKey) {
    e.preventDefault();
    void send();
  }
});
// Out of the way when it is not being used; with something written, it stays.
window.addEventListener('blur', () => {
  if (!q.value.trim()) close();
});
document.addEventListener('contextmenu', (e) => {
  if (!(e.target as Element).closest('textarea')) e.preventDefault();
});

const theme = localStorage.getItem('theme');
if (theme === 'dark' || theme === 'light') document.documentElement.setAttribute('data-theme', theme);
applyTexts();
void commands
  .stateGet()
  .then((s) => setLang(s.lang))
  .catch(() => undefined);
q.focus();
