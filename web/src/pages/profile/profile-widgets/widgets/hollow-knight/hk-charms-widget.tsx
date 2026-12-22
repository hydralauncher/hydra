import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type RefObject,
} from "react";
import cn from "classnames";
import type { WidgetProps } from "../widget-props";
import { readHkCharms } from "./hollow-knight-data";
import { HK_CHARM_POS, HK_VSIZE } from "./hollow-knight-game-text";
import type { HkCharm, HkCharms } from "./hollow-knight-types";
import { HollowKnightWidget, hkArt, type HkView } from "./hollow-knight-widget";

const JITTER_INTERVAL = 0.02;
const JITTER_RANGE = 2.3;
const DUST_COUNT = 8;
const CURSOR_PAD_X = 0.29;
const CURSOR_PAD_Y = 0.25;
const CURSOR_SCALE_X = 1.58;
const CURSOR_SCALE_Y = 1.5;
const BAND_RATIO = 8.17;
const BAND_ASPECT = 1.42;
const MINI_WRAP_ITEMS = 5;
const SORTED_VARIANTS = new Set(["build", "strip", "mini"]);

type Area = "eq" | "grid";

const asRecord = (value: unknown) => value as Record<string, [number, number]>;

const pickKey = (area: Area, id: string) => `${area}:${id}`;

const notchClass = (...names: (string | false)[]) => cn("notch", ...names);

const paragraphs = (value: string) =>
  value
    .split(/\n\s*\n/)
    .map((part) => part.trim())
    .filter(Boolean);

function charmArt(charm: HkCharm, royal: number) {
  if (charm.broken && /^fragile_(heart|greed|strength)$/.test(charm.id)) {
    return `game/charms/${charm.id}_broken`;
  }
  if (charm.id === "white_fragment" && royal === 2) {
    return "game/charms/white_fragment_king";
  }
  return `game/charms/${charm.id}`;
}

function useOvercharmJitter(
  rootRef: RefObject<HTMLElement | null>,
  selector: string,
  active: boolean,
  equipped: string
) {
  useEffect(() => {
    const root = rootRef.current;
    if (!active || !root) return;
    if (window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) return;
    const images = [...root.querySelectorAll<HTMLElement>(selector)];
    if (images.length === 0) return;
    const left = images.map(() => 0);
    const offset = () => (Math.random() * 2 - 1) * JITTER_RANGE;
    let last = 0;
    let frame = 0;
    const tick = (now: number) => {
      const dt = (now - last) / 1000;
      last = now;
      images.forEach((image, index) => {
        left[index] -= dt;
        if (left[index] > 0) return;
        left[index] = JITTER_INTERVAL;
        image.style.translate = `calc(var(--u) * ${offset().toFixed(2)}) calc(var(--u) * ${offset().toFixed(2)})`;
      });
      frame = requestAnimationFrame(tick);
    };
    const start = () => {
      if (frame) return;
      last = performance.now();
      frame = requestAnimationFrame(tick);
    };
    const stop = () => {
      cancelAnimationFrame(frame);
      frame = 0;
      images.forEach((image) => {
        image.style.translate = "";
      });
    };
    if (typeof IntersectionObserver === "undefined") {
      start();
      return stop;
    }
    const observer = new IntersectionObserver((entries) => {
      if (entries[entries.length - 1]?.isIntersecting) start();
      else stop();
    });
    observer.observe(root);
    return () => {
      observer.disconnect();
      stop();
    };
  }, [rootRef, selector, active, equipped]);
}

export function useCharmCursor(
  screenRef: RefObject<HTMLDivElement | null>,
  cursorRef: RefObject<HTMLElement | null>,
  selected: string | null,
  animate: boolean
) {
  useLayoutEffect(() => {
    const screen = screenRef.current;
    const cursor = cursorRef.current;
    if (!screen || !cursor) return;
    const target = selected
      ? screen.querySelector<HTMLElement>(`[data-pick="${selected}"]`)
      : null;
    if (!target) {
      cursor.hidden = true;
      return;
    }
    const place = (glide: boolean) => {
      const box = screen.getBoundingClientRect();
      const k = box.width / screen.offsetWidth || 1;
      const rect = target.getBoundingClientRect();
      if (!rect.width) return;
      const w = rect.width / k;
      const h = rect.height / k;
      cursor.style.transition = glide ? "" : "none";
      cursor.style.left = `${(rect.left - box.left) / k - w * CURSOR_PAD_X}px`;
      cursor.style.top = `${(rect.top - box.top) / k - h * CURSOR_PAD_Y}px`;
      cursor.style.width = `${w * CURSOR_SCALE_X}px`;
      cursor.style.height = `${h * CURSOR_SCALE_Y}px`;
      if (!glide) {
        cursor.getBoundingClientRect();
        cursor.style.transition = "";
      }
    };
    cursor.hidden = false;
    place(animate);
    const observer = new ResizeObserver(() => place(false));
    observer.observe(screen);
    let alive = true;
    document.fonts?.ready.then(
      () => {
        if (alive) place(false);
      },
      () => undefined
    );
    return () => {
      alive = false;
      observer.disconnect();
    };
  }, [screenRef, cursorRef, selected, animate]);
}

