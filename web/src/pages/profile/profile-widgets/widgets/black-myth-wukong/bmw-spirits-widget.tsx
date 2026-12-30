import { createBmwWidget, Pane, type CardProps } from "./bmw-widget";
import {
  ArrowKeys,
  Background,
  CountText,
  Detail,
  Head,
  ItemBox,
  Mid,
  ScrollBox,
  Txt,
  useOffset,
  usePicks,
} from "./bmw-parts";
import { list, num, record, useBmw, type BmwView } from "./bmw-view";
import type { BmwTables } from "./bmw-types";

interface SpiritDesign {
  x?: number;
  y?: number;
  c?: number;
  z?: number;
  g?: number;
  gh?: number;
  cap?: number;
  count?: number;
  d?: [number, number, number, number, { z: number; ic: number }];
}

interface Spirit {
  id: number;
  baseId?: number;
  rank?: number;
}

const baseOf = (spirit: Spirit) => spirit.baseId || 8000 + (spirit.id % 100);

const ownedSpirits = (data: Record<string, unknown>) =>
  list<Spirit>(record(data.spirits).list);

const gotSpirits = (data: Record<string, unknown>, tables: BmwTables) => {
  const owned = new Set(ownedSpirits(data).map(baseOf));
  return tables.spo.filter((id) => owned.has(id));
};

const spiritItem = (view: BmwView, spirit: Spirit | undefined) =>
  spirit &&
  (view.item(spirit.id) ??
    view.item(spirit.baseId) ??
    view.item(8000 + (spirit.id % 100)));

function SpiritsCard({ data, v }: Readonly<CardProps<SpiritDesign>>) {
  const view = useBmw();
  const offset = useOffset();
  const owned = ownedSpirits(data);
  const by = new Map(owned.map((spirit) => [baseOf(spirit), spirit]));
  const all = view.tables.spo;
  const got = gotSpirits(data, view.tables);
  const equipped = num(record(data.loadout).spirit);
  const equippedEntry = owned.find((spirit) => spirit.id === equipped);
  let equippedBase = 0;
  if (equipped) {
    equippedBase = equippedEntry
      ? baseOf(equippedEntry)
      : 8000 + (equipped % 100);
  }
  const first = got.includes(equippedBase) ? equippedBase : got[0];
  const { selected, popped, pick, onKeyDown } = usePicks(first, (id) =>
    by.has(id)
  );

  if (v.count) {
    const item =
      spiritItem(view, equippedEntry) ?? spiritItem(view, by.get(first));
    return (
      <>
        <Background n="bg_inv" />
        <Pane>
          {item?.i ? (
            <Mid
              n={`i${item.i}`}
              x={v.w - 88 - 206 * offset(item)}
              y={v.h / 2 + 4}
              w={206}
            />
          ) : null}
          <CountText
            title={view.w("spirit")}
            value={owned.length}
            total={all.length}
          />
        </Pane>
      </>
    );
  }

  const order = [
    ...got.filter((id) => id === equippedBase),
    ...got.filter((id) => id !== equippedBase),
    ...all.filter((id) => !by.has(id)),
  ];
  const { x = 0, y = 0, c = 8, z = 56, g = 8, gh = 300 } = v;
  const s = z / 154;
  const P = z + g;
  const rows = Math.ceil(order.length / c);
  const chosen = by.get(selected);
  const item = spiritItem(view, chosen) ?? view.item(selected);

  return (
    <>
      <Background n="bg_inv" />
      <Pane>
        <Head text={view.w("spirit")} x={x + 6} y={y - 32} w={220} z={19} />
        <Txt
          x={x + c * P - 94}
          y={y - 31}
          w={96}
          z={18}
          className="bmw-r bmw-gold"
        >
          {owned.length} / {all.length}
        </Txt>
        <ScrollBox style={{ left: x, top: y, width: c * P + 10, height: gh }}>
          <ArrowKeys label={view.w("spirit")} onKeyDown={onKeyDown}>
            <div style={{ height: rows * P + 8 }} />
            {order.map((id, index) => (
              <ItemBox
                key={id}
                wide={false}
                item={by.has(id) ? view.item(id) : undefined}
                part="spirit"
                x={(index % c) * P + 6}
                y={Math.floor(index / c) * P + 6}
                s={s}
                button={by.has(id)}
                pressed={id === selected}
                popped={id === popped}
                rank={by.get(id)?.rank}
                onPick={() => pick(id)}
              />
            ))}
          </ArrowKeys>
        </ScrollBox>
        {v.d ? (
          <Detail
            item={item}
            x={v.d[0]}
            y={v.d[1]}
            w={v.d[2]}
            h={v.d[3]}
            z={v.d[4].z}
            icon={v.d[4].ic}
            resetKey={selected}
          />
        ) : (
          <div
            className="bmw-cap"
            style={{ left: x, top: v.cap, width: v.w - 2 * x }}
          >
            {item && (
              <>
                <b>{view.T(item.n)}</b>
                <span className={`bmw-k${item.t}`}>{view.w(`t${item.t}`)}</span>
              </>
            )}
          </div>
        )}
      </Pane>
    </>
  );
}

export const BmwSpiritsWidget = createBmwWidget<SpiritDesign>({
  type: "g_bmw_spirits",
  variants: {
    "4x3": {
      w: 1152,
      h: 536,
      x: 20,
      y: 48,
      c: 10,
      z: 68,
      g: 10,
      gh: 476,
      d: [824, 44, 306, 472, { z: 17, ic: 150 }],
    },
    "3x2": {
      w: 860,
      h: 352,
      x: 18,
      y: 44,
      c: 8,
      z: 56,
      g: 8,
      gh: 296,
      d: [560, 34, 280, 302, { z: 15, ic: 84 }],
    },
    "2x2": {
      w: 568,
      h: 352,
      x: 20,
      y: 44,
      c: 8,
      z: 57,
      g: 8,
      gh: 262,
      cap: 314,
    },
    "1x1": { w: 276, h: 168, count: 1 },
  },
  tall: (height) => ({
    w: 400,
    h: height,
    tall: true,
    x: 14,
    y: 44,
    c: 5,
    z: 66,
    g: 8,
    gh: height - 88,
    cap: height - 34,
  }),
  empty: {
    icon: "tab7",
    title: "widget_bmw_spirits_empty",
    hint: "widget_bmw_spirits_empty_hint",
    background: "bg_inv",
  },
  isEmpty: (data, tables) => gotSpirits(data, tables).length === 0,
  Card: SpiritsCard,
});
