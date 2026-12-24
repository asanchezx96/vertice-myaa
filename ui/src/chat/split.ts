// The bar between the answer pinned above and the conversation: dragging it shares the height of
// the window between them. The answer takes that share at most: a shorter one takes what it needs.
const KEY = 'vertice:chat-split';
const MIN = 0.12;
const MAX = 0.8;
const STEP = 0.05;

/** `resize` makes the change keeping the place of the conversation. */
export function initSplit(bar: HTMLElement, pin: HTMLElement, resize: (draw: () => void) => void): void {
  /** Share of the window for the answer; 0: the usual one. */
  let share = Number(localStorage.getItem(KEY)) || 0;

  function apply(): void {
    if (share) pin.style.setProperty('--share', `${(share * 100).toFixed(1)}vh`);
    else pin.style.removeProperty('--share');
  }
  /** Up to `height`, but no more than the answer needs: past that the bar would not move. */
  function set(height: number): void {
    const text = pin.querySelector('.md');
    const whole = pin.offsetHeight + (text ? text.scrollHeight - text.clientHeight : 0);
    share = Math.min(MAX, Math.max(MIN, Math.min(height, whole) / window.innerHeight));
    resize(apply);
  }
  const keep = () => (share ? localStorage.setItem(KEY, share.toFixed(3)) : localStorage.removeItem(KEY));

  /** Where the bar was taken, from its top. */
  let grip: number | null = null;
  bar.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    e.preventDefault(); // it selects no text
    grip = e.clientY - bar.getBoundingClientRect().top;
    bar.setPointerCapture(e.pointerId);
    bar.classList.add('on');
  });
  bar.addEventListener('pointermove', (e) => {
    if (grip !== null) set(e.clientY - grip - pin.getBoundingClientRect().top);
  });
  bar.addEventListener('lostpointercapture', () => {
    grip = null;
    bar.classList.remove('on');
    keep();
  });
  bar.addEventListener('dblclick', () => {
    share = 0;
    resize(apply);
    keep();
  });
  bar.addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
    e.preventDefault();
    set(pin.offsetHeight + (e.key === 'ArrowDown' ? STEP : -STEP) * window.innerHeight);
    keep();
  });
  apply();
}
