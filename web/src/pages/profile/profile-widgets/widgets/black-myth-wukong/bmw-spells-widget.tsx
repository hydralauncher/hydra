import { useState } from "react";
import cn from "classnames";
import { createBmwWidget, Pane, type CardProps } from "./bmw-widget";
import {
  ArrowKeys,
  Background,
  Detail,
  HexBox,
  Txt,
  usePicks,
} from "./bmw-parts";
import { list, record, useBmw } from "./bmw-view";
import type { BmwTables } from "./bmw-types";

interface SpellDesign {
  z: number;
  y?: number;
  cols?: number;
  d?: [number, number, number, number, { z: number; ic: number }];
}

const HEX_TOP = 32;
const TEXT_GAP = 7;

const spellsOf = (data: Record<string, unknown>, tables: BmwTables) =>
  list<number>(record(data.loadout).spells).filter((id) => tables.items[id]);

function SpellsCard({ data, v }: Readonly<CardProps<SpellDesign>>) {
  const view = useBmw();
  const spells = spellsOf(data, view.tables);
  const { selected, popped, pick, onKeyDown } = usePicks(spells[0], (id) =>
    spells.includes(id)
  );
  const [aimed, setAimed] = useState<number | null>(null);
  const items = new Map(
    spells.map((id) => {
      const item = view.item(id)!;
      return [id, { ...item, t: item.t || 1 }];
    })
  );
  const z = v.z;
  const hexTop = v.y ?? HEX_TOP;

  if (!v.d) {
    const cols = v.cols ?? spells.length;
    const c = (v.w - 40) / cols;
    const rowHeight = v.h / Math.ceil(spells.length / cols);
    return (
      <>
        <Background n="bg_talent" />
        <Pane>
          {spells.map((id, index) => {
            const item = items.get(id)!;
            const x = 20 + c * (index % cols);
            const top = v.tall ? Math.floor(index / cols) * rowHeight : 0;
            return (
              <div
                key={id}
                className={cn("bmw-sx", { at: aimed === id })}
                style={{ left: x, top, width: c, height: rowHeight }}
                onPointerEnter={() => setAimed(id)}
                onPointerLeave={() => setAimed(null)}
                onFocus={() => setAimed(id)}
                onBlur={() => setAimed(null)}
              >
                <HexBox item={item} x={(c - z) / 2} y={hexTop} z={z} hover />
                <Txt
                  x={2}
                  y={hexTop + z + TEXT_GAP}
                  w={c - 4}
                  z={14.5}
                  className="bmw-c bmw-two bmw-sn"
                >
                  {view.T(item.n)}
                </Txt>
                <Txt
                  x={20 - x}
                  y={hexTop + z + TEXT_GAP}
                  w={v.w - 40}
                  z={14}
                  className="bmw-c bmw-two bmw-sd"
                >
                  <b className="bmw-gold">{view.T(item.n)}</b> ·{" "}
                  {view.T(item.fx ?? item.br ?? item.n)}
                </Txt>
              </div>
            );
          })}
        </Pane>
      </>
    );
  }

  const [dx, dy, dw, dh, detail] = v.d;
  return (
    <>
      <Background n="bg_talent" />
      <Pane>
        <ArrowKeys
          label={view.t("widget_g_bmw_spells_name")}
          onKeyDown={onKeyDown}
        >
          {spells.map((id, index) => (
            <HexBox
              key={id}
              item={items.get(id)}
              x={(index % 2) * (z + 12) + 26}
              y={(v.h - 2 * z - 14) / 2 + Math.floor(index / 2) * (z + 14)}
              z={z}
              button
              pressed={selected === id}
              popped={popped === id}
              onPick={() => pick(id)}
            />
          ))}
        </ArrowKeys>
        <Detail
          item={items.get(selected)}
          id={selected}
          spell
          x={dx}
          y={dy}
          w={dw}
          h={dh}
          z={detail.z}
          icon={detail.ic}
          resetKey={selected}
        />
      </Pane>
    </>
  );
}

export const BmwSpellsWidget = createBmwWidget<SpellDesign>({
  type: "g_bmw_spells",
  variants: {
    "2x2": {
      w: 568,
      h: 352,
      z: 98,
      d: [262, 36, 282, 296, { z: 15.5, ic: 60 }],
    },
    "2x1": { w: 568, h: 168, z: 82, y: 32 },
  },
  tall: (height) => ({
    w: 400,
    h: height,
    tall: true,
    z: 90,
    y: 14,
    cols: 2,
  }),
  empty: {
    icon: "hex",
    title: "widget_bmw_spells_empty",
    hint: "widget_bmw_spells_empty_hint",
    background: "bg_talent",
  },
  isEmpty: (data, tables) => spellsOf(data, tables).length === 0,
  Card: SpellsCard,
});
