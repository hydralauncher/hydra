import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent,
} from "react";
import cn from "classnames";
import { useSettledSheets } from "./persona-5-royal-atlas";
import { readSlots, type SaveSlot } from "./persona-5-royal-data";
import { GameCard, monthDay, useGame } from "./persona-5-royal-game";
import {
  drawGlyphs,
  glyphsWidth,
  inkRatio,
  readGlyphs,
} from "./persona-5-royal-ink";
import { cardWidth } from "./persona-5-royal-layout";
import { Banner, Sprite, vars } from "./persona-5-royal-parts";
import {
  drawPages,
  pageUnder,
  SAVE_SLOTS,
  SAVES_RED,
  SAVES_WHITE,
  STAGE_W,
  type PagesView,
} from "./persona-5-royal-saves-canvas";
import { Track } from "./persona-5-royal-track";
import { persona5RoyalWidget } from "./persona-5-royal-widget";

const STAGE_H = { desk: 1080, phone: 1180 };
const TOP_PX = -7;
const NATIVE_H = 348;
const SCALE = { desk: 0.36875, phone: 0.3 };
const EXTRA_LEFT = 0.35;
const TURN_MS = 240;
const TURN_PAGE_MS = 40;
const TURN_PAGES = 5;
const LAST_SLOT = SAVE_SLOTS - 1;
const QUESTION = { x: 713, y: 137, h: 44 };
const FONT_SETS = ["g"];
const ART_SCALE = 0.42;
const HALF_STAGE = 0.5;

interface TurningPage {
  from: number;
  to: number;
  start: number;
  duration: number;
}

const easeOut = (share: number) => 1 - (1 - share) ** 3;

function Question({ text }: Readonly<{ text: string }>) {
  const ref = useRef<HTMLCanvasElement>(null);
  const game = useGame();
  const settled = useSettledSheets();
  const { h } = QUESTION;
  const glyphs = readGlyphs(game, text, h, FONT_SETS);
  const width = glyphsWidth(glyphs) + 4;
  useLayoutEffect(() => {
    const canvas = ref.current;
    const context = canvas?.getContext("2d");
    if (!canvas || !context) return;
    const ratio = inkRatio(game.scale * HALF_STAGE);
    canvas.width = Math.ceil(width * ratio);
    canvas.height = Math.ceil(h * ratio);
    context.scale(ratio, ratio);
    drawGlyphs(context, game, glyphs, { x: 2, top: 0, h, color: "#ffffff" });
  }, [game, glyphs, h, width, settled]);
  return (
    <canvas
      ref={ref}
      className="p5r-saves__question"
      style={{ left: QUESTION.x, top: QUESTION.y - h / 2, width, height: h }}
      aria-hidden="true"
    />
  );
}

function Logo() {
  const { sprite, isTranslated } = useGame();
  const parts = [
    { id: "sL:w", x: 375, y: 142, color: SAVES_WHITE },
    {
      id: "sL:r",
      x: isTranslated ? 375 : 323,
      y: isTranslated ? 142 : 138,
      color: SAVES_RED,
    },
  ];
  return (
    <div className="p5r-saves__logo">
      {parts.map(({ id, x, y, color }) => {
        const rect = sprite(id);
        if (!rect) return null;
        const w = (rect[3] / ART_SCALE) * HALF_STAGE;
        const h = (rect[4] / ART_SCALE) * HALF_STAGE;
        return (
          <Sprite
            key={id}
            id={id}
            w={w}
            h={h}
            tint={color}
            className="p5r-saves__part"
            style={{ left: x - w / 2, top: y - h / 2 }}
          />
        );
      })}
    </div>
  );
}

