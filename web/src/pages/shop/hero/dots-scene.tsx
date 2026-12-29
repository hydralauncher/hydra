import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useShop } from "../shop-context";
import {
  CARD_HEIGHT,
  CARD_WIDTH,
  CELL,
  COLUMNS_PER_CARD,
  loadDotsCards,
  releaseDotsCards,
  ROWS_PER_CARD,
  type DotsCard,
} from "./dots-card";
import {
  contentLeft,
  SCENE_HEIGHT,
  useScene,
  type SceneProps,
} from "./use-scene";

const MAX_ITEMS = 9;
const CARDS_PER_COLUMN = 3;
const LIVE_PERIOD_S = 0.1;
const COLUMN_GAP = 324;
const COLUMN_TOPS = [
  [14, 216, 418],
  [-142, 60, 262],
  [-88, 114, 316],
] as const;
const REVEAL_PERIOD_S = 2.75;
const REVEAL_DELAY_S = 0.2;
const REVEAL_S = 1.3;
const HIDE_S = 1.1;
const POINTER_RADIUS = 110;
const POINTER_BOOST = 0.34;
const DOT_COLOR = "#e9ebf2";
const FIRST_CARD_LEFT = 398;
const FADE_LEFT = 368;
const FADE_WIDTH = 260;
const WIDE_SCREEN = 1700;
const DENSITY = 2;
const WIDE_SCREEN_DENSITY = 1.5;
const WAVE = { base: 0.82, swing: 0.18, x: 0.011, y: 0.016, speed: 0.9 };
const LIGHT = { gamma: 0.78, gain: 0.92, floor: 0.09 };
const DOT_GAIN = 0.86;
const DOT_FILL = 0.49;
const MIN_DOT_RADIUS = 0.2;
const REVEAL_REACH = 0.62;
const REVEAL_SPREAD = 1.6;
const REVEAL_EDGE = 0.6;
const REVEAL_FILL = 0.74;
const MIN_REVEAL_SHARE = 0.02;
const AWAY = { x: -999, y: -999 };

interface Slot {
  x: number;
  y: number;
  card: DotsCard;
}

interface DotsView {
  left: number;
  width: number;
  seconds: number;
  pointer: typeof AWAY;
}

const dotRadius = (
  x: number,
  y: number,
  brightness: number,
  { left, seconds, pointer }: DotsView
) => {
  const wave =
    WAVE.base +
    WAVE.swing * Math.sin(x * WAVE.x + y * WAVE.y - seconds * WAVE.speed);
  const light = (brightness / 255) ** LIGHT.gamma * LIGHT.gain + LIGHT.floor;
  const near = 1 - Math.hypot(x - pointer.x, y - pointer.y) / POINTER_RADIUS;
  const value =
    light * Math.min(1, (x - left) / FADE_WIDTH) * wave +
    Math.max(0, near) * POINTER_BOOST;
  return Math.min(1, value * DOT_GAIN) * CELL * DOT_FILL;
};

const traceDot = (
  context: CanvasRenderingContext2D,
  x: number,
  y: number,
  radius: number
) => {
  context.moveTo(x + radius, y);
  context.arc(x, y, radius, 0, Math.PI * 2);
};

const traceDots = (
  context: CanvasRenderingContext2D,
  slot: Slot,
  view: DotsView
) => {
  for (let row = 0; row < ROWS_PER_CARD; row += 1) {
    const y = slot.y + row * CELL + CELL / 2;
    if (y < -CELL || y > SCENE_HEIGHT + CELL) continue;
    for (let column = 0; column < COLUMNS_PER_CARD; column += 1) {
      const x = slot.x + column * CELL + CELL / 2;
      if (x > view.width + CELL) break;
      const brightness = slot.card.brightness[row * COLUMNS_PER_CARD + column];
      const radius = dotRadius(x, y, brightness, view);
      if (radius >= MIN_DOT_RADIUS) traceDot(context, x, y, radius);
    }
  }
};

const traceReveal = (
  context: CanvasRenderingContext2D,
  slot: Slot,
  amount: number
) => {
  const reach = Math.hypot(CARD_WIDTH, CARD_HEIGHT) * REVEAL_REACH;
  for (let y = CELL / 2; y < CARD_HEIGHT + CELL; y += CELL) {
    for (let x = CELL / 2; x < CARD_WIDTH + CELL; x += CELL) {
      const away = Math.hypot(x - CARD_WIDTH / 2, y - CARD_HEIGHT / 2) / reach;
      const share = Math.min(
        1,
        Math.max(0, (amount * REVEAL_SPREAD - away) / REVEAL_EDGE)
      );
      if (share < MIN_REVEAL_SHARE) continue;
      traceDot(context, slot.x + x, slot.y + y, share * CELL * REVEAL_FILL);
    }
  }
};