interface CharmButtonProps {
  view: HkView;
  charm: HkCharm;
  royal: number;
  area: Area;
  pressed: boolean;
  onPick?: (key: string, id: string) => void;
  tooltip?: boolean;
  band?: boolean;
  orb?: boolean;
  style?: CSSProperties;
}

function CharmButton({
  view,
  charm,
  royal,
  area,
  pressed,
  onPick,
  tooltip,
  band,
  orb,
  style,
}: Readonly<CharmButtonProps>) {
  const { text } = view;
  const name = text.charmName(charm.id);
  const noun = text.ui(charm.cost === 1 ? "notch" : "notches");
  const label = [
    `${name}, ${charm.cost} ${noun}`,
    charm.equipped && text.ui("equipped"),
    charm.broken && text.ui("broken"),
  ]
    .filter(Boolean)
    .join(", ");
  const key = pickKey(area, charm.id);
  const pick = onPick ? () => onPick(key, charm.id) : undefined;
  return (
    <button
      type="button"
      className={cn("charm", {
        "is-equipped": charm.equipped,
        "is-broken": charm.broken,
        "hk-tw": tooltip,
      })}
      data-id={charm.id}
      data-pick={key}
      aria-pressed={pressed}
      aria-label={label}
      style={style}
      onMouseEnter={pick}
      onFocus={pick}
    >
      {charm.equipped && <i className="eq-glow" aria-hidden="true" />}
      <img
        src={hkArt(view.art, charmArt(charm, royal))}
        alt=""
        draggable={false}
      />
      {orb && <i className="new-orb" aria-hidden="true" />}
      {band && <i className="oc-band vq-band" aria-hidden="true" />}
      {tooltip && (
        <span className="hk-tp">
          <b>{name}</b>
          <small>
            {charm.cost} {noun}
          </small>
          {text.charmDescription(charm.id)}
        </span>
      )}
    </button>
  );
}

function Notches({
  total,
  used,
  label,
}: Readonly<{ total: number; used: number; label: string }>) {
  const cells: React.ReactNode[] = [];
  for (let i = 0; i < total; i++) {
    cells.push(<i key={i} className={notchClass(i < used && "is-filled")} />);
  }
  for (let i = total; i < used; i++) {
    cells.push(<i key={i} className="notch is-filled is-over" />);
  }
  return (
    <div className="notches" role="img" aria-label={label}>
      {cells}
    </div>
  );
}

function CostNotches({ cost }: Readonly<{ cost: number }>) {
  return Array.from({ length: cost }, (_, i) => (
    <i key={i} className="notch is-filled" />
  ));
}

function Dust() {
  return (
    <div className="dust" aria-hidden="true">
      {Array.from({ length: DUST_COUNT }, (_, i) => (
        <i key={i} />
      ))}
    </div>
  );
}

function summary(view: HkView, ch: HkCharms, eqCount: number, over: boolean) {
  const { text } = view;
  const owned = ch.list.filter((c) => c.owned).length;
  return (
    text.ui(
      "Hollow Knight charms: {0} collected, {1} equipped, {2} of {3} notches used",
      owned,
      eqCount,
      ch.notchesUsed,
      ch.notches
    ) + (over ? text.ui(", overcharmed") : "")
  );
}

function prepare(view: HkView) {
  const ch = readHkCharms(view.data);
  const list = [...ch.list].sort((a, b) => a.number - b.number);
  const byNum = new Map(list.map((c) => [c.number, c]));
  const eq = ch.equippedOrder
    .map((n) => byNum.get(n))
    .filter((c): c is HkCharm => Boolean(c));
  const over = ch.overcharmed || ch.notchesUsed > ch.notches;
  return { ch, list, eq, over };
}