function SavesCard({ slots }: Readonly<{ slots: readonly SaveSlot[] }>) {
  const game = useGame();
  const { box, scale: fitScale, names, table, say, name } = game;
  const settled = useSettledSheets();
  const isEmpty = slots.length === 0;
  const isPhone = cardWidth(box.w) === "narrow";
  const kind = isPhone ? "phone" : "desk";
  const scale = (SCALE[kind] * box.h) / NATIVE_H;
  const stageH = STAGE_H[kind];
  const width = Math.max(STAGE_W, box.w / scale);
  const offset = (width - STAGE_W) * EXTRA_LEFT;
  const bySlot = useMemo(
    () => new Map(slots.map((slot) => [slot.slot - 1, slot])),
    [slots]
  );
  const [selected, setSelected] = useState(() =>
    isEmpty ? 0 : Math.max(...bySlot.keys())
  );
  const [hovered, setHovered] = useState<number | null>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const positionRef = useRef(selected);
  const turnRef = useRef<TurningPage | null>(null);
  const viewRef = useRef<PagesView | null>(null);

  const draw = useCallback(() => {
    const canvas = canvasRef.current;
    const context = canvas?.getContext("2d");
    const view = viewRef.current;
    if (!canvas || !context || !view) return;
    const ratio = canvas.height / stageH;
    context.setTransform(1, 0, 0, 1, 0, 0);
    context.clearRect(0, 0, canvas.width, canvas.height);
    context.setTransform(ratio, 0, 0, ratio, view.offset * ratio, 0);
    context.imageSmoothingQuality = "high";
    drawPages(context, { ...view, position: positionRef.current });
  }, [stageH]);

  useLayoutEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ratio = inkRatio(scale * fitScale);
    canvas.width = Math.round(width * ratio);
    canvas.height = Math.round(stageH * ratio);
  }, [width, stageH, scale, fitScale]);

  useLayoutEffect(() => {
    viewRef.current = {
      game,
      slots: bySlot,
      position: positionRef.current,
      hovered,
      width,
      offset,
      isPhone,
    };
    draw();
  }, [game, bySlot, hovered, width, offset, isPhone, settled, scale, draw]);

  useEffect(() => {
    if (positionRef.current === selected) return;
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      positionRef.current = selected;
      draw();
      return;
    }
    const from = positionRef.current;
    const pages = Math.min(TURN_PAGES, Math.abs(selected - from));
    turnRef.current = {
      from,
      to: selected,
      start: performance.now(),
      duration: TURN_MS + pages * TURN_PAGE_MS,
    };
    let frame = 0;
    const step = (now: number) => {
      const turn = turnRef.current;
      if (!turn) return;
      const share = Math.min(1, Math.max(0, now - turn.start) / turn.duration);
      positionRef.current = turn.from + (turn.to - turn.from) * easeOut(share);
      if (share < 1) frame = requestAnimationFrame(step);
      else positionRef.current = turn.to;
      draw();
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [selected, draw]);

  const turnTo = (index: number) =>
    setSelected(Math.max(0, Math.min(LAST_SLOT, index)));

  const pageOf = ({ clientX, clientY }: PointerEvent | React.MouseEvent) => {
    const canvas = canvasRef.current;
    const context = canvas?.getContext("2d");
    const view = viewRef.current;
    if (!canvas || !context || !view) return null;
    const rect = canvas.getBoundingClientRect();
    return pageUnder(
      context,
      { ...view, position: positionRef.current },
      ((clientX - rect.left) / rect.width) * width - offset,
      ((clientY - rect.top) / rect.height) * stageH
    );
  };

  const onKeyDown = (event: KeyboardEvent) => {
    const moves: Record<string, number> = {
      ArrowDown: selected + 1,
      ArrowRight: selected + 1,
      ArrowUp: selected - 1,
      ArrowLeft: selected - 1,
      Home: 0,
      End: LAST_SLOT,
    };
    if (!(event.key in moves)) return;
    event.preventDefault();
    turnTo(moves[event.key]);
  };

  const { savesBack, savesFront } = names.shapes;
  const slot = bySlot.get(selected);
  const slotText = [
    say("slot", { slot: selected + 1 }),
    slot?.date && monthDay(slot.date),
    slot && name(slot.location),
    slot && say("level_short", { level: slot.level }),
  ];
  return (
    <div className={cn("p5r-saves", { "p5r-saves--empty": isEmpty })}>
      <div
        className="p5r-saves__stage"
        style={{
          top: TOP_PX,
          width,
          height: stageH,
          transform: `scale(${scale})`,
        }}
      >
        <svg
          className="p5r-saves__back"
          viewBox={`0 0 ${STAGE_W} ${STAGE_H.desk}`}
          preserveAspectRatio="none"
          aria-hidden="true"
        >
          {savesBack.map(([fill, path]) => (
            <path key={path} fill={fill} d={path} />
          ))}
        </svg>
        <canvas
          ref={canvasRef}
          className="p5r-saves__pages"
          style={{ width, height: stageH }}
          tabIndex={isEmpty ? undefined : 0}
          role={isEmpty ? undefined : "slider"}
          aria-hidden={isEmpty}
          aria-orientation="vertical"
          aria-label={say("saves")}
          aria-valuemin={1}
          aria-valuemax={SAVE_SLOTS}
          aria-valuenow={selected + 1}
          aria-valuetext={slotText.filter(Boolean).join(", ")}
          onKeyDown={onKeyDown}
          onPointerMove={(event) => {
            const page = isEmpty ? null : pageOf(event);
            setHovered(page === selected ? null : page);
          }}
          onPointerLeave={() => setHovered(null)}
          onClick={(event) => {
            const page = isEmpty ? null : pageOf(event);
            if (page === null) return;
            setHovered(null);
            turnTo(page);
          }}
        />
        <div className="p5r-saves__desk" style={{ left: offset }}>
          <svg
            className="p5r-saves__front"
            viewBox={`0 0 ${STAGE_W} ${STAGE_H.desk}`}
            aria-hidden="true"
          >
            {savesFront.map(([fill, path]) => (
              <path key={path} fill={fill} d={path} />
            ))}
          </svg>
          <i
            className="p5r-saves__thumb"
            style={vars({ "--at": selected / LAST_SLOT })}
          />
          <Logo />
          {!isPhone && <Question text={table.reread} />}
          {!isEmpty && (
            <>
              <Track
                className="p5r-saves__track"
                onMove={(share) => turnTo(Math.round(share * LAST_SLOT))}
              />
              {[-1, 1].map((by) => (
                <button
                  key={by}
                  type="button"
                  className={cn("p5r-saves__turn", {
                    "is-up": by < 0,
                    "is-down": by > 0,
                  })}
                  aria-label={say(by < 0 ? "previous_slot" : "next_slot")}
                  disabled={by < 0 ? selected === 0 : selected === LAST_SLOT}
                  onClick={() => turnTo(selected + by)}
                />
              ))}
            </>
          )}
        </div>
      </div>
      {isEmpty && <Banner>{say("no_saves")}</Banner>}
    </div>
  );
}

export const Persona5RoyalSavesWidget = persona5RoyalWidget({
  type: "g_persona_5_royal_saves",
  needsNames: true,
  hasControls: true,
  read: (data, names) =>
    readSlots(data.slots, names).filter(
      ({ slot }) => slot >= 1 && slot <= SAVE_SLOTS
    ),
  summary: (slots, { t }) =>
    slots.length
      ? t("widget_persona_5_royal_saves_summary", {
          count: slots.length,
          all: SAVE_SLOTS,
        })
      : t("widget_persona_5_royal_no_saves"),
  render: (slots, view) => (
    <GameCard view={view} className="p5r--saves">
      <SavesCard slots={slots} />
    </GameCard>
  ),
});
