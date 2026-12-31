import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ComponentProps,
  type CSSProperties,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import cn from "classnames";
import type { Item } from "./bmw-types";
import { num, useBmw } from "./bmw-view";

export interface PicProps {
  n: string;
  x: number;
  y: number;
  w: number;
  h: number;
  className?: string;
  style?: CSSProperties;
}

export function Pic({ n, x, y, w, h, className, style }: Readonly<PicProps>) {
  const view = useBmw();
  if (!view.has(n)) return null;
  return (
    <img
      className={cn("bmw-p", className)}
      src={view.url(n)}
      alt=""
      draggable={false}
      style={{ left: x, top: y, width: w, height: h, ...style }}
    />
  );
}

export function Mid({
  n,
  x,
  y,
  w,
  h = w,
  className,
  style,
}: Readonly<Omit<PicProps, "h"> & { h?: number }>) {
  return (
    <Pic
      n={n}
      x={x - w / 2}
      y={y - h / 2}
      w={w}
      h={h}
      className={className}
      style={style}
    />
  );
}

export function Fit({
  n,
  className,
}: Readonly<{ n: string; className?: string }>) {
  const view = useBmw();
  if (!view.has(n)) return null;
  return (
    <img
      className={cn("bmw-p bmw-fit", className)}
      src={view.url(n)}
      alt=""
      draggable={false}
    />
  );
}

export function Txt({
  x,
  y,
  w,
  z,
  className,
  style,
  children,
}: Readonly<{
  x: number;
  y: number;
  w: number;
  z: number;
  className?: string;
  style?: CSSProperties;
  children: ReactNode;
}>) {
  return (
    <div
      className={cn("bmw-t", className)}
      style={{ left: x, top: y, width: w, fontSize: z, ...style }}
    >
      {children}
    </div>
  );
}

const MIN_NAME_PX = 12;
const NAME_WAIT_MS = 600;
const NAME_PAUSE_MS = 1400;
const NAME_EMS_PER_MS = 60 / 88 / 1000;
const MAX_TITLE_WIDTH = 340;
const MIN_MARK_PX = 34;
const MIN_RANK_PX = 26;

export function ShrinkToFitLine({
  children,
  ...box
}: Readonly<ComponentProps<typeof Txt>>) {
  const { w, z } = box;
  const ref = useRef<HTMLSpanElement>(null);
  const [scale, setScale] = useState(1);

  useLayoutEffect(() => {
    const text = ref.current;
    if (!text) return;
    const fit = () => setScale(Math.min(1, w / text.offsetWidth));
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(text);
    return () => observer.disconnect();
  }, [w]);

  return (
    <Txt {...box}>
      <span
        ref={ref}
        className="bmw-one"
        style={{ maxWidth: (w * z) / MIN_NAME_PX, scale: String(scale) }}
      >
        {children}
      </span>
    </Txt>
  );
}

export function SlidingName({
  active,
  children,
}: Readonly<{ active: boolean; children: ReactNode }>) {
  const ref = useRef<HTMLSpanElement>(null);

  useLayoutEffect(() => {
    const name = ref.current;
    const box = name?.parentElement;
    if (!active || !name || !box) return;
    let slide: Animation | undefined;
    const observer = new ResizeObserver(() => {
      slide?.cancel();
      const hidden = name.offsetWidth - box.clientWidth;
      if (hidden <= 0) return;
      const speed =
        NAME_EMS_PER_MS * parseFloat(getComputedStyle(name).fontSize);
      const travel = hidden / speed;
      const duration = 2 * (travel + NAME_PAUSE_MS);
      const end = `${-hidden}px 0`;
      slide = name.animate(
        [
          { translate: "0 0" },
          { translate: end, offset: travel / duration },
          { translate: end, offset: 0.5 },
          { translate: "0 0", offset: 0.5 + travel / duration },
          { translate: "0 0" },
        ],
        { delay: NAME_WAIT_MS, duration, iterations: Infinity }
      );
    });
    observer.observe(name);
    observer.observe(box);
    return () => {
      observer.disconnect();
      slide?.cancel();
    };
  }, [active]);

  return (
    <span>
      <span ref={ref}>{children}</span>
    </span>
  );
}