export function usePicked(initial: string | null) {
  const [picked, setPicked] = useState<{
    key: string | null;
    animate: boolean;
  }>({ key: initial, animate: false });
  const onPick = (key: string) =>
    setPicked((current) =>
      current.key === key ? current : { key, animate: true }
    );
  return [picked, onPick] as const;
}

function useBandFit(
  rootRef: RefObject<HTMLElement | null>,
  over: boolean,
  count: number,
  variant: string
) {
  useLayoutEffect(() => {
    const root = rootRef.current;
    if (!over || !root) return;
    const vq = root.querySelector<HTMLElement>(".vq");
    const bands = [...root.querySelectorAll<HTMLElement>(".vq-band")];
    if (!vq || bands.length === 0) return;
    const frame = requestAnimationFrame(() => {
      bands.forEach((band) => {
        const r = band.getBoundingClientRect();
        const q = vq.getBoundingClientRect();
        const end = q.right - (r.height / BAND_ASPECT) * 0.5;
        if (r.width && r.right > end) {
          band.style.width = `calc(var(--s) * ${((BAND_RATIO * (end - r.left)) / r.width).toFixed(3)})`;
        }
      });
    });
    return () => cancelAnimationFrame(frame);
  }, [rootRef, over, count, variant]);
}

function FullCharms({ view }: Readonly<{ view: HkView }>) {
  const { text } = view;
  const { ch, list, eq, over } = prepare(view);
  const total = ch.notches;
  const used = ch.notchesUsed;
  const rootRef = useRef<HTMLElement>(null);
  const screenRef = useRef<HTMLDivElement>(null);
  const cursorRef = useRef<HTMLElement>(null);
  const firstOwned = list.find((c) => c.owned);
  let initial: string | null = null;
  if (eq[0]) initial = pickKey("eq", eq[0].id);
  else if (firstOwned) initial = pickKey("grid", firstOwned.id);
  const [picked, onPick] = usePicked(initial);
  const [area, pickedId] = picked.key?.split(":") ?? [];
  const stillThere =
    area === "eq"
      ? eq.some((c) => c.id === pickedId)
      : list.some((c) => c.id === pickedId && c.owned);
  const pickedKey = stillThere ? picked.key : initial;
  const selectedId = pickedKey?.split(":")[1];
  const selected = list.find((c) => c.id === selectedId);

  useOvercharmJitter(
    rootRef,
    ".equipped.is-over .charm img",
    over && !view.isEditing,
    eq.map((c) => c.id).join()
  );
  useCharmCursor(screenRef, cursorRef, pickedKey, picked.animate);

  const positions = asRecord(HK_CHARM_POS);

  return (
    <section
      ref={rootRef}
      className="hk card-charms"
      aria-label={summary(view, ch, eq.length, over)}
    >
      <div className="screen has-cursor" ref={screenRef}>
        <div className="haze" aria-hidden="true" />
        <Dust />
        <img
          className="corner tl"
          src={hkArt(view.art, "ui/corner-top-left")}
          alt=""
        />
        <img
          className="corner tr"
          src={hkArt(view.art, "ui/corner-top-left")}
          alt=""
        />
        <img
          className="corner bl"
          src={hkArt(view.art, "ui/corner-bottom-left")}
          alt=""
        />
        <img
          className="corner br"
          src={hkArt(view.art, "ui/corner-bottom-left")}
          alt=""
        />
        <header className="crown">
          <h1>{text.extra("PANE_CHARMS")}</h1>
          <img
            className="crown-orn"
            src={hkArt(view.art, "ui/ornament-top")}
            alt=""
          />
        </header>
        <div className="pane">
          <div className="build">
            <h2 className={cn({ "oc-title": over })}>
              {over
                ? text.game("CHARM_TXT_OVERCHARMED", "OVERCHARMED")
                : text.game("CHARM_TXT_EQUIPPED", "Equipped")}
            </h2>
            <div className={cn("equipped", { "is-over": over })}>
              {eq.map((c) => (
                <CharmButton
                  key={c.id}
                  view={view}
                  charm={c}
                  royal={ch.royalCharmState}
                  area="eq"
                  pressed={pickedKey === pickKey("eq", c.id)}
                  onPick={onPick}
                />
              ))}
              {used < total && <i className="next-dot" aria-hidden="true" />}
              {eq.length === 0 && (
                <p className="empty">{text.ui("No charms equipped.")}</p>
              )}
              {over && (
                <img
                  className="oc-band"
                  src={hkArt(view.art, "game/ui/overcharm-backboard")}
                  alt=""
                />
              )}
            </div>
            <h2>{text.game("CHARM_TXT_NOTCHES", "Notches")}</h2>
            <Notches
              total={total}
              used={used}
              label={
                text.ui("{0} of {1} notches used", used, total) +
                (over ? text.ui(", overcharmed") : "")
              }
            />
            <div className="rule" aria-hidden="true" />
            <div
              className="collection"
              aria-label={text.ui("Charms collected")}
            >
              {Object.entries(positions).map(([n, [cx, cy]]) => {
                const c = list.find((x) => x.number === Number(n) && x.owned);
                const pos = { "--c": cx, "--r": cy } as CSSProperties;
                if (!c) {
                  return (
                    <span
                      key={n}
                      className="slot-empty"
                      style={pos}
                      aria-hidden="true"
                    />
                  );
                }
                return (
                  <CharmButton
                    key={n}
                    view={view}
                    charm={c}
                    royal={ch.royalCharmState}
                    area="grid"
                    pressed={pickedKey === pickKey("grid", c.id)}
                    onPick={onPick}
                    orb={c.new}
                    style={pos}
                  />
                );
              })}
            </div>
          </div>
          <div className="split" aria-hidden="true" />
          <aside className="detail ch-detail" aria-live="polite">
            <h3 className="detail-name">
              {selected ? text.charmName(selected.id) : text.ui("No charms")}
            </h3>
            <div className="detail-cost" hidden={!selected}>
              <span>{text.extra("CHARM_TXT_COST")}</span>
              <span className="cost-notches">
                {selected && <CostNotches cost={selected.cost} />}
                {selected?.broken && (
                  <span className="broken">{text.ui("Broken")}</span>
                )}
              </span>
            </div>
            <div
              key={selected?.id ?? "none"}
              className={cn("detail-art", { swap: picked.animate })}
            >
              <img
                alt=""
                hidden={!selected}
                src={
                  selected
                    ? hkArt(view.art, charmArt(selected, ch.royalCharmState))
                    : undefined
                }
              />
            </div>
            <div className="detail-desc">
              {selected ? (
                paragraphs(text.charmDescription(selected.id)).map((part) => (
                  <p key={part}>{part}</p>
                ))
              ) : (
                <p>{text.ui("Charms found in Hallownest will rest here.")}</p>
              )}
            </div>
          </aside>
        </div>
        <footer className="base">
          <span />
          <img
            className="base-orn"
            src={hkArt(view.art, "ui/ornament-bottom")}
            alt=""
          />
          <span />
        </footer>
        <i ref={cursorRef} className="charm-cursor" aria-hidden="true" hidden />
      </div>
    </section>
  );
}

