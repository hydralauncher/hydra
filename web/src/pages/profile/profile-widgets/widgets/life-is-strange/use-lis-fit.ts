import { useEffect, useLayoutEffect, useState, type RefObject } from "react";

const all = <E extends HTMLElement>(root: ParentNode, selector: string) => [
  ...root.querySelectorAll<E>(selector),
];

const tight = (element: HTMLElement) => {
  const range = document.createRange();
  range.selectNodeContents(element);
  return range.getBoundingClientRect();
};

function fitPage(root: HTMLElement) {
  const page = root.querySelector<HTMLElement>(".lis-sh");
  const paper = root.querySelector<HTMLElement>(".lis-pg");
  if (!page || !paper) return;
  const texts = all(page, ".lis-jt");
  if (!texts.length) return;
  for (const text of texts) {
    text.style.fontSize = "";
    text.style.lineHeight = "";
  }
  const paperRect = paper.getBoundingClientRect();
  const k = paperRect.width / paper.offsetWidth || 1;
  const height = paper.offsetHeight;
  const covers = all(root, ".lis-pn, .lis-cbar").map((element) =>
    element.getBoundingClientRect()
  );
  const base = texts.map((text) => Number(text.dataset.top));
  const first = parseFloat(getComputedStyle(texts[0]).fontSize);
  const ratio = parseFloat(getComputedStyle(texts[0]).lineHeight) / first;
  const order = texts.map((_, i) => i).sort((a, b) => base[a] - base[b]);

  for (let size = first; size > 4; size -= 0.3) {
    if (size < first) {
      for (const text of texts) {
        text.style.fontSize = `${size}px`;
        text.style.lineHeight = String(ratio);
      }
    }
    page.style.translate = "0 0";
    texts.forEach((text, i) => (text.style.top = `${base[i]}px`));
    const boxes = texts.map(tight).map((box) => ({
      t: (box.top - paperRect.top) / k,
      b: (box.bottom - paperRect.top) / k,
      l: box.left,
      r: box.right,
      m: covers.some(
        (cover) =>
          box.right > cover.left + 8 * k && box.left < cover.right - 8 * k
      )
        ? (covers[0].top - paperRect.top) / k + 3
        : height - 6,
    }));
    const top = Math.min(...boxes.map((box) => box.t));
    const room = Math.min(46, Math.max(0, top - 20));
    const last = size <= first * 0.88;
    for (let squeeze = 1; squeeze >= 0.56; squeeze -= 0.04) {
      const placed: number[] = [];
      let need = 0;
      for (const i of order) {
        let y = top + (boxes[i].t - top) * squeeze;
        for (const j of order) {
          if (j === i) break;
          const overlap =
            Math.min(boxes[i].r, boxes[j].r) - Math.max(boxes[i].l, boxes[j].l);
          if (boxes[i].t > boxes[j].t + 7 && overlap > 6 * k) {
            y = Math.max(y, placed[j] + boxes[j].b - boxes[j].t + 1);
          }
        }
        placed[i] = y;
        need = Math.max(need, y + boxes[i].b - boxes[i].t - boxes[i].m);
      }
      if (need > room && !(last && squeeze < 0.6)) continue;
      texts.forEach((text, i) => {
        text.style.top = `${(base[i] + placed[i] - boxes[i].t).toFixed(1)}px`;
      });
      page.style.translate = `0 ${(-Math.min(need, room)).toFixed(1)}px`;
      return;
    }
  }
}

function fit(root: HTMLElement) {
  for (const element of all(root, "[data-fit]")) {
    element.style.fontSize = "";
    element.style.whiteSpace = "";
    const min = Number(element.dataset.fit) || 12;
    let size = parseFloat(getComputedStyle(element).fontSize);
    while (size > min && element.scrollWidth > element.clientWidth + 0.5) {
      size -= 0.5;
      element.style.fontSize = `${size}px`;
    }
    if (element.scrollWidth > element.clientWidth + 0.5) {
      element.style.whiteSpace = "normal";
    }
  }
  fitPage(root);
  for (const list of all(root, ".lis-opts")) {
    list.style.fontSize = "";
    const parent = list.closest<HTMLElement>(
      ".lis-maj, .lis-last, .lis-fin > div"
    );
    if (!parent) continue;
    let size = parseFloat(getComputedStyle(list).fontSize);
    while (
      size > 12 &&
      (parent.scrollHeight > parent.clientHeight + 1 ||
        list.offsetHeight > parent.clientHeight)
    ) {
      size -= 0.5;
      list.style.fontSize = `${size}px`;
    }
  }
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
