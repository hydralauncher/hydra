import {
  createContext,
  useContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import type { GameArt } from "../slot-game/game-art";
import { useGameTip } from "../slot-game/game-tip-layer";
import { pickSizeKey } from "../slot-game/size-key";
import { paintRoom, type RoomEffect, type RoomImages } from "./terraria-room";
import {
  gameLang,
  type TerrariaLang,
  type TerrariaText,
} from "./terraria-text";
import type { TerrariaWidgetType, Item } from "./terraria-types";

export const NATURAL: Record<string, [number, number]> = {
  "1x1": [276, 168],
  "2x1": [568, 168],
  "3x1": [860, 168],
  "4x1": [1152, 168],
  "1x2": [276, 352],
  "2x2": [568, 352],
  "3x2": [860, 352],
  "4x2": [1152, 352],
};
type SizeKey = keyof typeof NATURAL;

const MAX_SCALE = 1.6;
const FRAME_MS = 90;
const LIVE_VISIBLE_RATIO = 0.1;

const isSizeKey = (key: string): key is SizeKey => key in NATURAL;

interface TerrariaContextValue {
  art: GameArt;
  text: TerrariaText;
  lang: TerrariaLang;
  locale: string;
}

const TerrariaContext = createContext<TerrariaContextValue | null>(null);

export function useTerraria() {
  const value = useContext(TerrariaContext);
  if (!value) throw new Error("Terraria card outside its stage");
  const { t } = useTranslation("user_profile");
  return {
    ...value,
    own: (key: string, options?: Record<string, unknown>) =>
      t(`widget_terraria_${key}`, options ?? {}) as string,
    num: (n: number) => n.toLocaleString(value.locale),
  };
}

const CSS_ART: Record<string, string> = {
  "--tr-day": "day",
  "--tr-night": "night",
  "--tr-hell": "hell",
  "--tr-hills": "hills",
  "--tr-pines": "pines",
  "--tr-dust": "dust",
  "--tr-flame": "flame",
  "--tr-fire": "fire",
  "--tr-lava": "lava",
  "--tr-chat": "chat",
  "--tr-doll": "doll",
  "--tr-wof": "wof",
  "--tr-wof-eye": "wof_eye",
  "--tr-wof-mouth": "wof_mouth",
};

const artVars = (art: GameArt) => {
  const vars: Record<string, string> = {};
  for (const [name, id] of Object.entries(CSS_ART)) {
    const src = art.src(id);
    if (src) vars[name] = `url(${JSON.stringify(src)})`;
  }
  return vars as CSSProperties;
};

function useOnScreen(ref: React.RefObject<HTMLElement | null>) {
  const [live, setLive] = useState(false);
  useEffect(() => {
    const node = ref.current;
    if (!node) return;
    const observer = new IntersectionObserver(
      ([entry]) => setLive(entry.isIntersecting),
      { threshold: LIVE_VISIBLE_RATIO }
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, [ref]);
  return live;
}

export interface StageProps {
  type: TerrariaWidgetType;
  size: { w: number; h: number };
  box: { w: number; h: number };
  outerScale: number;
  art: GameArt;
  text: TerrariaText;
  isEditing: boolean;
  background?: "panel" | "dark";
  children: (size: SizeKey, natural: [number, number]) => ReactNode;
}

export function Stage({
  type,
  size,
  box,
  outerScale,
  art,
  text,
  isEditing,
  background = "dark",
  children,
}: Readonly<StageProps>) {
  const { i18n } = useTranslation();
  const root = useRef<HTMLDivElement>(null);
  const live = useOnScreen(root);
  const { handlers, layer } = useGameTip(root, isEditing, {
    host: "tr-host",
    tip: "tr-tip",
    layer: "tr-tip-layer",
  });
  const sizes = Object.keys(NATURAL).filter(isSizeKey);
  const key = pickSizeKey<SizeKey>(type, size, sizes, isSizeKey);
  const natural = NATURAL[key];
  const k = Math.min(
    box.w / natural[0],
    box.h / natural[1],
    MAX_SCALE / outerScale
  );
  const context = {
    art,
    text,
    lang: gameLang(text, i18n.language),
    locale: i18n.language,
  };

  return (
    <TerrariaContext.Provider value={context}>
      <div
        ref={root}
        className={cn("tr", `tr--${background}`, {
          "tr--live": live,
        })}
        lang={i18n.language}
        style={{
          width: box.w / k,
          height: box.h / k,
          transform: `scale(${k})`,
          ...artVars(art),
        }}
        {...handlers}
      >
        <div
          className="tr__in"
          style={{ width: natural[0], height: natural[1] }}
        >
          {children(key, natural)}
        </div>
      </div>
      {layer}
    </TerrariaContext.Provider>
  );
}

const loaded = new Map<string, Promise<HTMLImageElement>>();

const loadImage = (src: string) => {
  let promise = loaded.get(src);
  if (!promise) {
    promise = new Promise((resolve, reject) => {
      const image = new Image();
      image.onload = () => resolve(image);
      image.onerror = () => {
        loaded.delete(src);
        reject(new Error(src));
      };
      image.src = src;
    });
    loaded.set(src, promise);
  }
  return promise;
};

export function Room({
  kind,
  arg = "",
  day = false,
  ore = false,
  className,
}: Readonly<{
  kind: string;
  arg?: string;
  day?: boolean;
  ore?: boolean;
  className?: string;
}>) {
  const { art } = useTerraria();
  const room = useRef<HTMLCanvasElement>(null);
  const light = useRef<HTMLCanvasElement>(null);
  const glow = useRef<HTMLCanvasElement>(null);
  const dayLight = useRef<HTMLCanvasElement>(null);
  const oreRef = useRef<HTMLCanvasElement>(null);
  const [effects, setEffects] = useState<RoomEffect[]>([]);
  const blocks = art.src("blocks");
  const walls = art.src("walls");
  const furniture = art.src("furniture");

  useLayoutEffect(() => {
    if (!blocks || !walls || !furniture) return;
    let cancelled = false;
    Promise.all([blocks, walls, furniture].map(loadImage))
      .then(([b, w, f]) => {
        if (cancelled || !room.current || !light.current || !glow.current) {
          return;
        }
        const images: RoomImages = { blocks: b, walls: w, furniture: f };
        setEffects(
          paintRoom(kind, arg, images, {
            room: room.current,
            light: light.current,
            glow: glow.current,
            day: dayLight.current,
            ore: oreRef.current,
          })
        );
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [kind, arg, day, ore, blocks, walls, furniture]);

  return (
    <>
      <canvas ref={room} className={cn("tr__rm", className)} aria-hidden />
      <canvas
        ref={light}
        className={cn("tr__lt", className, { "tr__lt--night": day })}
        aria-hidden
      />
      {day && (
        <canvas
          ref={dayLight}
          className={cn("tr__lt tr__lt--day", className)}
          aria-hidden
        />
      )}
      <canvas ref={glow} className={cn("tr__gw", className)} aria-hidden />
      <div className={cn("tr__fx", className)}>
        {effects.map((effect, i) => (
          <Effect key={i} effect={effect} />
        ))}
      </div>
      {ore && <canvas ref={oreRef} className="tr__ol" aria-hidden />}
    </>
  );
}

function Effect({ effect }: Readonly<{ effect: RoomEffect }>) {
  const { kind, x, y, scale, delay } = effect;
  const base = { left: x, top: y } as CSSProperties;
  if (kind === "flame") {
    return (
      <i
        className="tr__flame"
        style={
          {
            ...base,
            width: 22 * scale,
            height: 22 * scale,
            "--d": `${delay}ms`,
            "--s": `${scale}px`,
          } as CSSProperties
        }
      />
    );
  }
  if (kind === "fire") {
    return (
      <i
        className="tr__fire"
        style={
          {
            ...base,
            width: 48 * scale,
            height: 34 * scale,
            backgroundSize: `${192 * scale}px ${34 * scale}px`,
            "--w": `${-192 * scale}px`,
          } as CSSProperties
        }
      />
    );
  }
  return (
    <i
      className={cn("tr__du", { "tr__du--gold": kind === "gold" })}
      style={{ ...base, "--z": scale, "--d": `${delay}ms` } as CSSProperties}
    />
  );
}

export function Tip({
  title,
  body,
  color,
  className,
  style,
  children,
}: Readonly<{
  title: string;
  body?: string;
  color?: string;
  className?: string;
  style?: CSSProperties;
  children: ReactNode;
}>) {
  return (
    <span
      className={cn("tr-host", className)}
      style={style}
      tabIndex={0}
      role="img"
      aria-label={body ? `${title}. ${body}` : title}
    >
      {children}
      <span className="tr-tip" aria-hidden>
        <b style={{ color }}>{title}</b>
        {body && <span>{body}</span>}
      </span>
    </span>
  );
}

export function Sheet({
  id,
  x,
  y,
  w,
  h,
  scale,
  sheet,
  style,
  className,
}: Readonly<{
  id: string;
  x: number;
  y: number;
  w: number;
  h: number;
  scale: number;
  sheet?: [number, number];
  style?: CSSProperties;
  className?: string;
}>) {
  const { art } = useTerraria();
  const item = art.item(id);
  const src = art.src(id);
  if (!item || !src) return null;
  const [sw, sh] = sheet ?? [item.w, item.h];
  return (
    <span
      className={cn("tr__px", className)}
      style={{
        width: w * scale,
        height: h * scale,
        backgroundImage: `url(${JSON.stringify(src)})`,
        backgroundSize: `${sw * scale}px ${sh * scale}px`,
        backgroundPosition: `${-x * scale}px ${-y * scale}px`,
        ...style,
      }}
    />
  );
}

export function Art({
  id,
  width,
  height,
  className,
  style,
}: Readonly<{
  id: string;
  width: number;
  height: number;
  className?: string;
  style?: CSSProperties;
}>) {
  const { art } = useTerraria();
  const src = art.src(id);
  if (!src) return null;
  return (
    <img
      src={src}
      alt=""
      width={width}
      height={height}
      className={className}
      style={style}
    />
  );
}

export function ItemIcon({
  id,
  box,
  style,
}: Readonly<{ id: number; box: number; style?: CSSProperties }>) {
  const { text } = useTerraria();
  const rect = text.rect[id];
  if (!rect) {
    return (
      <span className="tr__unknown" style={{ fontSize: box * 0.5, ...style }}>
        ?
      </span>
    );
  }
  const [x, y, w, h] = rect;
  const scale = Math.min((box * 0.7) / Math.max(w, h), box / 52);
  return (
    <Sheet
      id="items"
      x={x}
      y={y}
      w={w}
      h={h}
      scale={scale}
      style={{
        position: "absolute",
        left: (box - w * scale) / 2,
        top: (box - h * scale) / 2,
        ...style,
      }}
    />
  );
}

const RARITY: Record<string, string> = {
  "-1": "#8c8c8c",
  "0": "#fff",
  "1": "#9696ff",
  "2": "#96ff96",
  "3": "#ffc896",
  "4": "#ff9696",
  "5": "#ff96ff",
  "6": "#d2a0ff",
  "7": "#96ff0a",
  "8": "#ffff0a",
  "9": "#05c8ff",
  "10": "#ff5a8c",
  "11": "#d68aff",
  "-11": "#ffaf00",
  "-12": "#ff9a5c",
  "-13": "#ff8a3c",
};

export function rarityColor(text: TerrariaText, item: Item) {
  let rare = text.rare[item.id] ?? 0;
  if (rare < -10) return RARITY[rare] ?? RARITY["0"];
  if (item.prefix) rare += text.prefixRare[item.prefix] ?? 0;
  return RARITY[Math.max(-1, Math.min(11, rare))];
}

export function itemName(lang: TerrariaLang, item: Item) {
  const name = lang.item[item.id]?.[0] ?? item.name ?? `#${item.id}`;
  if (!item.prefix) return name;
  const prefix = lang.prefix[item.prefix] ?? item.prefixName;
  if (!prefix) return name;
  return prefix.startsWith("(") ? `${name} ${prefix}` : `${prefix} ${name}`;
}

const EMPTY_ICONS: Record<string, number> = {
  head: 0,
  dye: 1,
  vacc: 2,
  vhead: 3,
  hook: 4,
  body: 6,
  cart: 7,
  vbody: 9,
  pet: 10,
  acc: 11,
  legs: 12,
  mount: 13,
  vlegs: 15,
  light: 17,
};

export function Slot({
  item,
  box,
  kind,
  empty,
  hint,
}: Readonly<{
  item: Item | null | undefined;
  box: number;
  kind: "slot" | "slot_equip" | "slot_social" | "slot_dye" | "slot_hot";
  empty?: string;
  hint?: string;
}>) {
  const { art, text, lang } = useTerraria();
  const src = art.src(kind);
  const style = {
    width: box,
    height: box,
    backgroundImage: src ? `url(${JSON.stringify(src)})` : undefined,
  };
  const key = hint !== undefined && <span className="tr__k tr__t">{hint}</span>;
  if (!item) {
    const icon = empty === undefined ? undefined : EMPTY_ICONS[empty];
    return (
      <span className="tr__sl" style={style}>
        {icon !== undefined && (
          <Sheet
            id="empties"
            x={(icon % 3) * 34}
            y={Math.floor(icon / 3) * 34}
            w={32}
            h={32}
            scale={box / 52}
            style={{
              position: "absolute",
              left: box * 0.19,
              top: box * 0.19,
              opacity: 0.35,
            }}
          />
        )}
        {key}
      </span>
    );
  }
  const stack = item.stack ?? 1;
  const defense = text.defense[item.id];
  const body = [
    defense ? `${defense}${lang.ui.def_}` : "",
    lang.item[item.id]?.[1],
  ]
    .filter(Boolean)
    .join("\n");
  return (
    <Tip
      title={itemName(lang, item) + (stack > 1 ? ` (${stack})` : "")}
      body={body || undefined}
      color={rarityColor(text, item)}
      className="tr__sl"
      style={style}
    >
      <ItemIcon id={item.id} box={box} />
      {stack > 1 && <span className="tr__n tr__t">{stack}</span>}
      {key}
    </Tip>
  );
}

export function Text({
  x,
  y,
  size,
  width,
  center,
  big,
  style,
  className,
  children,
}: Readonly<{
  x?: number;
  y?: number;
  size: number;
  width?: number;
  center?: boolean;
  big?: boolean;
  style?: CSSProperties;
  className?: string;
  children: ReactNode;
}>) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const node = ref.current;
    if (!node || width === undefined) return;
    let cancelled = false;
    const shrink = () => {
      if (cancelled) return;
      let font = size;
      node.style.fontSize = `${font}px`;
      while (node.scrollWidth > width + 1 && font > 12) {
        font -= 1;
        node.style.fontSize = `${font}px`;
      }
    };
    shrink();
    document.fonts.ready.then(shrink).catch(() => undefined);
    return () => {
      cancelled = true;
    };
  });
  return (
    <div
      ref={ref}
      className={cn("tr__ab tr__t", className, {
        "tr__t--big": big,
        "tr__t--center": center,
        "tr__t--fit": width !== undefined,
      })}
      style={{ left: x, top: y, width, fontSize: size, ...style }}
    >
      {children}
    </div>
  );
}

export function At({
  x,
  y,
  width,
  height,
  className,
  style,
  children,
}: Readonly<{
  x?: number;
  y?: number;
  width?: number;
  height?: number;
  className?: string;
  style?: CSSProperties;
  children?: ReactNode;
}>) {
  return (
    <div
      className={cn("tr__ab", className)}
      style={{ left: x, top: y, width, height, ...style }}
    >
      {children}
    </div>
  );
}

export function Npc({
  id,
  scale,
  animate,
}: Readonly<{ id: number; scale: number; animate?: boolean }>) {
  const { art } = useTerraria();
  const frames = NPC_FRAMES[id];
  const ref = useRef<HTMLSpanElement>(null);
  const [hover, setHover] = useState(false);
  useEffect(() => {
    const node = ref.current;
    if (!node || !frames || !(hover || animate)) return;
    const [, height, count] = frames;
    const walks =
      height === 56 || height === 64 || (height >= 58 && count > 20);
    let tick = 0;
    const timer = window.setInterval(() => {
      tick += 1;
      const frame = walks ? 2 + (tick % 13) : tick % 4;
      node.style.backgroundPosition = `0 ${-frame * height * scale}px`;
    }, FRAME_MS);
    return () => {
      window.clearInterval(timer);
      node.style.backgroundPosition = "0 0";
    };
  }, [hover, animate, frames, scale]);
  const src = art.src(`npc_${id}`);
  if (!frames || !src) return null;
  const [w, h, n] = frames;
  return (
    <span
      ref={ref}
      className="tr__px"
      onPointerEnter={() => setHover(true)}
      onPointerLeave={() => setHover(false)}
      style={{
        width: w * scale,
        height: h * scale,
        backgroundImage: `url(${JSON.stringify(src)})`,
        backgroundSize: `${w * scale}px ${h * n * scale}px`,
      }}
    />
  );
}

export const NPC_FRAMES: Record<number, [number, number, number]> = {
  17: [40, 56, 25],
  18: [40, 56, 23],
  19: [40, 56, 25],
  20: [40, 56, 21],
  22: [40, 56, 26],
  37: [40, 56, 21],
  38: [52, 56, 25],
  54: [48, 58, 23],
  107: [40, 56, 25],
  108: [40, 64, 23],
  124: [40, 58, 23],
  160: [32, 60, 23],
  178: [40, 58, 23],
  207: [40, 64, 25],
  208: [40, 56, 23],
  209: [40, 56, 26],
  227: [46, 56, 25],
  228: [50, 56, 26],
  229: [40, 56, 26],
  353: [40, 56, 23],
  369: [40, 58, 23],
  441: [42, 56, 25],
  550: [46, 54, 25],
  588: [42, 56, 25],
  633: [42, 58, 23],
  637: [44, 40, 28],
  663: [40, 56, 23],
  670: [38, 34, 14],
  678: [44, 44, 14],
  679: [38, 44, 14],
  680: [46, 42, 14],
  682: [36, 40, 14],
};

export const playHours = (locale: string, seconds: number) =>
  new Intl.NumberFormat(locale, {
    style: "unit",
    unit: "hour",
    unitDisplay: "long",
    maximumFractionDigits: seconds < 36000 ? 1 : 0,
  }).format(
    seconds < 36000
      ? Math.floor(seconds / 360) / 10
      : Math.floor(seconds / 3600)
  );

export const clock = (seconds: number) =>
  [seconds / 3600, (seconds % 3600) / 60, seconds % 60]
    .map((part) => String(Math.floor(part)).padStart(2, "0"))
    .join(":");

export function Empty({
  message,
  natural,
}: Readonly<{ message: string; natural: [number, number] }>) {
  const { own } = useTerraria();
  return (
    <>
      <Room kind="vacant" arg={natural.join("_")} />
      <div className="tr__ab tr__t tr__msg">{own(message)}</div>
    </>
  );
}
