import cn from "classnames";
import { createBmwWidget, Pane, type CardProps } from "./bmw-widget";
import { ArrowKeys, Background, Mid, Pic, usePicks } from "./bmw-parts";
import { list, paragraphsOf, useBmw } from "./bmw-view";
import type { BmwTables } from "./bmw-types";

interface RelicDesign {
  k: number;
  at: [number, number];
  d: [number, number, number, number];
  sm?: number;
}

interface Relic {
  id: number;
  nodes?: { id: number; active: boolean }[];
}

const WHEEL: [number, number][] = [
  [0, -360],
  [342, -111],
  [212, 291],
  [-212, 291],
  [-342, -111],
  [0, 0],
];

/* Design units: the wheel with its relics, its centre from the top, and the relic's talents. */
const WHEEL_HEIGHT = 887;
const WHEEL_TOP = 478;
const DETAIL_HEIGHT = 230;
const MAX_WHEEL_ROOM = 250;
const MAX_WHEEL_SCALE = 0.3;

const relicIds = (tables: BmwTables) => Object.keys(tables.relics).map(Number);

function RelicsCard({ data, v }: Readonly<CardProps<RelicDesign>>) {
  const view = useBmw();
  const { tables, T } = view;
  const ids = relicIds(tables);
  const by = new Map(list<Relic>(data.relics).map((r) => [r.id, r]));
  const { selected, popped, pick, onKeyDown } = usePicks(
    ids.find((id) => by.has(id))!,
    (id) => by.has(id)
  );
  const { k } = v;
  const [cx, cy] = v.at;
  const [x, y, w, h] = v.d;
  const relic = tables.relics[selected];
  const owned = by.get(selected);

  return (
    <>
      <Background n="bg_talent" />
      <Pane>
        <Mid
          n="genqibg"
          x={cx + 77.6 * k}
          y={cy - 20 * k}
          w={1201 * k}
          h={1329 * k}
        />
        <ArrowKeys
          label={view.t("widget_g_bmw_relics_name")}
          onKeyDown={onKeyDown}
        >
          {ids.map((id, i) => {
            const got = by.has(id);
            const z = 236 * k;
            return (
              <button
                key={id}
                type="button"
                className={cn("bmw-rl", { got, pk: popped === id })}
                disabled={!got}
                aria-pressed={id === selected}
                aria-label={got ? T(tables.relics[id].n) : view.w("relicno")}
                style={{
                  left: cx + WHEEL[i][0] * k - z / 2,
                  top: cy + WHEEL[i][1] * k - z / 2,
                  width: z,
                  height: z,
                }}
                onClick={() => pick(id)}
              >
                <Mid n="genqi_rbgd" x={z / 2} y={z / 2} w={z} />
                {got && (
                  <span className="bmw-on">
                    <Mid n="genqi_rbgw" x={z / 2} y={z / 2} w={z} />
                  </span>
                )}
                <Mid
                  n={`genqi_${i + 1}`}
                  x={z / 2}
                  y={z / 2}
                  w={z * 0.66}
                  className={got ? "bmw-gl" : "bmw-dim"}
                />
              </button>
            );
          })}
        </ArrowKeys>
        <div
          key={selected}
          className={cn("bmw-rd-box", { in: popped !== null })}
        >
          <div
            className="bmw-rd"
            style={{ left: x, top: y, width: w, height: h }}
          >
            <h3>{T(relic.n)}</h3>
            {!v.sm && (
              <small>
                {paragraphsOf([
                  T(tables.tal[relic.pas]?.d?.[0] ?? relic.ty),
                ]).replaceAll("\n", " ")}
              </small>
            )}
            {view.has("line") && (
              <img className="bmw-ln" src={view.url("line")} alt="" />
            )}
            {relic.nodes.map((node, i) => {
              const on = Boolean(
                owned?.nodes?.find((entry) => entry.id === node)?.active
              );
              const talent = tables.tal[node];
              return (
                <div key={node} className={cn("bmw-rn", { "bmw-x": !on })}>
                  <i>
                    <Pic
                      n={on ? "genqi_tfactive" : "genqi_rbgd"}
                      x={on ? -16 : 0}
                      y={on ? -16 : 0}
                      w={on ? 78 : 46}
                      h={on ? 78 : 46}
                    />
                    <Mid
                      n={`dstf${ids.indexOf(selected) * 3 + i + 1}`}
                      x={23}
                      y={23}
                      w={32}
                      className={on ? "bmw-bk" : undefined}
                    />
                  </i>
                  <div>
                    <b>{T(talent?.n)}</b>
                    {!v.sm && (
                      <p>{paragraphsOf([T(talent?.d?.[0] ?? undefined)])}</p>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      </Pane>
    </>
  );
}

export const BmwRelicsWidget = createBmwWidget<RelicDesign>({
  type: "g_bmw_relics",
  variants: {
    "3x2": {
      w: 860,
      h: 352,
      k: 0.355,
      at: [190, 184],
      d: [396, 40, 440, 300],
    },
    "2x2": {
      w: 568,
      h: 352,
      k: 0.355,
      at: [178, 184],
      sm: 1,
      d: [352, 44, 206, 290],
    },
  },
  tall: (height) => {
    const room = Math.min(height - DETAIL_HEIGHT, MAX_WHEEL_ROOM);
    const k = Math.min(MAX_WHEEL_SCALE, room / WHEEL_HEIGHT);
    return {
      w: 400,
      h: height,
      tall: true,
      k,
      at: [200, WHEEL_TOP * k],
      sm: 1,
      d: [24, room, 352, height - room - 4],
    };
  },
  empty: {
    icon: "genqibg",
    title: "widget_bmw_relics_empty",
    hint: "widget_bmw_relics_empty_hint",
    background: "bg_talent",
  },
  isEmpty: (data, tables) => {
    const owned = new Set(list<Relic>(data.relics).map((r) => r.id));
    return !relicIds(tables).some((id) => owned.has(id));
  },
  Card: RelicsCard,
});