function Corners({ view }: Readonly<{ view: HkView }>) {
  const top = hkArt(view.art, "ui/corner-top-left");
  const bottom = hkArt(view.art, "ui/corner-bottom-left");
  return (
    <>
      <img className="vc tl" src={top} alt="" />
      <img className="vc tr" src={top} alt="" />
      <img className="vc bl" src={bottom} alt="" />
      <img className="vc br" src={bottom} alt="" />
    </>
  );
}

function MiniCharms({
  view,
  variant,
}: Readonly<{ view: HkView; variant: "build" | "strip" | "mini" }>) {
  const { text } = view;
  const { ch, eq, over } = prepare(view);
  const total = ch.notches;
  const used = ch.notchesUsed;
  const rootRef = useRef<HTMLElement>(null);
  const screenRef = useRef<HTMLDivElement>(null);
  const cursorRef = useRef<HTMLElement>(null);
  const hasPick = variant === "build";
  const initial = eq[0] ? pickKey("eq", eq[0].id) : null;
  const [picked, onPick] = usePicked(initial);
  const selectedId = picked.key ? picked.key.split(":")[1] : null;
  const selected = eq.find((c) => c.id === selectedId) ?? eq[0];

  useOvercharmJitter(
    rootRef,
    ".vq.is-over .charm img",
    over && !view.isEditing,
    eq.map((c) => c.id).join()
  );
  useCharmCursor(
    screenRef,
    cursorRef,
    hasPick && selected ? pickKey("eq", selected.id) : null,
    picked.animate
  );

  useBandFit(rootRef, over, eq.length, variant);

  const items = eq.length + (used < total ? 1 : 0);
  const cols =
    items > MINI_WRAP_ITEMS ? Math.ceil(items / 2) : Math.max(1, items);
  const bandAt = (k: number) =>
    over &&
    (k === 0 || (variant === "mini" && items > MINI_WRAP_ITEMS && k === cols));
  const key = `charms~${variant}` as keyof typeof HK_VSIZE;
  const [w, h] = HK_VSIZE[key];
  const screenStyle = {
    "--u": `calc(100cqw / ${w})`,
    aspectRatio: `${w} / ${h}`,
  } as CSSProperties;
  const nextDot = used < total && <i className="next-dot" aria-hidden="true" />;
  const title = (
    <h2 className={cn("vq-title", { "oc-title": over })}>
      {over
        ? text.game("CHARM_TXT_OVERCHARMED", "OVERCHARMED")
        : text.game("CHARM_TXT_EQUIPPED", "Equipped")}
    </h2>
  );
  const rowStyle = {
    "--n": eq.length,
    ...(variant === "mini" ? { "--cols": cols } : null),
  } as CSSProperties;
  const row =
    eq.length > 0 ? (
      <div
        className={cn("vq", {
          "is-over": over,
          "is-2rows": variant === "mini" && items > MINI_WRAP_ITEMS,
        })}
        style={rowStyle}
      >
        {eq.map((c, k) => (
          <CharmButton
            key={c.id}
            view={view}
            charm={c}
            royal={ch.royalCharmState}
            area="eq"
            pressed={hasPick && selected?.id === c.id}
            onPick={hasPick ? onPick : undefined}
            tooltip
            band={bandAt(k)}
          />
        ))}
        {nextDot}
      </div>
    ) : (
      <div
        className="vq is-empty"
        style={
          variant === "mini" ? ({ "--cols": cols } as CSSProperties) : undefined
        }
      >
        {nextDot}
        <p className="vq-empty">{text.ui("No charms equipped.")}</p>
      </div>
    );
  const notches = (
    <div className="vq-notches">
      <h2>{text.game("CHARM_TXT_NOTCHES", "Notches")}</h2>
      <Notches
        total={total}
        used={used}
        label={
          text.ui("{0} of {1} notches used", used, total) +
          (over ? text.ui(", overcharmed") : "")
        }
      />
    </div>
  );

  let inner;
  if (variant === "mini") {
    inner = (
      <>
        {title}
        {row}
      </>
    );
  } else if (variant === "build") {
    inner = (
      <>
        <Corners view={view} />
        <header className="vb-crown">
          <h1>{text.extra("PANE_CHARMS")}</h1>
          <img src={hkArt(view.art, "ui/ornament-top")} alt="" />
        </header>
        {title}
        {row}
        <p className="vq-pick" aria-live="polite">
          <span className="vq-name">
            {selected ? text.charmName(selected.id) : ""}
          </span>
          <span className="cost-notches">
            {selected && <CostNotches cost={selected.cost} />}
          </span>
        </p>
        {notches}
        <img
          className="vb-base"
          src={hkArt(view.art, "ui/ornament-bottom")}
          alt=""
        />
      </>
    );
  } else {
    inner = (
      <>
        <Corners view={view} />
        {title}
        {row}
        {notches}
      </>
    );
  }

  return (
    <section
      ref={rootRef}
      className={cn("hk v-card", `v-charms-${variant}`)}
      aria-label={summary(view, ch, eq.length, over)}
    >
      <div
        ref={screenRef}
        className={cn("screen vs vq-screen", { "has-cursor": hasPick })}
        style={screenStyle}
      >
        <div className="haze" aria-hidden="true" />
        <Dust />
        {inner}
        {hasPick && (
          <i
            ref={cursorRef}
            className="charm-cursor"
            aria-hidden="true"
            hidden
          />
        )}
      </div>
    </section>
  );
}

function Card({ view }: Readonly<{ view: HkView }>) {
  if (SORTED_VARIANTS.has(view.variant)) {
    return (
      <MiniCharms
        view={view}
        variant={view.variant as "build" | "strip" | "mini"}
      />
    );
  }
  return <FullCharms view={view} />;
}

export function HkCharmsWidget(props: Readonly<WidgetProps>) {
  return (
    <HollowKnightWidget
      {...props}
      type="g_hk_charms"
      render={(view) => <Card view={view} />}
    />
  );
}
