import cn from "classnames";
import { createBmwWidget, Pane, type CardProps } from "./bmw-widget";
import {
  ArrowKeys,
  Background,
  Detail,
  HexBox,
  ItemBox,
  Mid,
  usePicks,
} from "./bmw-parts";
import { list, num, record, useBmw } from "./bmw-view";

interface EquipDesign {
  s: number;
  x: number;
  y: number;
  gx: number;
  gy: number;
  g2?: number;
  bs?: number;
  bg: number;
  sg?: number;
  hz?: number;
  lv?: number;
  nm?: number;
  d?: [number, number, number, number, { z: number; ic: number }];
  cap?: number;
  one?: number;
  line?: number;
  still?: number;
}

const ROWS = [
  ["weapon", "vessel", "spirit"],
  ["head", "body", "arms", "legs"],
];
const SPELL_ORDER = [52, 53, 51, 50];
const DETAIL_MIN_HEIGHT = 560;

const pad = (values: number[], length: number) =>
  Array.from(
    { length: Math.max(length, values.length) },
    (_, index) => values[index]
  );

function EquipCard({ data, v }: Readonly<CardProps<EquipDesign>>) {
  const view = useBmw();
  const lo = record(data.loadout);
  const spirit = record(data.spirit);
  const worn = (slot: string) => {
    if (slot !== "spirit") return view.item(lo[slot]);
    return (
      view.item(lo.spirit) ??
      view.item(spirit.baseId) ??
      (lo.spirit ? view.item(8000 + (num(lo.spirit) % 100)) : undefined)
    );
  };
  const first = worn("weapon")
    ? "weapon"
    : (Object.keys(lo).find((slot) => worn(slot)) ?? "");
  const curios = pad(list<number>(lo.curios), 2);
  const soaks = pad(
    list<number>(lo.soaks),
    (view.item(lo.drink) as { so?: number } | undefined)?.so ?? 0
  );
  const spellIds: Record<string, number | undefined> = {};
  SPELL_ORDER.forEach((kind, index) => {
    spellIds[`h${index}`] = list<number>(lo.spells).find(
      (spell) => Math.floor(spell / 100) === kind
    );
  });
  const itemOf = (key: string) => {
    const index = Number(key.slice(1));
    if (key in spellIds) return view.item(spellIds[key]);
    if (key === `c${index}`) return view.item(curios[index]);
    if (key === `s${index}`) return view.item(soaks[index]);
    return worn(key);
  };
  const { selected, popped, pick, onKeyDown } = usePicks<string>(first, (key) =>
    Boolean(itemOf(key))
  );

  const { s, x: x0, gx } = v;
  const W = 286 * s;
  const H = 206 * s;
  const B = 154 * s * (v.bs ?? 1);
  const top = 4 * W + 3 * gx;
  let y = v.y;

  const box = (
    wide: boolean,
    item: ReturnType<typeof view.item>,
    part: string,
    key: string,
    [x, by, scale]: [number, number, number],
    rank?: number
  ) => (
    <ItemBox
      key={key}
      wide={wide}
      item={item}
      part={part}
      x={x}
      y={by}
      s={scale}
      rank={rank}
      button={!v.still && Boolean(item)}
      pressed={key === selected}
      popped={key === popped}
      onPick={() => pick(key)}
    />
  );

  const rows = v.line ? [[...ROWS[0], ...ROWS[1]]] : ROWS;
  const nodes = rows.map((row, rowIndex) => {
    const rowY = y;
    y += H + v.gy;
    return (
      <div key={row[0]}>
        {row.map((slot, index) => {
          const item = worn(slot);
          const isSpirit = slot === "spirit";
          if (isSpirit && !item && record(data.unlocks).spirits === false) {
            return null;
          }
          return box(
            true,
            item,
            slot,
            slot,
            [x0 + index * (W + gx), rowY, s],
            isSpirit && item ? num(spirit.rank) : undefined
          );
        })}
        {rowIndex === 0 && v.lv ? (
          <>
            <Mid
              n="lvl"
              x={x0 + 3 * (W + gx) + W / 2}
              y={rowY + H / 2}
              w={H * 1.32}
            />
            <div
              className="bmw-t bmw-c bmw-gold"
              style={{
                left: x0 + 3 * (W + gx) + W / 2 - 50,
                top: rowY + H / 2 - H * 0.16,
                width: 100,
                fontSize: H * 0.27,
              }}
            >
              {view.nf(data.level)}
            </div>
          </>
        ) : null}
      </div>
    );
  });

  const bs = s * (v.bs ?? 1);
  const nc = curios.length;
  const sg = v.sg ?? 10;
  const hz = v.hz ?? B * 0.92;
  const all = nc + 2 + soaks.length;
  const one = Boolean(v.line || v.one);
  const R = v.line ? v.w - 2 * x0 : top;
  const cp = one
    ? (R - sg - B) / (all - 1)
    : Math.min(B + v.bg, (R - 3.85 * hz - sg) / nc);
  const bc = Math.min(B, cp - 4);
  const cs = bc / 154;
  const cy0 = (B - bc) / 2;
  const spx = x0 + nc * cp + sg;

  const gourd = (by: number, x: number, pitch: number, scale: number) => (
    <>
      {box(false, view.item(lo.gourd), "gourd", "gourd", [x, by, scale])}
      {box(false, view.item(lo.drink), "drink", "drink", [
        x + pitch,
        by,
        scale,
      ])}
      {soaks.map((id, index) =>
        box(false, view.item(id), "soak", `s${index}`, [
          x + (2 + index) * pitch,
          by,
          scale,
        ])
      )}
    </>
  );

  const curioY = y;
  const rowY2 = curioY + B + (v.g2 || v.gy);
  const lower = (
    <>
      {curios.map((id, index) =>
        box(false, view.item(id), "curio", `c${index}`, [
          x0 + index * cp,
          curioY + cy0,
          cs,
        ])
      )}
      {one ? (
        gourd(curioY + cy0, spx, cp, cs)
      ) : (
        <>
          {Object.keys(spellIds).map((key, index) => {
            const item = itemOf(key);
            return (
              <HexBox
                key={key}
                item={item}
                x={spx + (index * (x0 + R - spx - hz)) / 3}
                y={curioY + (B - hz) / 2}
                z={hz}
                button={Boolean(item)}
                pressed={selected === key}
                popped={popped === key}
                onPick={() => pick(key)}
              />
            );
          })}
          {gourd(rowY2, x0, (R - B) / (1 + soaks.length), bs)}
        </>
      )}
    </>
  );

  const chosen = itemOf(selected);
  const res = v.line ? null : (
    <div
      className="bmw-res"
      style={{
        left: x0 + top - (v.lv ? W / 2 + 110 : 220),
        top: v.y - 29,
        width: 220,
        justifyContent: v.lv ? "center" : undefined,
      }}
    >
      {view.has("wil") && <img src={view.url("wil")} alt={view.w("will")} />}
      <span>{view.nf(data.will)}</span>
      {view.has("spk") && <img src={view.url("spk")} alt={view.cw("spk")} />}
      <span>{view.nf(record(data.sparks).unspent)}</span>
    </div>
  );

  return (
    <>
      <Background n="bg_gear" />
      <Pane>
        {v.still ? (
          <>
            {nodes}
            {lower}
          </>
        ) : (
          <ArrowKeys
            label={view.t("widget_g_bmw_equip_name")}
            onKeyDown={onKeyDown}
          >
            {nodes}
            {lower}
          </ArrowKeys>
        )}
        {v.nm ? (
          <div
            className="bmw-nm1"
            style={{ left: x0, top: v.y - 30, width: top - 190 }}
          >
            {view.T(chosen?.n)}
          </div>
        ) : null}
        {res}
        {v.d && (
          <Detail
            item={chosen}
            id={spellIds[selected]}
            spell={selected in spellIds}
            x={v.d[0]}
            y={v.d[1]}
            w={v.d[2]}
            h={v.d[3]}
            z={v.d[4].z}
            icon={v.d[4].ic}
            resetKey={selected}
            worn={(set) =>
              Object.values(lo).filter(
                (id) => typeof id === "number" && view.item(id)?.s === set
              ).length
            }
          />
        )}
        {!v.d && v.cap ? (
          <div
            className="bmw-cap"
            style={{ left: v.x, top: v.cap, width: v.w - 2 * v.x }}
          >
            {chosen && (
              <>
                <b>{view.T(chosen.n)}</b>
                <span className={cn(`bmw-k${chosen.t}`)}>
                  {view.w(`t${chosen.t}`)}
                </span>
              </>
            )}
          </div>
        ) : null}
      </Pane>
    </>
  );
}

