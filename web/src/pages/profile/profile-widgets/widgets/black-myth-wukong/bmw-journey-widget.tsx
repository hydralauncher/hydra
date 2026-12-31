import cn from "classnames";
import { createBmwWidget, Pane, type CardProps } from "./bmw-widget";
import { ShrinkToFitLine, Pic, Txt, bg } from "./bmw-parts";
import {
  chapterId,
  list,
  num,
  playtimeLabel,
  record,
  useBmw,
} from "./bmw-view";

const NAME_LINE_HEIGHT = 1.3;

interface JourneyDesign {
  ch?: number;
  low?: number;
  now?: number;
  y?: number;
  z?: number;
  cz?: number;
  b?: number;
  cols?: number;
}

function JourneyCard({ data, v }: Readonly<CardProps<JourneyDesign>>) {
  const view = useBmw();
  const { tables, T } = view;
  const current = chapterId(data.chapter);
  const ng = num(data.ngPlusCycle);
  const chapters = Object.keys(tables.chap).map(Number);
  const rewarded = ng
    ? chapters.map((n) => n / 10)
    : list<number>(record(data.chapter).rewarded);
  const times = new Map(
    list<{ id: number; seconds: number }>(data.chapterTimes).map((c) => [
      c.id,
      c.seconds,
    ])
  );
  const deaths = new Map(
    list<{ id: number; count: number }>(record(data.deaths).byChapter).map(
      (c) => [c.id, c.count]
    )
  );
  const lit = new Set(
    list<number>(data.shrineIds).map((id) => tables.twin[id] ?? id)
  );
  const stats = (n: number): [string, string][] => {
    const all = tables.seen.filter((id) => tables.shr[id]?.c === n);
    const rows: [string, string][] = [
      [view.t("widget_bmw_time"), playtimeLabel(times.get(n), view)],
      [view.t("widget_bmw_deaths"), view.nf(deaths.get(n))],
      [
        view.t("widget_bmw_shrines"),
        `${all.filter((id) => lit.has(id)).length} / ${all.length}`,
      ],
    ];
    return rows.slice(ng && !times.has(n) && n !== current ? 2 : 0);
  };
  const part = (n: number) =>
    T(tables.chap[n].p) +
    (ng && (times.has(n) || n === current)
      ? ` · ${view.w("cycles").replace("{0}", String(ng))}`
      : "");

  if (v.now) {
    const { y = 30, z = 24, cz = 1 } = v;
    return (
      <>
        <div className="bmw-art" style={bg(view.url(`mural${current}w`))} />
        <div className={v.b ? "bmw-shadeJ" : "bmw-shadeL"} />
        <Pane>
          <Pic
            n={`ct${current}`}
            x={v.w - 128}
            y={20}
            w={118 * cz}
            h={236 * cz}
          />
          <Txt x={24} y={y} w={330} z={16} className="bmw-gold">
            {part(current)}
          </Txt>
          <ShrinkToFitLine x={24} y={y + 20} w={v.w - 150} z={z}>
            {T(tables.chap[current].n)}
          </ShrinkToFitLine>
          <dl
            className="bmw-st3"
            style={{
              left: 24,
              top: y + 30 + z * NAME_LINE_HEIGHT,
              width: v.w - 170,
            }}
          >
            {stats(current).map(([label, value]) => (
              <div key={label}>
                <dt>{label}</dt>
                <dd>{value}</dd>
              </div>
            ))}
          </dl>
        </Pane>
      </>
    );
  }

  return (
    <div
      className={cn("bmw-chs", { "bmw-low": v.low })}
      style={
        v.cols ? { gridTemplateColumns: `repeat(${v.cols}, 1fr)` } : undefined
      }
    >
      {chapters.map((n) => {
        const seen = Boolean(ng) || times.has(n) || n <= current;
        return (
          <div
            key={n}
            className={cn("bmw-ch", `bmw-c${n}`, {
              "bmw-x": !seen,
              now: n === current,
            })}
            style={bg(view.url(`mural${n}`))}
          >
            <div className="bmw-cb">
              {seen && (
                <>
                  {view.has(`ct${n}`) && (
                    <img
                      className="bmw-ct"
                      src={view.url(`ct${n}`)}
                      alt=""
                      style={{ height: v.ch }}
                    />
                  )}
                  {rewarded.includes(n / 10) && view.has("done") && (
                    <img
                      className="bmw-seal"
                      src={view.url("done")}
                      alt={view.t("widget_bmw_completed")}
                    />
                  )}
                </>
              )}
              <div className="bmw-ci">
                <small>{part(n)}</small>
                <b>{seen ? T(tables.chap[n].n) : "?"}</b>
                {seen ? (
                  <dl>
                    {stats(n).map(([label, value]) => (
                      <div key={label}>
                        <dt>{label}</dt>
                        <dd>{value}</dd>
                      </div>
                    ))}
                  </dl>
                ) : (
                  <span>{view.t("widget_bmw_unvisited")}</span>
                )}
              </div>
            </div>
          </div>
        );
      })}
    </div>
  );
}

export const BmwJourneyWidget = createBmwWidget<JourneyDesign>({
  type: "g_bmw_journey",
  variants: {
    "4x3": { w: 1152, h: 536, ch: 150 },
    "4x2": { w: 1152, h: 352, ch: 104, low: 1 },
    "2x2": { w: 568, h: 352, now: 1, y: 236, z: 27, cz: 1.05, b: 1 },
    "2x1": { w: 568, h: 168, now: 1, y: 30, z: 24, cz: 0.6 },
  },
  tall: (height) => ({
    w: 400,
    h: height,
    tall: true,
    now: 1,
    y: height - 120,
    z: 25,
    cz: 0.9,
    b: 1,
  }),
  empty: {
    icon: "tab6",
    title: "widget_bmw_save_empty",
    hint: "widget_bmw_save_empty_hint",
    background: "bg_smoke",
  },
  isEmpty: () => false,
  Card: JourneyCard,
});