export function Head({
  text,
  x,
  y,
  w,
  z = 17,
}: Readonly<{ text: string; x: number; y: number; w: number; z?: number }>) {
  return (
    <>
      <Pic
        n="title"
        x={x - 24}
        y={y - 12}
        w={Math.min(w, MAX_TITLE_WIDTH)}
        h={46}
      />
      <Txt x={x} y={y} w={w} z={z} className="bmw-h">
        {text}
      </Txt>
    </>
  );
}

export const paragraphs = (text: string) => text.replaceAll(/\n+/g, "\n");

export const bg = (url: string): CSSProperties => ({
  backgroundImage: url ? `url(${url})` : undefined,
});

export function Background({ n }: Readonly<{ n: string }>) {
  const view = useBmw();
  return (
    <>
      <div className="bmw-bg" style={bg(view.has(n) ? view.url(n) : "")} />
      <div className="bmw-veil" />
    </>
  );
}

const EMPTY_SMALL_WIDTH = 300;
const EMPTY_ROW_HEIGHT = 200;

export function EmptyCard({
  icon,
  title,
  hint,
  background,
  width,
  height,
}: Readonly<{
  icon: string;
  title: string;
  hint: string;
  background: string;
  width: number;
  height: number;
}>) {
  const view = useBmw();
  const small = width < EMPTY_SMALL_WIDTH;
  const row = height < EMPTY_ROW_HEIGHT;
  return (
    <>
      <Background n={background} />
      <div className={cn("bmw-none", { "bmw-none--row": row })}>
        {view.has(icon) && (
          <img
            src={view.url(icon)}
            alt=""
            style={{ width: small ? 44 : 92, opacity: 0.5 }}
          />
        )}
        <div>
          <h3 style={{ fontSize: small ? 17 : 23 }}>{title}</h3>
          <p style={{ fontSize: small ? 12.5 : 16 }}>{hint}</p>
        </div>
      </div>
    </>
  );
}

const SCROLL_EDGE_PX = 3;

export function ScrollBox({
  className,
  style,
  resetKey,
  children,
  ...rest
}: Readonly<{
  className?: string;
  style?: CSSProperties;
  resetKey?: string | number;
  children: ReactNode;
  role?: string;
  "aria-label"?: string;
  tabIndex?: number;
}>) {
  const ref = useRef<HTMLDivElement>(null);
  const [edges, setEdges] = useState({ up: false, dn: false });

  const shade = useCallback(() => {
    const el = ref.current;
    if (!el) return;
    const up = el.scrollTop > SCROLL_EDGE_PX;
    const dn =
      el.scrollTop + el.clientHeight < el.scrollHeight - SCROLL_EDGE_PX;
    setEdges((now) => (now.up === up && now.dn === dn ? now : { up, dn }));
  }, []);

  useLayoutEffect(() => {
    if (ref.current) ref.current.scrollTop = 0;
    shade();
  }, [resetKey, shade]);

  useEffect(() => {
    const frame = requestAnimationFrame(shade);
    return () => cancelAnimationFrame(frame);
  });

  return (
    <div
      ref={ref}
      className={cn("bmw-scroll", className, edges)}
      style={style}
      onScroll={shade}
      {...rest}
    >
      {children}
    </div>
  );
}

export interface Picks<K> {
  selected: K;
  popped: K | null;
  pick: (key: K) => void;
  onKeyDown: (event: KeyboardEvent<HTMLElement>) => void;
}

