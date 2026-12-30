import { useEffect, useRef, useState } from "react";
import cn from "classnames";
import { Mid } from "./bmw-parts";
import { paragraphsOf, useBmw, useBmwFile } from "./bmw-view";
import { useBleed } from "./bmw-widget";
import { startSmoke, type SmokeSource } from "./bmw-smoke";
import type { TalentModel } from "./bmw-talent-model";
import type { Design } from "./bmw-widget";

export type Hub = [
  scale: number,
  x: number,
  y: number,
  sides: [number, number, number, number, number][],
];

const SPELL_KIND = [0, 0, 51, 52, 53, 50];

function Smoke({
  x,
  y,
  w,
  h,
}: Readonly<{ x: number; y: number; w: number; h: number }>) {
  const view = useBmw();
  const source = useBmwFile<SmokeSource>(view.base, "line.json");
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    if (!source || !ref.current) return;
    return startSmoke(ref.current, source);
  }, [source]);
  return (
    <canvas
      ref={ref}
      className="bmw-hw"
      style={{ left: x, top: y, width: w, height: h }}
    />
  );
}

export function TalentHub({
  model,
  v,
  hub,
  hz,
  returned,
  onOpen,
}: Readonly<{
  model: TalentModel;
  v: Design;
  hub: Hub;
  hz?: number;
  returned: number | null;
  onOpen: (tree: number) => void;
}>) {
  const bleed = useBleed();
  const view = useBmw();
  const [aimed, setAimed] = useState<number>(returned ?? -1);
  const [K, sx, sy, sides] = hub;
  const q = (n: number) => n * K;
  const { T, tables } = view;
  const known = [...model.known];
  const mine = (i: number) =>
    known.filter(
      (id) => Math.floor(id / 100) === SPELL_KIND[i] && view.has(`hu${id}`)
    );
  const worn = (i: number) =>
    model.equipped.find(
      (id) => Math.floor(id / 100) === SPELL_KIND[i] && view.has(`hu${id}`)
    );
  const text = tables.hub;
  const group = aimed > 1 ? 1 : 0;
  const on = model.points > 0 ? 1 : 0;

  const icon = (i: number, x: number, y: number) => {
    const ability = i < 2;
    const id = ability ? i + 1 : (worn(i) ?? 0);
    const z = q(ability ? 484 * 0.74 : 434 * 0.6);
    const W = q(ability ? 190 : 176);
    const H = q(200);
    const [used, total] = model.spent(model.trees[i]);
    const ty = H / 2 + q(ability ? 98 : 64);
    const extra = ability ? [] : mine(i);
    const open = ability || extra.length > 0;
    const pip = q(24);
    let rows: number[][] = [];
    if (extra.length >= 2) {
      rows =
        i < 5
          ? [extra]
          : [extra.slice(0, 3), extra.slice(3, 7), extra.slice(7)];
    }
    const name = T(model.trees[i].n);
    const picture = view.url(`hu${id}`);
    return (
      <button
        key={i}
        type="button"
        className={cn("bmw-hb", { ab: ability, at: aimed === i })}
        disabled={!open}
        aria-label={open ? `${name}, ${used} / ${total}` : name}
        style={{ left: x - W / 2, top: y - H / 2, width: W, height: H }}
        onPointerEnter={() => setAimed(i)}
        onPointerLeave={() => setAimed(-1)}
        onFocus={(event) => {
          if (event.target.matches(":focus-visible")) setAimed(i);
        }}
        onBlur={() => setAimed(-1)}
        onClick={() => onOpen(i)}
      >
        {id ? (
          <i
            className="bmw-hi"
            style={{
              left: (W - z) / 2,
              top: (H - z) / 2,
              width: z,
              height: z,
              backgroundImage: `url("${picture}")`,
            }}
          />
        ) : (
          <Mid n="hu0" x={W / 2} y={H / 2} w={z} />
        )}
        <span
          className="bmw-dn"
          style={{ ["--y" as string]: `${q(ability ? 18 : 26)}px` }}
        >
          {open ? (
            <>
              <Mid n="hbn" x={W / 2} y={ty - q(19)} w={q(270)} h={q(100)} />
              <span
                style={{
                  left: -20,
                  right: -20,
                  top: ty - q(30),
                  fontSize: q(48),
                  lineHeight: `${q(60)}px`,
                }}
              >
                {used} / {total}
              </span>
            </>
          ) : null}
          {rows.map((row, line) =>
            row.map((spell, index) => (
              <Mid
                key={spell}
                n={`hd${spell === 5302 ? 1 : 0}${spell === id ? 1 : 0}`}
                x={W / 2 + (index - (row.length - 1) / 2) * pip}
                y={H / 2 + q(175) + line * pip}
                w={q(36)}
              />
            ))
          )}
        </span>
      </button>
    );
  };

  const paragraph = (
    className: string,
    x: number,
    y: number,
    z: number,
    width: number,
    value: string
  ) => (
    <p
      className={className}
      style={{ left: x - width / 2, top: y, width, fontSize: z }}
    >
      {paragraphsOf([value])}
    </p>
  );

  const side = (i: number) => {
    const [cx, ty, iy, by, wd] = sides[i];
    const none = i === 1 && [2, 3, 4, 5].every((k) => !mine(k).length);
    const [title, description] = none ? text.no : text.side[i];
    const lit = aimed >= 0 && group === i;
    return (
      <div key={i} className={cn("bmw-hs", `s${i}`, { lit })}>
        {!none && (
          <Mid
            n={i ? "hbk" : "hba"}
            x={cx}
            y={iy}
            w={q(1116)}
            h={q(512)}
            className="bmw-li"
          />
        )}
        {paragraph("bmw-ht", cx, ty, q(64), wd, T(title))}
        {paragraph("bmw-hd", cx, ty + q(92), hz || q(48), wd, T(description))}
        {!none &&
          (i ? [2, 3, 4, 5] : [0, 1]).map((k, j) =>
            icon(
              k,
              cx + q(i ? j * 200 - 300 : j * 292 - 146),
              iy - q(i ? 0 : 12)
            )
          )}
        <div className="bmw-hf" style={{ ["--y" as string]: `${-q(49)}px` }}>
          {lit && (
            <>
              {paragraph(
                "bmw-ht",
                cx,
                by,
                hz ? 17 : q(56),
                wd,
                T(text.type[aimed][0])
              )}
              {paragraph(
                "bmw-hd",
                cx,
                by + (hz ? 21 : 27),
                hz || q(44),
                wd,
                T(text.type[aimed][1])
              )}
            </>
          )}
        </div>
      </div>
    );
  };

  const glow = (name: string, size: number, sheetName: string) => (
    <i
      className={cn("bmw-gx", name)}
      style={{
        left: sx - q(size) / 2,
        top: sy - q(size) / 2,
        width: q(size),
        height: q(size),
        backgroundImage: `var(--fx-hb${sheetName})`,
      }}
    />
  );

  return (
    <div
      className={cn("bmw-hold", {
        l: aimed >= 0 && !group,
        r: aimed >= 0 && group,
        sh: returned !== null,
      })}
    >
      {["", "l", "r"].map((d) => (
        <img
          key={d}
          className={cn("bmw-bh", d)}
          src={view.url(`bg_hub${d}`)}
          alt=""
          style={{
            left: -bleed.x,
            top: -bleed.y,
            width: v.w + 2 * bleed.x,
            height: v.h + 2 * bleed.y,
          }}
        />
      ))}
      <div className="bmw-hm">
        <Smoke
          x={sx - q(200)}
          y={sy + q(220)}
          w={q(400)}
          h={Math.max(q(1044), (v.h + bleed.y - sy - q(220)) / 0.773)}
        />
        <Mid n={`hbs${on}`} x={sx} y={sy} w={q(1024)} />
        {glow("bmw-hl2", 1100, String(on))}
        <p
          className="bmw-hc"
          style={{
            left: sx - 100,
            top: sy - q(200),
            width: 200,
            fontSize: hz ? 14 : q(46),
          }}
        >
          {T(text.sp)}
        </p>
        <b
          className={cn("bmw-hn", { on })}
          style={{
            left: sx - 60,
            top: sy - q(2) - q(48),
            fontSize: q(72),
            lineHeight: `${q(96)}px`,
          }}
        >
          {view.nf(model.points)}
        </b>
        {view.has("spk") && (
          <i
            className={cn("bmw-hk", { on })}
            style={{
              left: sx - q(42),
              top: sy + q(92),
              width: q(84),
              height: q(84),
              mask: `url("${view.url("spk")}") 0 0 / 100% 100%`,
            }}
          />
        )}
      </div>
      {sides.map((_, i) => side(i))}
    </div>
  );
}
