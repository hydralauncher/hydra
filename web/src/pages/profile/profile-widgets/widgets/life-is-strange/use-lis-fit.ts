import { useEffect, useLayoutEffect, useState, type RefObject } from "react";

const all = <E extends HTMLElement>(root: ParentNode, selector: string) => [
  ...root.querySelectorAll<E>(selector),
];

const tight = (element: HTMLElement) => {
  const range = document.createRange();
  range.selectNodeContents(element);
  return range.getBoundingClientRect();
};

const FONT_STEP_PX = 0.3;
const MIN_PAGE_FONT_PX = 4;
const LAST_RESORT_FONT_RATIO = 0.8;
const MAX_LIFT_PX = 46;
const MAX_SHIFT_PX = 26;
const RIGHT_MARGIN_PX = 8;
const TOP_MARGIN_PX = 20;
const BOTTOM_MARGIN_PX = 6;
const COVER_EDGE_PX = 8;
const COVER_GAP_PX = 3;
const SQUEEZE_MIN = 0.56;
const SQUEEZE_STEP = 0.04;
const SQUEEZE_LAST_RESORT = 0.6;
const SAME_LINE_PX = 7;
const OVERLAP_PX = 6;
const LINE_GAP_PX = 1;
const DEFAULT_FIT_MIN_PX = 12;
const FIT_STEP_PX = 0.5;
const OVERFLOW_TOLERANCE_PX = 0.5;
const MIN_OPTION_FONT_PX = 12;
const OPTIONS_MARGIN_PX = 24;

interface Box {
  t: number;
  b: number;
  l: number;
  r: number;
  m: number;
}

interface Page {
  page: HTMLElement;
  texts: HTMLElement[];
  base: number[];
  order: number[];
}

const fontSize = (element: Element) =>
  Number.parseFloat(getComputedStyle(element).fontSize);

const showing = (element: Element) => !element.closest(".lis-in[inert]");

function measure(texts: HTMLElement[], paper: HTMLElement): Box[] {
  const scope = paper.closest(".lis-bw") ?? paper.parentElement ?? paper;
  const paperRect = paper.getBoundingClientRect();
  const k = paperRect.width / paper.offsetWidth || 1;
  const covers = all(scope, ".lis-pn, .lis-cr .lis-aw:not(:disabled)")
    .filter(showing)
    .map((element) => element.getBoundingClientRect());
  const floor = paper.offsetHeight - BOTTOM_MARGIN_PX;
  return texts.map(tight).map((box) => {
    const limits = covers
      .filter(
        (cover) =>
          box.right > cover.left + COVER_EDGE_PX * k &&
          box.left < cover.right - COVER_EDGE_PX * k
      )
      .map((cover) => (cover.top - paperRect.top) / k + COVER_GAP_PX);
    return {
      t: (box.top - paperRect.top) / k,
      b: (box.bottom - paperRect.top) / k,
      l: (box.left - paperRect.left) / k,
      r: (box.right - paperRect.left) / k,
      m: Math.min(floor, ...limits),
    };
  });
}

function stack(boxes: Box[], order: number[], top: number, squeeze: number) {
  const placed: number[] = [];
  let need = 0;
  for (const i of order) {
    let y = top + (boxes[i].t - top) * squeeze;
    for (const j of order.slice(0, order.indexOf(i))) {
      const overlap =
        Math.min(boxes[i].r, boxes[j].r) - Math.max(boxes[i].l, boxes[j].l);
      if (boxes[i].t > boxes[j].t + SAME_LINE_PX && overlap > OVERLAP_PX) {
        y = Math.max(y, placed[j] + boxes[j].b - boxes[j].t + LINE_GAP_PX);
      }
    }
    placed[i] = y;
    need = Math.max(need, y + boxes[i].b - boxes[i].t - boxes[i].m);
  }
  return { placed, need };
}

function place(
  { page, texts, base, order }: Page,
  paper: HTMLElement,
  lastResort: boolean
) {
  page.style.translate = "0 0";
  texts.forEach((text, i) => {
    text.style.top = `${base[i]}px`;
    text.style.translate = "";
  });
  const boxes = measure(texts, paper);
  const top = Math.min(...boxes.map((box) => box.t));
  const room = Math.min(MAX_LIFT_PX, Math.max(0, top - TOP_MARGIN_PX));
  for (let squeeze = 1; squeeze >= SQUEEZE_MIN; squeeze -= SQUEEZE_STEP) {
    const { placed, need } = stack(boxes, order, top, squeeze);
    const forced = lastResort && squeeze < SQUEEZE_LAST_RESORT;
    if (need > room && !forced) continue;
    texts.forEach((text, i) => {
      const over = boxes[i].r - paper.offsetWidth + RIGHT_MARGIN_PX;
      const shift = Math.min(MAX_SHIFT_PX, Math.max(0, over));
      text.style.top = `${(base[i] + placed[i] - boxes[i].t).toFixed(1)}px`;
      text.style.translate = shift ? `${(-shift).toFixed(1)}px 0` : "";
    });
    page.style.translate = `0 ${(-Math.min(need, room)).toFixed(1)}px`;
    return true;
  }
  return false;
}