export function usePicks<K extends string | number>(
  initial: K,
  exists: (key: K) => boolean = () => true
): Picks<K> {
  const [state, setState] = useState<{ selected: K; popped: K | null }>({
    selected: initial,
    popped: null,
  });
  const pick = useCallback((key: K) => {
    setState((now) =>
      now.selected === key ? now : { selected: key, popped: key }
    );
  }, []);
  const onKeyDown = useCallback((event: KeyboardEvent<HTMLElement>) => {
    const step = {
      ArrowRight: 1,
      ArrowDown: 1,
      ArrowLeft: -1,
      ArrowUp: -1,
    }[event.key];
    const button = (event.target as HTMLElement).closest("button");
    if (!step || !button) return;
    const buttons = [
      ...event.currentTarget.querySelectorAll<HTMLButtonElement>(
        "button:enabled"
      ),
    ];
    event.preventDefault();
    buttons[buttons.indexOf(button) + step]?.focus();
  }, []);
  const selected = exists(state.selected) ? state.selected : initial;
  return { selected, popped: state.popped, pick, onKeyDown };
}

export function ArrowKeys({
  label,
  onKeyDown,
  children,
}: Readonly<{
  label: string;
  onKeyDown: (event: KeyboardEvent<HTMLElement>) => void;
  children: ReactNode;
}>) {
  return (
    <div role="toolbar" aria-label={label} tabIndex={-1} onKeyDown={onKeyDown}>
      {children}
    </div>
  );
}

const TAB: Record<string, number> = {
  head: 1,
  body: 2,
  arms: 3,
  legs: 4,
  weapon: 5,
  vessel: 6,
  spirit: 7,
  gourd: 8,
  curio: 9,
  soak: 10,
  drink: 8,
};

const PART_WORD: Record<string, string> = {
  curio: "curios",
  soak: "soaks",
  drink: "drinks",
};

export interface BoxProps {
  wide: boolean;
  item: Item | undefined;
  part: string;
  x: number;
  y: number;
  s: number;
  button?: boolean;
  pressed?: boolean;
  popped?: boolean;
  mark?: boolean;
  rank?: number | null;
  onPick?: () => void;
}

export function useOffset() {
  const { tables } = useBmw();
  return (item: Item | undefined) =>
    (item?.i ? (tables.off?.[item.i] ?? 0) : 0) / 100;
}

function WearTab({
  item,
  part,
  button,
  W,
  H,
  M,
}: Readonly<{
  item: Item | undefined;
  part: string;
  button?: boolean;
  W: number;
  H: number;
  M: number;
}>) {
  const tab = TAB[part];
  if (!item) {
    return (
      <span className="bmw-off">
        <Mid
          n={`tab${tab}`}
          x={W / 2}
          y={H / 2}
          w={H * 0.5}
          className="bmw-dim"
        />
      </span>
    );
  }
  return (
    <>
      <span className="bmw-off">
        <Mid n={`wear${item.t}`} x={W / 2} y={H} w={M * 1.16} />
        <Mid n={`tab${tab}`} x={W / 2} y={H} w={M * 0.56} />
      </span>
      {button && (
        <span className="bmw-on">
          <Mid n="wearck" x={W / 2} y={H} w={M * 1.16} />
          <Mid n={`tabk${tab}`} x={W / 2} y={H} w={M * 0.56} />
        </span>
      )}
    </>
  );
}

