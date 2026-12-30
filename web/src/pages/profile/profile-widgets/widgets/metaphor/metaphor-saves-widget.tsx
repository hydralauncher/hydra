import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type MouseEvent,
  type WheelEvent,
} from "react";
import cn from "classnames";
import { mapRecords, type Raw } from "../slot-game/raw-read";
import { amount, readText } from "./metaphor-data";
import { dragBar } from "./metaphor-drag";
import { EmptyPlate } from "./metaphor-parts";
import {
  cursorFrameAt,
  drawSaves,
  rowAt,
  savesLayout,
  slotLabel,
  TRAIL_MS,
  type SaveSlot,
  type SavesImages,
} from "./metaphor-saves-canvas";
import type { MetaphorView } from "./metaphor-view";
import { WIDE_WIDTH } from "./metaphor-view";
import { metaphorWidget } from "./metaphor-widget";

const MIN_SLOTS = 21;
const PAGE = 3;
const SCROLL_MAX_MS = 260;
const SCROLL_BASE_MS = 150;
const SCROLL_PER_ROW_MS = 22;
const PAGER_RIGHT = 37;
const PAGER_LEFT: Record<number, number> = { [-1]: 74, [1]: 38 };

const readSaves = (data: Raw) => {
  return {
    current: typeof data.current === "number" ? data.current : -1,
    slots: mapRecords(data.slots, (item): SaveSlot | null => ({
      slot: amount(item, "slot"),
      name: readText(item, "name"),
      level: amount(item, "level"),
      location: readText(item, "location"),
      difficulty: readText(item, "difficulty"),
      timeOfDay: readText(item, "timeOfDay"),
      playTimeSeconds: amount(item, "playTimeSeconds"),
      month: amount(item, "month"),
      day: amount(item, "day"),
      weekday: readText(item, "weekday"),
    })),
  };
};

type Saves = ReturnType<typeof readSaves>;

interface Motion {
  selected: number;
  since: number;
  from: number;
  to: number;
  scroll: number;
  started: number;
  duration: number;
  trail: { index: number; at: number }[];
}

function loadImage(url: string | undefined, onLoad: () => void) {
  const image = new Image();
  image.onload = onLoad;
  if (url) image.src = url;
  return image;
}

