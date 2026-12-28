import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  contentLeft,
  SCENE_HEIGHT,
  useScene,
  type SceneProps,
} from "./use-scene";

const CELL = 6;
const CARD_WIDTH = 300;
const CARD_HEIGHT = 186;
const COLUMN_GAP = 324;
const COLUMNS_PER_CARD = CARD_WIDTH / CELL;
const ROWS_PER_CARD = CARD_HEIGHT / CELL;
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
const LUMA = { red: 0.2126, green: 0.7152, blue: 0.0722 };
const AWAY = { x: -999, y: -999 };

interface Card {
  image: HTMLImageElement;
  brightness: Uint8ClampedArray;
}

const readBrightness = (image: HTMLImageElement) => {
  const canvas = document.createElement("canvas");
  canvas.width = COLUMNS_PER_CARD;
  canvas.height = ROWS_PER_CARD;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  const brightness = new Uint8ClampedArray(COLUMNS_PER_CARD * ROWS_PER_CARD);
  if (!context) return brightness;
  context.drawImage(image, 0, 0, COLUMNS_PER_CARD, ROWS_PER_CARD);
  const { data } = context.getImageData(0, 0, COLUMNS_PER_CARD, ROWS_PER_CARD);
  for (let index = 0; index < brightness.length; index += 1) {
    const pixel = index * 4;
    brightness[index] =
      data[pixel] * LUMA.red +
      data[pixel + 1] * LUMA.green +
      data[pixel + 2] * LUMA.blue;
  }
  return brightness;
};

const loadCard = async (url: string): Promise<Card> => {
  const image = new Image();
  image.crossOrigin = "anonymous";
  image.src = url;
  await image.decode();
  return { image, brightness: readBrightness(image) };
};

export function DotsScene({
  isActive,
  width,
  urls,
}: Readonly<SceneProps & { urls: readonly string[] }>) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const pointerRef = useRef(AWAY);
  const [cards, setCards] = useState<readonly Card[]>([]);
  const density = width > WIDE_SCREEN ? WIDE_SCREEN_DENSITY : DENSITY;

  useEffect(() => {
    let isCancelled = false;
    Promise.allSettled(urls.map(loadCard))
      .then((results) => {
        if (isCancelled) return;
        setCards(
          results.flatMap((result) =>
            result.status === "fulfilled" ? [result.value] : []
          )
        );
      })
      .catch(() => undefined);
    return () => {
      isCancelled = true;
    };
  }, [urls]);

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
    const placed: { x: number; y: number; card: Card }[] = [];
    if (cards.length === 0) return { slots: placed, order: placed };
    let next = 0;
    let column = 0;
    for (
      let x = contentLeft(width) + FIRST_CARD_LEFT;
      x < width;
      x += COLUMN_GAP
    ) {
      for (const y of COLUMN_TOPS[column % COLUMN_TOPS.length]) {
        placed.push({ x, y, card: cards[next % cards.length] });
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
      context.fillStyle = DOT_COLOR;
      context.beginPath();
      for (const { x: cardX, y: cardY, card } of slots) {
        for (let row = 0; row < ROWS_PER_CARD; row += 1) {
          const y = cardY + row * CELL + CELL / 2;
          if (y < -CELL || y > SCENE_HEIGHT + CELL) continue;
          for (let column = 0; column < COLUMNS_PER_CARD; column += 1) {
            const x = cardX + column * CELL + CELL / 2;
            if (x > width + CELL) break;
            const light =
              card.brightness[row * COLUMNS_PER_CARD + column] / 255;
            const wave =
              WAVE.base +
              WAVE.swing *
                Math.sin(x * WAVE.x + y * WAVE.y - seconds * WAVE.speed);
            let value =
              (light ** LIGHT.gamma * LIGHT.gain + LIGHT.floor) *
              Math.min(1, (x - left) / FADE_WIDTH) *
              wave;
            const distance = Math.hypot(x - pointer.x, y - pointer.y);
            if (distance < POINTER_RADIUS) {
              value += (1 - distance / POINTER_RADIUS) * POINTER_BOOST;
            }
            const radius = Math.min(1, value * DOT_GAIN) * CELL * DOT_FILL;
            if (radius < MIN_DOT_RADIUS) continue;
            context.moveTo(x + radius, y);
            context.arc(x, y, radius, 0, Math.PI * 2);
          }
        }
      }
      context.fill();

      const reveal = (slot: (typeof order)[number], amount: number) => {
        if (amount <= 0) return;
        context.save();
        context.beginPath();
        if (amount >= 1) {
          context.rect(slot.x, slot.y, CARD_WIDTH, CARD_HEIGHT);
        } else {
          const reach = Math.hypot(CARD_WIDTH, CARD_HEIGHT) * REVEAL_REACH;
          for (let y = CELL / 2; y < CARD_HEIGHT + CELL; y += CELL) {
            for (let x = CELL / 2; x < CARD_WIDTH + CELL; x += CELL) {
              const away =
                Math.hypot(x - CARD_WIDTH / 2, y - CARD_HEIGHT / 2) / reach;
              const share = Math.min(
                1,
                Math.max(0, (amount * REVEAL_SPREAD - away) / REVEAL_EDGE)
              );
              if (share < MIN_REVEAL_SHARE) continue;
              const radius = share * CELL * REVEAL_FILL;
              context.moveTo(slot.x + x + radius, slot.y + y);
              context.arc(slot.x + x, slot.y + y, radius, 0, Math.PI * 2);
            }
          }
        }
        context.clip();
        context.clearRect(slot.x, slot.y, CARD_WIDTH, CARD_HEIGHT);
        context.drawImage(
          slot.card.image,
          slot.x,
          slot.y,
          CARD_WIDTH,
          CARD_HEIGHT
        );
        context.restore();
      };

      const turn = Math.floor(seconds / REVEAL_PERIOD_S);
      const elapsed = seconds - turn * REVEAL_PERIOD_S;
      if (turn > 0 && order.length > 1 && elapsed < HIDE_S) {
        reveal(order[(turn - 1) % order.length], 1 - elapsed / HIDE_S);
      }
      reveal(
        order[turn % order.length],
        turn > 0 && order.length > 1 ? (elapsed - REVEAL_DELAY_S) / REVEAL_S : 1
      );
    },
    [density, order, slots, width]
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