export function ItemBox({
  wide,
  item,
  part,
  x,
  y,
  s,
  button,
  pressed,
  popped,
  mark,
  rank,
  onPick,
}: Readonly<BoxProps>) {
  const view = useBmw();
  const offset = useOffset();
  const ty = wide ? "A" : "B";
  const [W, H, Q] = wide
    ? [286 * s, 206 * s, 330 * s]
    : [154 * s, 154 * s, 226 * s];
  const [I, oy] = wide ? [290 * s, 0] : [209 * s, 1.2 * s];
  const ox = offset(item) * I;
  const hasTab = (wide || mark) && TAB[part];
  const M = Math.max(110 * s, MIN_MARK_PX);
  const center = (n: string) => <Mid n={n} x={W / 2} y={H / 2} w={Q} />;
  const name = item
    ? view.T(item.n)
    : `${view.w(PART_WORD[part] ?? part)}: ${view.w("empty")}`;
  const Tag = button ? "button" : "div";
  return (
    <Tag
      className={cn("bmw-sl", { "bmw-no": !item, pk: popped })}
      {...(button
        ? { type: "button" as const, "aria-pressed": Boolean(pressed) }
        : { role: "img" })}
      aria-label={name}
      style={{ left: x, top: y, width: W, height: H }}
      onClick={button ? onPick : undefined}
    >
      {center(`box${ty}0`)}
      {item && button && (
        <span className="bmw-on">{center(`box${ty}${item.t}`)}</span>
      )}
      {item && (
        <>
          <span className="bmw-clip">
            {item.i ? (
              <Mid n={`i${item.i}`} x={W / 2 - ox} y={H / 2 - oy} w={I} />
            ) : null}
          </span>
          {center(`bar${ty}${item.t}`)}
        </>
      )}
      {!item && !hasTab && TAB[part] ? (
        <Mid
          n={`tab${TAB[part]}`}
          x={W / 2}
          y={H / 2}
          w={H * 0.5}
          className="bmw-dim"
        />
      ) : null}
      {button && <span className="bmw-on">{center(`frame${ty}`)}</span>}
      {rank ? (
        <Mid
          n={`rzd${rank}`}
          x={W * 0.84}
          y={H * 0.2}
          w={Math.max(H * 0.5, MIN_RANK_PX)}
        />
      ) : null}
      {hasTab ? (
        <WearTab item={item} part={part} button={button} W={W} H={H} M={M} />
      ) : null}
    </Tag>
  );
}

export function HexBox({
  item,
  x,
  y,
  z,
  button,
  hover,
  pressed,
  popped,
  onPick,
}: Readonly<{
  item: (Item & { gl?: number }) | undefined;
  x: number;
  y: number;
  z: number;
  button?: boolean;
  hover?: boolean;
  pressed?: boolean;
  popped?: boolean;
  onPick?: () => void;
}>) {
  const view = useBmw();
  const q = z * 1.4;
  const Tag = button ? "button" : "div";
  const lit = button || hover;
  return (
    <Tag
      className={cn("bmw-sl bmw-hx", { "bmw-no": !item, pk: popped })}
      {...(button
        ? { type: "button" as const, "aria-pressed": Boolean(pressed) }
        : { role: "img", tabIndex: hover ? 0 : undefined })}
      aria-label={item ? view.T(item.n) : view.w("empty")}
      style={{ left: x, top: y, width: z, height: z }}
      onClick={button ? onPick : undefined}
    >
      <Mid n="hex" x={z / 2} y={z / 2} w={q} />
      {lit && (
        <span className="bmw-on">
          <Mid n="hexck" x={z / 2} y={z / 2} w={q} />
        </span>
      )}
      {item?.i ? (
        <Mid
          n={`i${item.i}`}
          x={z / 2}
          y={z / 2}
          w={z * 0.78}
          className={item.gl ? "bmw-gl" : "bmw-pt"}
        />
      ) : null}
      {lit && (
        <span className="bmw-on">
          <Mid n="hexfr" x={z / 2} y={z / 2} w={q} />
        </span>
      )}
    </Tag>
  );
}

function SuitEffects({
  suit,
  worn,
}: Readonly<{ suit: number; worn?: (set: number) => number }>) {
  const view = useBmw();
  const set = view.tables.suits[suit];
  if (!set) return null;
  const count = worn?.(suit) ?? 0;
  return (
    <>
      <h4>{view.T(set.n)}</h4>
      {set.fx.map(([pieces, text]) => (
        <p key={pieces} className={cn("bmw-su", { "bmw-x": count < pieces })}>
          <img
            src={view.url(`suit${pieces}${count >= pieces ? "" : "x"}`)}
            alt={String(pieces)}
          />
          {paragraphs(view.T(text))}
        </p>
      ))}
    </>
  );
}

