import {
  TIP_TARGET_ATTRIBUTE,
  hideTip,
  moveTip,
  showTip,
} from "./cursor-tip-store";

const REST_MS = 300;
const APP_FRAME =
  ".app-header, .sidebar, .bottom-nav, .social-dock, .window-title-bar";

interface Held {
  element: Element;
  text: string;
  hadTarget: boolean;
}

const isCut = (element: Element) =>
  [element, ...element.querySelectorAll("*")].some(
    ({ scrollWidth, clientWidth, scrollHeight, clientHeight }) =>
      clientWidth > 0 &&
      (scrollWidth > clientWidth + 1 || scrollHeight > clientHeight + 1)
  );

const isAlreadyRead = (element: Element, text: string) =>
  element.textContent?.trim() === text.trim() && !isCut(element);

export function startTitleTips() {
  let held: Held | null = null;
  let timer = 0;
  let point = { clientX: 0, clientY: 0 };

  const show = () => {
    if (!held?.element.isConnected || isAlreadyRead(held.element, held.text)) {
      return;
    }
    showTip({ kind: "text", text: held.text }, point);
  };

  const release = () => {
    window.clearTimeout(timer);
    observer.disconnect();
    if (!held) return;
    const { element, text, hadTarget } = held;
    held = null;
    if (element.getAttribute("title") === "") {
      element.setAttribute("title", text);
    }
    if (!hadTarget) element.removeAttribute(TIP_TARGET_ATTRIBUTE);
    hideTip();
  };

  const observer = new MutationObserver(() => {
    if (!held) return;
    const text = held.element.getAttribute("title");
    if (text === "") return;
    if (text === null) {
      release();
      return;
    }
    held.text = text;
    held.element.setAttribute("title", "");
    window.clearTimeout(timer);
    show();
  });

  const hold = (element: Element, text: string) => {
    held = {
      element,
      text,
      hadTarget: element.hasAttribute(TIP_TARGET_ATTRIBUTE),
    };
    element.setAttribute("title", "");
    element.setAttribute(TIP_TARGET_ATTRIBUTE, "");
    observer.observe(element, { attributeFilter: ["title"] });
    timer = window.setTimeout(show, REST_MS);
  };

  const onOver = (event: PointerEvent) => {
    if (event.pointerType === "touch" || event.buttons !== 0) return;
    if (!(event.target instanceof Element)) return;
    const element = event.target.closest(`[title], [${TIP_TARGET_ATTRIBUTE}]`);
    if (element && element === held?.element) return;
    release();
    const text = element?.getAttribute("title");
    if (!element || !text || element.closest(APP_FRAME)) return;
    hold(element, text);
  };

  const onMove = ({ clientX, clientY }: PointerEvent) => {
    point = { clientX, clientY };
    if (held) moveTip(point);
  };

  const onDown = () => window.clearTimeout(timer);

  document.addEventListener("pointerover", onOver, true);
  document.addEventListener("pointermove", onMove, true);
  document.addEventListener("pointerdown", onDown, true);
  document.documentElement.addEventListener("pointerleave", release);

  return () => {
    release();
    document.removeEventListener("pointerover", onOver, true);
    document.removeEventListener("pointermove", onMove, true);
    document.removeEventListener("pointerdown", onDown, true);
    document.documentElement.removeEventListener("pointerleave", release);
  };
}