export const BmwEquipWidget = createBmwWidget<EquipDesign>({
  type: "g_bmw_equip",
  variants: {
    "4x3": {
      w: 1152,
      h: 536,
      s: 0.5,
      x: 24,
      y: 50,
      gx: 14,
      gy: 32,
      g2: 24,
      bs: 1,
      bg: 13,
      sg: 14,
      hz: 70,
      lv: 1,
      nm: 1,
      d: [664, 40, 466, 480, { z: 17.5, ic: 108 }],
    },
    "3x2": {
      w: 860,
      h: 352,
      s: 0.355,
      x: 22,
      y: 38,
      nm: 1,
      gx: 15,
      gy: 21,
      g2: 9,
      bs: 1,
      bg: 11,
      sg: 12,
      hz: 54,
      lv: 1,
      d: [514, 34, 326, 302, { z: 15, ic: 68 }],
    },
    "2x2": {
      w: 568,
      h: 352,
      s: 0.41,
      x: 20,
      y: 38,
      gx: 20,
      gy: 21,
      bs: 0.83,
      bg: 13,
      sg: 16,
      one: 1,
      lv: 1,
      cap: 312,
    },
    "2x1": {
      w: 568,
      h: 168,
      s: 0.252,
      x: 15,
      y: 38,
      gx: 5.6,
      gy: 17,
      bs: 1.33,
      bg: 10,
      sg: 22,
      line: 1,
      still: 1,
    },
  },
  tall: (height) => ({
    w: 400,
    h: height,
    tall: true,
    s: 0.308,
    x: 14,
    y: 34,
    gx: 8,
    gy: 12,
    bs: 0.78,
    bg: 8,
    sg: 8,
    one: 1,
    ...(height < DETAIL_MIN_HEIGHT
      ? { cap: height - 34 }
      : { d: [12, 236, 376, height - 248, { z: 15, ic: 68 }] }),
  }),
  empty: {
    icon: "tab2",
    title: "widget_bmw_equip_empty",
    hint: "widget_bmw_equip_empty_hint",
    background: "bg_gear",
  },
  isEmpty: (data) => Object.keys(record(data.loadout)).length === 0,
  Card: EquipCard,
});