export function Detail({
  item,
  id,
  worn,
  x,
  y,
  w,
  h,
  z = 17,
  icon,
  spell,
  resetKey,
}: Readonly<{
  item: Item | undefined;
  id?: number;
  worn?: (set: number) => number;
  x: number;
  y: number;
  w: number;
  h: number;
  z?: number;
  icon?: number;
  spell?: boolean;
  resetKey: string | number;
}>) {
  const view = useBmw();
  const offset = useOffset();
  const { T } = view;
  const style = { left: x, top: y, width: w, height: h, fontSize: z };
  if (!item) return <div className="bmw-dt" style={style} />;
  const cost = spell && id ? view.tables.tx.s[id] : undefined;
  const described = spell && id ? view.tables.tx.cd[id] : undefined;
  const effect = described?.[0] ? described : item.fx;
  const blank = "--";
  const amount = (value: number | undefined, unit: string) =>
    value ? `${value}${unit}` : blank;
  const heading = (key: string, text: Item["fx"]) =>
    text ? (
      <>
        <h4>{view.w(key)}</h4>
        <p className="bmw-fx">{paragraphs(T(text))}</p>
      </>
    ) : null;
  let body: ReactNode = effect ? (
    <p className="bmw-fx">{paragraphs(T(effect))}</p>
  ) : null;
  if (item.k === "vessel") body = heading("act1", effect);
  if (["weapon", "head", "body", "arms", "legs"].includes(item.k)) {
    body = heading("uniq", effect);
  }
  return (
    <div className="bmw-dt" style={style}>
      <Pic n="detbg" x={-w * 0.16} y={-h * 0.12} w={w * 1.32} h={h * 1.24} />
      <Pic
        n={`tier${spell ? 1 : item.t}`}
        x={-w * 0.12}
        y={0}
        w={w * 1.24}
        h={w * 0.5}
        className="bmw-wash"
      />
      <div className="bmw-dh">
        <small>{spell ? "" : view.w(`t${item.t}`)}</small>
        {item.i && view.has(`i${item.i}`) ? (
          <img
            src={view.url(`i${item.i}`)}
            alt=""
            style={{
              width: icon || z * 5.6,
              transform: `translateX(${-100 * offset(item)}%)`,
            }}
          />
        ) : null}
        <h3>{T(item.n)}</h3>
      </div>
      <ScrollBox className="bmw-db" tabIndex={0} resetKey={resetKey}>
        {item.a && (
          <ul>
            {item.a.map(([key, value]) => (
              <li key={key}>
                <span>{view.w(`a${key}`)}</span>
                <b>{key === 111 ? `${view.nf(value)}%` : view.nf(value)}</b>
              </li>
            ))}
          </ul>
        )}
        {cost && (
          <div className="bmw-mt">
            <span>
              <img src={view.url("tcd")} alt={view.t("widget_bmw_cooldown")} />
              {amount(cost[0], view.w("secs"))}
            </span>
            <span>
              <img src={view.url("tmp")} alt="" />
              {amount(cost[1], view.w("pts"))}
            </span>
          </div>
        )}
        {item.sk && <h4>{T(item.sk)}</h4>}
        {body}
        {item.q ? (
          <p className="bmw-fx">
            <i>{view.w("qi")}</i> {view.w(`q${item.q}`)}
          </p>
        ) : null}
        {heading("eqd", item.pas)}
        {item.s !== undefined && <SuitEffects suit={item.s} worn={worn} />}
        {item.br && !described?.[0] && (
          <p className="bmw-q">{paragraphs(T(item.br))}</p>
        )}
      </ScrollBox>
    </div>
  );
}

export function CountText({
  title,
  value,
  total,
}: Readonly<{ title: string; value: unknown; total: number }>) {
  const view = useBmw();
  return (
    <>
      <Txt x={16} y={48} w={100} z={14} className="bmw-dimt bmw-pl">
        <span>{title}</span>
      </Txt>
      <Txt x={16} y={86} w={110} z={32} className="bmw-big">
        {view.nf(num(value))}
        <small> / {total}</small>
      </Txt>
    </>
  );
}