function fitPage(root: HTMLElement) {
  const paper = all(root, ".lis-pg").find(showing);
  const page = paper?.querySelector<HTMLElement>(".lis-sh");
  if (!paper || !page) return;
  const texts = all(page, ".lis-jt");
  if (!texts.length) return;
  for (const text of texts) {
    text.style.fontSize = "";
    text.style.lineHeight = "";
  }
  const base = texts.map((text) => Number(text.dataset.top));
  const order = texts.map((_, i) => i).sort((a, b) => base[a] - base[b]);
  const first = fontSize(texts[0]);
  const ratio =
    Number.parseFloat(getComputedStyle(texts[0]).lineHeight) / first;

  for (let size = first; size > MIN_PAGE_FONT_PX; size -= FONT_STEP_PX) {
    if (size < first) {
      for (const text of texts) {
        text.style.fontSize = `${size}px`;
        text.style.lineHeight = String(ratio);
      }
    }
    const lastResort = size <= first * LAST_RESORT_FONT_RATIO;
    if (place({ page, texts, base, order }, paper, lastResort)) return;
  }
}

const overflows = (element: HTMLElement) =>
  element.scrollWidth > element.clientWidth + OVERFLOW_TOLERANCE_PX;

function fitLine(element: HTMLElement) {
  element.style.fontSize = "";
  element.style.whiteSpace = "";
  const min = Number(element.dataset.fit) || DEFAULT_FIT_MIN_PX;
  let size = fontSize(element);
  while (size > min && overflows(element)) {
    size -= FIT_STEP_PX;
    element.style.fontSize = `${size}px`;
  }
  if (overflows(element)) element.style.whiteSpace = "normal";
}

function fitBlock(element: HTMLElement) {
  const parent = element.parentElement;
  if (!parent) return;
  element.style.fontSize = "";
  const min = Number(element.dataset.fitb) || DEFAULT_FIT_MIN_PX;
  const isCover = parent.matches(".lis-ct2");
  const spills = () =>
    element.scrollHeight > element.clientHeight + 1 ||
    element.offsetHeight > parent.clientHeight + 1 ||
    element.scrollWidth > element.clientWidth + 1 ||
    (isCover && parent.scrollHeight > parent.clientHeight + 1);
  let size = fontSize(element);
  while (size > min && spills()) {
    size -= FIT_STEP_PX;
    element.style.fontSize = `${size}px`;
  }
}

function fitOptions(list: HTMLElement) {
  list.style.fontSize = "";
  const box = list.parentElement;
  const parent = list.closest<HTMLElement>(
    ".lis-maj, .lis-last, .lis-fin > div"
  );
  if (!parent || !box) return;
  const spills = () =>
    parent.scrollHeight > parent.clientHeight + 1 ||
    list.offsetHeight > parent.clientHeight ||
    (box !== parent &&
      box.offsetHeight > parent.clientHeight - OPTIONS_MARGIN_PX);
  let size = fontSize(list);
  while (size > MIN_OPTION_FONT_PX && spills()) {
    size -= FIT_STEP_PX;
    list.style.fontSize = `${size}px`;
  }
}

function fit(root: HTMLElement) {
  const { transform } = root.style;
  root.style.transform = "none";
  all(root, "[data-fit]").forEach(fitLine);
  fitPage(root);
  all(root, "[data-fitb]").forEach(fitBlock);
  all(root, ".lis-opts").forEach(fitOptions);
  root.style.transform = transform;
}

export function useLisFit(ref: RefObject<HTMLElement | null>) {
  const [fontsRound, setFontsRound] = useState(0);
  useEffect(() => {
    const bump = () => setFontsRound((round) => round + 1);
    document.fonts.ready.then(bump).catch(() => undefined);
    document.fonts.addEventListener("loadingdone", bump);
    return () => document.fonts.removeEventListener("loadingdone", bump);
  }, []);
  useLayoutEffect(() => {
    if (ref.current) fit(ref.current);
  }, [ref, fontsRound]);
  useLayoutEffect(() => {
    const root = ref.current;
    if (!root) return;
    const observer = new MutationObserver(() => fit(root));
    observer.observe(root, { childList: true, subtree: true });
    fit(root);
    return () => observer.disconnect();
  });
}
