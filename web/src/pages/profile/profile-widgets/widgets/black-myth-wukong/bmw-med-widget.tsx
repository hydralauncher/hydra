import { useEffect, useState } from "react";
import cn from "classnames";
import { createBmwWidget, Pane, type CardProps } from "./bmw-widget";
import {
  ArrowKeys,
  Background,
  Head,
  Mid,
  ScrollBox,
  Txt,
  bg,
  usePicks,
} from "./bmw-parts";
import { list, useBmw } from "./bmw-view";
import type { BmwTables } from "./bmw-types";

interface MedDesign {
  x: number;
  y: number;
  c: number;
  cw: number;
  chh: number;
  d?: [number, number, number, number];
  cap?: number;
  nh?: number;
  scroll?: number;
}

const GRID_GAP = 6;

const visited = (data: Record<string, unknown>, tables: BmwTables) => {
  const got = new Set(
    list<{ id: number }>(data.meditationSpots).map((m) => m.id)
  );
  return tables.medo.filter((id) => got.has(id));
};

function Picture({
  selected,
  box: [left, top, width, height],
}: Readonly<{ selected: number; box: NonNullable<MedDesign["d"]> }>) {
  const { tables, T, url } = useBmw();
  const [shown, setShown] = useState(selected);
  const next = url(`mb${selected}`);
  useEffect(() => {
    let cancelled = false;
    const image = new Image();
    image.src = next;
    const show = () => {
      if (!cancelled) setShown(selected);
    };
    image.decode().then(show, show);
    return () => {
      cancelled = true;
    };
  }, [next, selected]);
  const spot = tables.med[shown];
  return (
    <div
      className="bmw-mb"
      style={{ left, top, width, height, ...bg(url(`mb${shown}`)) }}
    >
      <div>
        <b>{T(spot.n)}</b>
        <span>{T(tables.chap[spot.c]?.p)}</span>
      </div>
    </div>
  );
}

function MedCard({ data, v }: Readonly<CardProps<MedDesign>>) {
  const view = useBmw();
  const { tables, T } = view;
  const all = tables.medo;
  const got = visited(data, tables);
  const has = new Set(got);
  const { selected, popped, pick, onKeyDown } = usePicks(got.at(-1)!, (id) =>
    has.has(id)
  );
  const P = v.cw + GRID_GAP;
  const Q = v.chh + GRID_GAP;
  const spot = tables.med[selected];

  const cells = all.map((id, n) => {
    const style = {
      left: (v.scroll ? 0 : v.x) + (n % v.c) * P,
      top: (v.scroll ? 0 : v.y) + Math.floor(n / v.c) * Q,
      width: v.cw,
      height: v.chh,
    };
    return has.has(id) ? (
      <button
        key={id}
        type="button"
        className={cn("bmw-md", { pk: popped === id })}
        aria-pressed={id === selected}
        aria-label={T(tables.med[id].n)}
        style={{ ...style, ...bg(view.url(`m${id}`)) }}
        onClick={() => pick(id)}
      />
    ) : (
      <div
        key={id}
        className="bmw-md bmw-no"
        role="img"
        aria-label={view.t("widget_bmw_unknown")}
        style={style}
      >
        <Mid n="slot" x={v.cw / 2} y={v.chh / 2} w={34} />
      </div>
    );
  });

  return (
    <>
      <Background n="bg_inv" />
      <Pane>
        {!v.nh && (
          <>
            <Head
              text={view.w("med")}
              x={v.x + 4}
              y={v.y - 31}
              w={260}
              z={18}
            />
            <Txt
              x={v.x + v.c * P - 106}
              y={v.y - 30}
              w={100}
              z={17}
              className="bmw-r bmw-gold"
            >
              {got.length} / {all.length}
            </Txt>
          </>
        )}
        <ArrowKeys label={view.w("med")} onKeyDown={onKeyDown}>
          {v.scroll ? (
            <ScrollBox
              style={{ left: v.x, top: v.y, width: v.c * P, height: v.scroll }}
            >
              <div style={{ height: Math.ceil(all.length / v.c) * Q }} />
              {cells}
            </ScrollBox>
          ) : (
            cells
          )}
        </ArrowKeys>
        {v.d ? (
          <Picture selected={selected} box={v.d} />
        ) : (
          <div
            className="bmw-cap"
            style={{ left: v.x, top: v.cap, width: v.w - 2 * v.x }}
          >
            <b>{T(spot.n)}</b>
          </div>
        )}
      </Pane>
    </>
  );
}

export const BmwMedWidget = createBmwWidget<MedDesign>({
  type: "g_bmw_med",
  variants: {
    "4x2": {
      w: 1152,
      h: 352,
      x: 20,
      y: 46,
      c: 6,
      cw: 90,
      chh: 68,
      d: [614, 0, 538, 352],
    },
    "2x2": { w: 568, h: 352, x: 19, y: 44, c: 6, cw: 83, chh: 60, cap: 314 },
  },
  tall: (height) => ({
    w: 400,
    h: height,
    tall: true,
    x: 17,
    y: 44,
    c: 4,
    cw: 87,
    chh: 64,
    cap: height - 34,
    scroll: height - 88,
  }),
  empty: {
    icon: "slot",
    title: "widget_bmw_med_empty",
    hint: "widget_bmw_med_empty_hint",
    background: "bg_inv",
  },
  isEmpty: (data, tables) => visited(data, tables).length === 0,
  Card: MedCard,
});
