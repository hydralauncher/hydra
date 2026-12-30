import { useEffect, useRef, useState } from "react";
import cn from "classnames";
import { useBmw } from "./bmw-view";
import type { BmwJournal } from "./bmw-types";
import {
  createPagePainter,
  runAnimation,
  type PagePainter,
} from "./bmw-page-paint";

const DRAW_VISIBILITY_THRESHOLD = 0.4;
const FIRST_MS = 4000;
const AGAIN_MS = 150;
const SCROLL_HEIGHT = 540;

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
}: Readonly<PageProps & { seen: Set<number>; animate: boolean }>) {
  const view = useBmw();
  const root = useRef<HTMLDivElement>(null);
  const frame = useRef<HTMLDivElement>(null);
  const [drawing, setDrawing] = useState(false);

  const k = h / SCROLL_HEIGHT;
  const w = Math.round(290 * k);
  const t = Math.round(466 * k);
  const name = id === null ? "" : `j${id}`;
  const ring = id === null ? undefined : journal.ring[id];
  const sheet = id !== null && journal.pc.includes(id);
  const inked = id !== null && !journal.whole.includes(id) && view.has(name);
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

  const animated = animate && id !== null && view.has(`o${id}`);

  useEffect(() => {
    const node = root.current;
    const box = frame.current;
    if (!node || !box || !animated || id === null) return;
    let cancelled = false;
    let painter: PagePainter | null = null;
    const returning = seen.has(id);
    setDrawing(true);
    const alive = () => !cancelled && node.isConnected;
    const ringImage = box.querySelector<HTMLImageElement>(".bmw-dyr");
    const draw = async () => {
      painter = await createPagePainter({
        art: view.url(name),
        order: view.url(`o${id}`),
        paper: inked ? paper : null,
        bare: sheet ? view.url(`u${id}`) : null,
        rise: sheet ? view.url("dis") : null,
        ring: ring ? view.url(sheet ? "ringd" : "ring") : null,
        ringBox: ringImage
          ? [
              ringImage.offsetLeft,
              ringImage.offsetTop,
              ringImage.offsetWidth,
              ringImage.offsetHeight,
            ]
          : [0, 0, 0, 0],
        sheet,
        width: box.offsetWidth,
        height: box.offsetHeight,
      });
      if (!alive()) return;
      painter.paint(0);
      box.append(painter.canvas);
      const current = painter;
      await runAnimation(alive, returning ? AGAIN_MS : FIRST_MS, (p) =>
        current.paint(returning ? 1 - (1 - p) ** 3 : p)
      );
      seen.add(id);
    };
    const observer = new IntersectionObserver(
      (entries) => {
        if (!entries.some((entry) => entry.isIntersecting)) return;
        observer.disconnect();
        draw()
          .catch(() => undefined)
          .finally(() => {
            painter?.canvas.remove();
            if (!cancelled) setDrawing(false);
          });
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
  }, [animated, id, name, inked, paper, ring, sheet, seen, view]);

  return (
    <div
      ref={root}
      className={cn("bmw-dy", { "bmw-dr": drawing })}
      style={{ left: x, top: y, width: 501.5 * k, height: h }}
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
            src={view.url(sheet ? "ringd" : "ring")}
            alt=""
            style={{
              left: `${ring[0] / 10.24}%`,
              top: `${ring[1] / 10.24}%`,
              width: `${(ring[2] - ring[0]) / 10.24}%`,
              height: `${(ring[3] - ring[1]) / 10.24}%`,
            }}
          />
        )}
      </div>
    </div>
  );
}

export function JournalPage({
  seen,
  animate = true,
  ...props
}: Readonly<PageProps & { seen: Set<number>; animate?: boolean }>) {
  return (
    <PageImage
      key={props.id ?? "none"}
      seen={seen}
      animate={animate}
      {...props}
    />
  );
}