const revealCard = (
  context: CanvasRenderingContext2D,
  slot: Slot,
  amount: number
) => {
  if (amount <= 0) return;
  context.save();
  context.beginPath();
  if (amount >= 1) context.rect(slot.x, slot.y, CARD_WIDTH, CARD_HEIGHT);
  else traceReveal(context, slot, amount);
  context.clip();
  context.clearRect(slot.x, slot.y, CARD_WIDTH, CARD_HEIGHT);
  context.translate(slot.x, slot.y);
  slot.card.paint(context);
  context.restore();
};

export function DotsScene({ isActive, width, items }: Readonly<SceneProps>) {
  const { profile } = useShop();
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const pointerRef = useRef(AWAY);
  const liveReadRef = useRef(0);
  const [cards, setCards] = useState<readonly DotsCard[]>([]);
  const density = width > WIDE_SCREEN ? WIDE_SCREEN_DENSITY : DENSITY;
  const avatarUrl = profile.profileImageUrl;

  useEffect(() => {
    let isCancelled = false;
    let loaded: readonly DotsCard[] = [];
    loadDotsCards(items.slice(0, MAX_ITEMS), avatarUrl)
      .then((next) => {
        if (isCancelled) {
          releaseDotsCards(next);
          return;
        }
        loaded = next;
        setCards(next);
      })
      .catch(() => undefined);
    return () => {
      isCancelled = true;
      releaseDotsCards(loaded);
    };
  }, [avatarUrl, items]);

  useEffect(() => {
    for (const { video } of cards) {
      if (isActive) video?.play().catch(() => undefined);
      else video?.pause();
    }
  }, [cards, isActive]);

  useEffect(() => {
    const hero = canvasRef.current?.closest("section");
    if (!hero) return undefined;
    const move = (event: PointerEvent) => {
      const box = hero.getBoundingClientRect();
      pointerRef.current = {
        x: event.clientX - box.left,
        y: event.clientY - box.top,
      };
    };
    const leave = () => {
      pointerRef.current = AWAY;
    };
    hero.addEventListener("pointermove", move);
    hero.addEventListener("pointerleave", leave);
    return () => {
      hero.removeEventListener("pointermove", move);
      hero.removeEventListener("pointerleave", leave);
    };
  }, []);

  const { slots, order } = useMemo(() => {
    const placed: Slot[] = [];
    if (cards.length === 0) return { slots: placed, order: placed };
    const shift =
      CARDS_PER_COLUMN % cards.length === 0 ? Math.floor(cards.length / 2) : 0;
    let next = 0;
    let column = 0;
    for (
      let x = contentLeft(width) + FIRST_CARD_LEFT;
      x < width;
      x += COLUMN_GAP
    ) {
      for (const y of COLUMN_TOPS[column % COLUMN_TOPS.length]) {
        placed.push({
          x,
          y,
          card: cards[(next + column * shift) % cards.length],
        });
        next += 1;
      }
      column += 1;
    }
    const inView = placed.filter(
      ({ y }) => y >= 0 && y + CARD_HEIGHT <= SCENE_HEIGHT
    );
    const whole = inView.filter(({ x }) => x + CARD_WIDTH <= width);
    return {
      slots: placed,
      order: (whole.length ? whole : inView).sort(
        (a, b) => b.y - a.y || b.x - a.x
      ),
    };
  }, [cards, width]);

  const draw = useCallback(
    (seconds: number) => {
      const context = canvasRef.current?.getContext("2d");
      if (!context) return;
      context.setTransform(density, 0, 0, density, 0, 0);
      context.clearRect(0, 0, width, SCENE_HEIGHT);
      if (order.length === 0) return;

      const left = contentLeft(width) + FADE_LEFT;
      const pointer = pointerRef.current;
      if (Math.abs(seconds - liveReadRef.current) > LIVE_PERIOD_S) {
        liveReadRef.current = seconds;
        for (const card of cards) if (card.video) card.readBrightness();
      }
      context.fillStyle = DOT_COLOR;
      context.beginPath();
      for (const slot of slots) {
        traceDots(context, slot, { left, width, seconds, pointer });
      }
      context.fill();

      const turn = Math.floor(seconds / REVEAL_PERIOD_S);
      const elapsed = seconds - turn * REVEAL_PERIOD_S;
      if (turn > 0 && order.length > 1 && elapsed < HIDE_S) {
        revealCard(
          context,
          order[(turn - 1) % order.length],
          1 - elapsed / HIDE_S
        );
      }
      revealCard(
        context,
        order[turn % order.length],
        turn > 0 && order.length > 1 ? (elapsed - REVEAL_DELAY_S) / REVEAL_S : 1
      );
    },
    [cards, density, order, slots, width]
  );
  useScene(isActive, draw);

  return (
    <canvas
      ref={canvasRef}
      className="shop-scene"
      width={Math.round(width * density)}
      height={SCENE_HEIGHT * density}
      style={{ width, height: SCENE_HEIGHT }}
    />
  );
}
