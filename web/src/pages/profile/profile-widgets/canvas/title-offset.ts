const TITLE = ".widget-text__label, .note__title, .fav__tag";
const FILLED = ".fav__tag, .coll__stack, .note--paper, .note--highlight";
const LINES = '[data-under-bar="lines"]';
const ROOM = '[data-under-bar="room"]';
const UNDER_BAR = `[data-under-bar]:not(${ROOM})`;
const NAME_PADDING = 2;
const MAX_LEFT = 120;
const MAX_TOP = 24;
const TINT_BOTTOM = 56;
const NAME_BOTTOM = 34;
const TEXT_TOP = 40;
const TEXT_TOP_TINTED = 46;

interface TitleFit {
  frame: HTMLElement;
  own: "slide" | "fade" | null;
  left: number;
  top: number;
  isBare: boolean;
  isLow: boolean;
  covered: { el: HTMLElement; shift: number }[];
  clear: HTMLElement[];
}

const isShown = (el: Element) => el.getClientRects().length > 0;

const textRange = (el: Element) => {
  const range = document.createRange();
  range.selectNodeContents(el);
  return range;
};

const shiftNow = (el: Element) => {
  const [, down = "0"] = getComputedStyle(el).translate.split(" ");
  return Number.parseFloat(down);
};

const firstLineTop = (el: Element) => {
  const box = el.getBoundingClientRect();
  const line = textRange(el).getClientRects()[0] ?? box;
  return Math.max(box.top, line.top) - shiftNow(el);
};

export const titleName = (frame: Element) =>
  frame.querySelector<HTMLElement>(
    ":scope > .widget-frame__bar > .widget-frame__name"
  );

function readTitle(frame: HTMLElement, canSlide: boolean): TitleFit | null {
  const name = titleName(frame);
  if (!name || !frame.offsetWidth) return null;
  const box = frame.getBoundingClientRect();
  const scale = box.width / frame.offsetWidth;
  const x = (left: number) => (left - box.left) / scale - frame.clientLeft;
  const y = (top: number) => (top - box.top) / scale - frame.clientTop;

  const title = [...frame.querySelectorAll<HTMLElement>(TITLE)].find(
    (el) => isShown(el) && el.textContent
  );
  const lines = frame.querySelector<HTMLElement>(LINES);
  const isBare = Boolean(title ?? lines) && !frame.querySelector(FILLED);

  let own: TitleFit["own"] = null;
  let left = 0;
  let top = 0;
  if (title) {
    const text = textRange(title).getBoundingClientRect();
    left = x(text.left) - name.offsetLeft - NAME_PADDING;
    top =
      y(text.top + text.height / 2) - name.offsetTop - name.offsetHeight / 2;
    const isSame =
      title.textContent?.trim() === name.textContent?.trim() &&
      name.scrollWidth <= name.clientWidth;
    const isNear = Math.abs(left) <= MAX_LEFT && Math.abs(top) <= MAX_TOP;
    own = canSlide && isSame && isNear ? "slide" : "fade";
  }

  const covered: TitleFit["covered"] = [];
  const clear: HTMLElement[] = [];
  const textTop = isBare ? TEXT_TOP : TEXT_TOP_TINTED;
  let isLow = frame.querySelector(ROOM) !== null;
  for (const el of frame.querySelectorAll<HTMLElement>(UNDER_BAR)) {
    const isLines = el === lines;
    const start = y(
      isLines ? firstLineTop(el) : el.getBoundingClientRect().top
    );
    if (!isShown(el) || start >= (isLines ? textTop : NAME_BOTTOM)) {
      clear.push(el);
    } else {
      covered.push({ el, shift: Math.ceil(textTop - start) });
    }
    isLow ||= isLines && isShown(el) && start < TINT_BOTTOM;
  }
  return { frame, own, left, top, isBare, isLow, covered, clear };
}

function writeTitle({
  frame,
  own,
  left,
  top,
  isBare,
  isLow,
  covered,
  clear,
}: TitleFit) {
  if (own) frame.dataset.ownTitle = own;
  else delete frame.dataset.ownTitle;
  frame.toggleAttribute("data-bare", isBare);
  frame.toggleAttribute("data-low", isLow);
  frame.style.setProperty("--lx", `${left.toFixed(1)}px`);
  frame.style.setProperty("--ly", `${top.toFixed(1)}px`);
  for (const el of clear) el.removeAttribute("data-covered");
  for (const { el, shift } of covered) {
    el.setAttribute("data-covered", "");
    el.style.setProperty("--bar-shift", `${shift}px`);
  }
}

export function fitTitles(frames: Iterable<HTMLElement>, canSlide: boolean) {
  const fits = [...frames].map((frame) => readTitle(frame, canSlide));
  for (const fit of fits) if (fit) writeTitle(fit);
}
