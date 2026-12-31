import { useCallback, useEffect, useRef, useState } from "react";
import cn from "classnames";
import { useBmw } from "./bmw-view";
import type { BmwJournal } from "./bmw-types";
import {
  createPagePainter,
  PAGE_OVERSAMPLE,
  runAnimation,
  tiltedPainter,
  type PagePainter,
} from "./bmw-page-paint";

const DRAW_VISIBILITY_THRESHOLD = 0.4;
const FIRST_MS = 4000;
const AGAIN_MS = 150;
const SCROLL_WIDTH = 501.5;
const SCROLL_HEIGHT = 540;
const SHEET_WIDTH = 290;
const SHEET_HEIGHT = 466;
const SEAL_PICTURE_PX = 1024;
const NO_PERSPECTIVE = window.matchMedia("(-webkit-transform-3d: 0)").matches;

const sealPercent = (px: number) => `${(px / SEAL_PICTURE_PX) * 100}%`;

interface PageProps {
  id: number | null;
  journal: BmwJournal;
  x: number;
  y: number;
  h: number;
}

function PageImage({
  id,
  journal,
  x,
  y,
  h,
  seen,
  animate,
  leaving,
  onGone,
}: Readonly<
  PageProps & {
    seen: Set<number>;
    animate: boolean;
    leaving: boolean;
    onGone: () => void;
  }
>) {
  const view = useBmw();
  const root = useRef<HTMLDivElement>(null);
  const frame = useRef<HTMLDivElement>(null);
  const pen = useRef<PagePainter | null>(null);

  const k = h / SCROLL_HEIGHT;
  const w = Math.ceil(Math.round(SHEET_WIDTH * k) * PAGE_OVERSAMPLE);
  const t = Math.ceil(Math.round(SHEET_HEIGHT * k) * PAGE_OVERSAMPLE);
  const name = id === null ? "" : `j${id}`;
  const ring = id === null ? undefined : journal.ring[id];
  const sheet = id !== null && journal.pc.includes(id);
  const ringName = sheet ? "ringd" : "ring";
  const inked = id !== null && !sheet && view.has(name);
  const paper = view.url(
    id !== null && journal.whole.includes(id) ? "paperb" : "paper"
  );
  const [a, b, c, d, e, f, g, i] = journal.q[sheet ? 1 : 0];
  const matrix = [
    (a * k) / w,
    (d * k) / w,
    0,
    g / w,
    (b * k) / t,
    (e * k) / t,
    0,
    i / t,
    0,
    0,
    1,
    0,
    c * k,
    f * k,
    0,
    1,
  ].map((value) => Number(value.toFixed(7)));

  const animated =
    (animate || NO_PERSPECTIVE) && id !== null && view.has(`o${id}`);
  const [drawing, setDrawing] = useState(animated);

  useEffect(() => {
    if (!leaving) return;
    const box = NO_PERSPECTIVE ? root.current : frame.current;
    const painter = pen.current;
    if (!box || !painter) {
      onGone();
      return;
    }
    let cancelled = false;
    const from = painter.progress;
    box.append(painter.canvas);
    setDrawing(true);
    runAnimation(
      () => !cancelled,
      AGAIN_MS,
      (p) => painter.paint(from * (1 - p) ** 3)
    )
      .catch(() => undefined)
      .finally(() => {
        if (!cancelled) onGone();
      });
    return () => {
      cancelled = true;
      painter.canvas.remove();
      setDrawing(false);
    };
  }, [leaving, onGone]);

  useEffect(() => {
    if (leaving) return;
    const node = root.current;
    const box = frame.current;
    if (!node || !box || !animated || id === null) return;
    let cancelled = false;
    let painter: PagePainter | null = null;
    const quick = !animate || seen.has(id);
    setDrawing(true);
    const alive = () => !cancelled && node.isConnected;
    const showPicture = () => {
      if (cancelled) return;
      cancelled = true;
      pen.current = null;
      painter?.canvas.remove();
      setDrawing(false);
    };
    const ringImage = box.querySelector<HTMLImageElement>(".bmw-dyr");
    const draw = async () => {
      painter = await createPagePainter({
        art: view.url(name),
        order: view.url(`o${id}`),
        brush: view.has(`br${id}`) ? view.url(`br${id}`) : null,
        paper: inked ? paper : null,
        bare: sheet ? view.url(`u${id}`) : null,
        rise: sheet ? view.url("dis") : null,
        ring: ring ? view.url(ringName) : null,
        ringBox: ringImage
          ? [
              ringImage.offsetLeft,
              ringImage.offsetTop,
              ringImage.offsetWidth,
              ringImage.offsetHeight,
            ]
          : [0, 0, 0, 0],
        sheet,
        width: w,
        height: t,
      });
      if (NO_PERSPECTIVE) {
        painter = tiltedPainter(
          painter,
          journal.q[sheet ? 1 : 0],
          k,
          SCROLL_WIDTH * k,
          h
        );
      }
      if (!alive()) return;
      painter.paint(0);
      (NO_PERSPECTIVE ? node : box).append(painter.canvas);
      pen.current = painter;
      const current = painter;
      current.canvas.oncontextlost = showPicture;
      await runAnimation(alive, quick ? AGAIN_MS : FIRST_MS, (p) =>
        current.paint(quick ? 1 - (1 - p) ** 3 : p)
      );
      seen.add(id);
    };
    const observer = new IntersectionObserver(
      (entries) => {
        if (!entries.some((entry) => entry.isIntersecting)) return;
        observer.disconnect();
        draw().catch(showPicture);
      },
      { threshold: DRAW_VISIBILITY_THRESHOLD }
    );
    observer.observe(node);
    return () => {
      cancelled = true;
      observer.disconnect();
      painter?.canvas.remove();
      setDrawing(false);
    };
  }, [
    animate,
    animated,
    id,
    leaving,
    name,
    inked,
    paper,
    ring,
    ringName,
    sheet,
    seen,
    view,
    journal.q,
    k,
    h,
    w,
    t,
  ]);

  return (
    <div
      ref={root}
      className={cn("bmw-dy", { "bmw-dr": drawing })}
      style={{ left: x, top: y, width: SCROLL_WIDTH * k, height: h }}
    >
      {view.has("dyb") && (
        <img
          className="bmw-dyb"
          src={view.url("dyb")}
          alt=""
          draggable={false}
        />
      )}
      <div
        ref={frame}
        style={{
          width: w,
          height: t,
          transform: `matrix3d(${matrix})`,
          background: inked ? `url("${paper}") 0 0 / 100% 100%` : undefined,
        }}
      >
        {view.has(name) && (
          <img
            className={cn("bmw-dyi", { "bmw-ink": inked })}
            src={view.url(name)}
            alt=""
            draggable={false}
          />
        )}
        {ring && (
          <img
            className="bmw-dyr"
            src={view.url(ringName)}
            alt=""
            style={{
              left: sealPercent(ring[0]),
              top: sealPercent(ring[1]),
              width: sealPercent(ring[2] - ring[0]),
              height: sealPercent(ring[3] - ring[1]),
            }}
          />
        )}
      </div>
    </div>
  );
}

export function JournalPage({
  id,
  animate = true,
  ...props
}: Readonly<PageProps & { seen: Set<number>; animate?: boolean }>) {
  const [shown, setShown] = useState(id);
  const onGone = useCallback(() => setShown(id), [id]);
  return (
    <PageImage
      key={shown ?? "none"}
      id={shown}
      animate={animate}
      leaving={shown !== id}
      onGone={onGone}
      {...props}
    />
  );
}