function SaveList({
  view,
  saves,
}: Readonly<{ view: MetaphorView; saves: Saves }>) {
  const narrow = view.variant === "narrow";
  const layout = savesLayout(narrow, view.box.w, view.box.h);
  const slots = new Map(saves.slots.map((save) => [save.slot, save]));
  const count = Math.max(MIN_SLOTS, ...saves.slots.map((s) => s.slot + 1));
  const maxScroll = count - layout.visible;
  const start = Math.max(0, saves.current);
  const clamp = (value: number) => Math.max(0, Math.min(maxScroll, value));

  const [focused, setFocused] = useState(start);
  const [scrolled, setScrolled] = useState(() => clamp(start - 2));
  const canvas = useRef<HTMLCanvasElement>(null);
  const images = useRef<SavesImages | null>(null);
  const frameRequest = useRef(0);
  const motion = useRef<Motion>({
    selected: -1,
    since: 0,
    from: clamp(start - 2),
    to: clamp(start - 2),
    scroll: clamp(start - 2),
    started: 0,
    duration: 1,
    trail: [],
  });
  const paint = useRef<() => void>(() => {});

  paint.current = () => {
    frameRequest.current = 0;
    const target = canvas.current;
    const context = target?.getContext("2d");
    const loaded = images.current;
    if (!target || !context || !loaded) return;
    const state = motion.current;
    const now = performance.now();
    const progress = Math.min(1, (now - state.started) / state.duration);
    state.scroll =
      state.from + (state.to - state.from) * (1 - Math.pow(1 - progress, 3));
    state.trail = state.trail.filter(
      (entry) => now - entry.at < TRAIL_MS && entry.index !== state.selected
    );
    const ratio = layout.scale * Math.min(2, window.devicePixelRatio || 1);
    const width = Math.round(layout.width * ratio);
    const height = Math.round(layout.height * ratio);
    if (target.width !== width || target.height !== height) {
      target.width = width;
      target.height = height;
    }
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    drawSaves(context, view, layout, loaded, {
      slots,
      count,
      selected: state.selected,
      scroll: state.scroll,
      cursorFrame: cursorFrameAt(view, now - state.since),
      trail: state.trail.map(({ index, at }) => ({ index, age: now - at })),
    });
    const moving = progress < 1 || state.trail.length > 0;
    if (moving || state.selected >= 0) schedule();
  };

  const schedule = useCallback(() => {
    frameRequest.current ||= window.requestAnimationFrame(() =>
      paint.current()
    );
  }, []);

  const atlasUrl = view.art.src("sv");
  const cursorUrl = view.art.src("c");
  useEffect(() => {
    images.current = {
      atlas: loadImage(atlasUrl, schedule),
      cursor: loadImage(cursorUrl, schedule),
      tints: new Map(),
    };
    void document.fonts?.ready.then(schedule);
    schedule();
    return () => {
      window.cancelAnimationFrame(frameRequest.current);
      frameRequest.current = 0;
    };
  }, [atlasUrl, cursorUrl, schedule]);

  useLayoutEffect(() => {
    schedule();
  });

  const move = (selected: number, scroll: number) => {
    const state = motion.current;
    const now = performance.now();
    if (state.selected !== selected) {
      if (state.selected >= 0) {
        state.trail.push({ index: state.selected, at: now });
      }
      state.selected = selected;
      state.since = now;
    }
    if (state.to !== scroll) {
      state.from = state.scroll;
      state.to = scroll;
      state.started = now;
      state.duration = Math.min(
        SCROLL_MAX_MS,
        SCROLL_BASE_MS + Math.abs(scroll - state.scroll) * SCROLL_PER_ROW_MS
      );
    }
    setScrolled(scroll);
    schedule();
  };

  const scrollTo = (to: number) => {
    const next = clamp(to);
    if (next !== motion.current.to) move(-1, next);
  };

  const go = (to: number) => {
    const index = Math.max(0, Math.min(count - 1, to));
    let scroll = motion.current.to;
    if (index - scroll > layout.visible - 1) {
      scroll = index - layout.visible + 1;
    }
    if (index - scroll < 1) scroll = index - 1;
    setFocused(index);
    move(index, clamp(scroll));
  };

  const hit = (event: MouseEvent<HTMLDivElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    const index = rowAt(
      layout,
      ((event.clientX - rect.left) / rect.width) * layout.width,
      ((event.clientY - rect.top) / rect.height) * layout.height,
      motion.current.scroll
    );
    return index < count ? index : -1;
  };

  const point = (event: MouseEvent<HTMLDivElement>) => {
    if (view.isEditing || (event.target as Element).closest(".mf-tr8")) return;
    const index = hit(event);
    if (index === motion.current.selected) return;
    if (index >= 0) setFocused(index);
    move(index, motion.current.to);
  };

  const onKey = (event: KeyboardEvent) => {
    const from =
      motion.current.selected < 0 ? focused : motion.current.selected;
    const moves: Record<string, number> = {
      ArrowDown: motion.current.selected < 0 ? from : from + 1,
      ArrowUp: motion.current.selected < 0 ? from : from - 1,
      Home: 0,
      End: count - 1,
    };
    if (!(event.key in moves)) return;
    event.preventDefault();
    go(moves[event.key]);
  };

  const onWheel = (event: WheelEvent) =>
    scrollTo(motion.current.to + Math.sign(event.deltaY));

  const empty = !saves.slots.length;
  const [titleId, titleWidth, titleHeight] =
    view.data.loadTitle[view.isPt ? "pt" : "en"];
  const title = view.art.src(titleId);
  const words = view.data.saves[view.isPt ? "pt" : "en"];

  return (
    <div
      className={cn("mf-tl mf-sv8", { "mf-narrow": narrow, "mf-e8": empty })}
      tabIndex={view.isEditing || empty ? undefined : 0}
      role={empty ? "img" : "slider"}
      aria-orientation={empty ? undefined : "vertical"}
      aria-valuemin={empty ? undefined : 1}
      aria-valuemax={empty ? undefined : count}
      aria-valuenow={empty ? undefined : focused + 1}
      aria-valuetext={
        empty ? undefined : slotLabel(view, focused, slots.get(focused))
      }
      aria-label={view.t(
        empty ? "widget_metaphor_no_saves" : "widget_metaphor_saves"
      )}
      onKeyDown={empty ? undefined : onKey}
      onPointerMove={empty ? undefined : point}
      onClick={empty ? undefined : point}
      onPointerLeave={() => move(-1, motion.current.to)}
      onWheel={empty || view.isEditing ? undefined : onWheel}
    >
      <canvas ref={canvas} className="mf-cv8" />
      <div
        className="mf-ld8"
        style={{ width: layout.width, height: layout.height }}
      >
        {title && (
          <i
            className="mf-lt8"
            style={{
              width: titleWidth,
              height: titleHeight,
              backgroundImage: `url(${JSON.stringify(title)})`,
              ...(narrow
                ? { transform: `scale(${Math.min(1, 1168 / titleWidth)})` }
                : {}),
            }}
          />
        )}
        <span className="mf-qm8">{words.q}</span>
        {!empty && !narrow && (
          <span
            className="mf-tr8"
            style={{ left: layout.width - 76 }}
            {...dragBar((part) => scrollTo(Math.round(part * maxScroll)))}
          >
            <i
              className="mf-tk8"
              style={{ top: (scrolled / Math.max(1, maxScroll)) * 315 }}
            />
          </span>
        )}
      </div>
      {empty && (
        <EmptyPlate
          view={view}
          text={view.t("widget_metaphor_no_saves")}
          width={300}
        />
      )}
      {!empty &&
        [-1, 1].map((by) => (
          <button
            key={by}
            type="button"
            tabIndex={-1}
            className={cn("mf-ab8", by < 0 ? "mf-up" : "mf-dn")}
            style={{
              left: view.box.w - (narrow ? PAGER_LEFT[by] : PAGER_RIGHT),
            }}
            aria-label={view.t(
              by < 0 ? "widget_metaphor_previous" : "widget_metaphor_next"
            )}
            onClick={(event) => {
              event.stopPropagation();
              scrollTo(motion.current.to + by * PAGE);
            }}
          />
        ))}
    </div>
  );
}

export const MetaphorSavesWidget = metaphorWidget({
  type: "g_metaphor_saves",
  variant: (_size, width) =>
    width >= WIDE_WIDTH
      ? { name: "wide", w: 708, h: 348 }
      : { name: "narrow", w: 348, h: 348 },
  read: readSaves,
  summary: (saves, view) =>
    saves.slots.length
      ? `${view.t("widget_metaphor_saves")}: ${saves.slots.length}`
      : view.t("widget_metaphor_no_saves"),
  render: (saves, view) => <SaveList view={view} saves={saves} />,
  hasControls: true,
});
