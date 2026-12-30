import { createBmwWidget, Pane, type CardProps } from "./bmw-widget";
import { Fit, Line, Pic, Txt, bg } from "./bmw-parts";
import { clockLabel, num, useBmw } from "./bmw-view";
import { isCompleted, placeOf } from "./bmw-places";

const COMPACT_VALUE_X = 54;
/* The Russian label is longer and pushes the value to the right. */
const LONG_LABEL_SHIFT = 14;

interface SaveDesign {
  r: [number, number, number, number];
  x: number;
  y: [number, number, number];
  z: number;
  nz: number;
  vx?: number;
  cx?: number;
  pr: number;
  tiny?: number;
}

function SaveCard({ data, v }: Readonly<CardProps<SaveDesign>>) {
  const view = useBmw();
  const ng = num(data.ngPlusCycle);
  const done = isCompleted(data.chapter);
  const place = placeOf(view, data);
  const picture = view.url(place.picture);
  const savedAt = num(data.savedAt) ? new Date(num(data.savedAt) * 1000) : null;
  const clock = savedAt
    ? savedAt.toLocaleTimeString(view.language, { hourCycle: "h23" })
    : "";
  const day = savedAt
    ? savedAt
        .toLocaleDateString(view.language, {
          day: "numeric",
          month: "short",
          year: "numeric",
        })
        .replaceAll(".", "")
    : "";
  const { r, x, y, z, nz, pr, cx = 0 } = v;
  const longLabel = view.language.startsWith("ru") && v.vx === COMPACT_VALUE_X;
  const vx = (v.vx ?? 0) + (longLabel ? LONG_LABEL_SHIFT : 0);
  const width = v.w - x - pr;
  const gold = [
    done && view.t("widget_bmw_completed"),
    ng && view.w("cycles").replace("{0}", String(ng)),
  ]
    .filter(Boolean)
    .join(" · ");
  const mask = view.url(v.tiny ? "recb" : "recm");

  const row = (at: number, label: string, value: string) => (
    <>
      <Txt x={x} y={y[at]} w={80} z={z}>
        {label}
      </Txt>
      <Txt x={x + vx} y={y[at]} w={100} z={z}>
        <b>{value}</b>
      </Txt>
    </>
  );

  return (
    <>
      <div className="bmw-scn" style={bg(picture)} />
      <Pane>
        <div
          className="bmw-rec"
          style={{ left: r[0], top: r[1], width: r[2], height: r[3] }}
        >
          <Fit n="recb" className="bmw-full" />
          <div
            className={v.tiny ? "bmw-ph bmw-all" : "bmw-ph"}
            style={{ ["--m" as string]: `url("${mask}")` }}
          >
            <i style={bg(picture)} />
          </div>
          {(ng > 0 || done) && <Fit n="reci" className="bmw-full" />}
          <Fit n="recf" className="bmw-full bmw-frame" />
        </div>
        {v.tiny ? (
          <>
            <div
              className="bmw-pl"
              style={{ left: x, top: y[0], width, fontSize: nz }}
            >
              <span>{place.name}</span>
            </div>
            <Pic
              n="line"
              x={x}
              y={y[0] + 45}
              w={width}
              h={2}
              className="bmw-soft"
            />
            <Txt x={x} y={y[1]} w={90} z={z}>
              {view.w("level")} <b>{view.nf(data.level)}</b>
            </Txt>
            <Txt x={x + width - 90} y={y[1]} w={90} z={z} className="bmw-r">
              <b>{clockLabel(data.playtimeSeconds)}</b>
            </Txt>
            <Txt
              x={x}
              y={y[2]}
              w={width - 62}
              z={12.5}
              className={gold ? "bmw-gold" : "bmw-dimt"}
            >
              {gold || day}
            </Txt>
            <Txt
              x={x + width - 60}
              y={y[2]}
              w={60}
              z={12.5}
              className="bmw-r bmw-dimt"
            >
              {clock}
            </Txt>
          </>
        ) : (
          <>
            <Line x={x} y={y[0]} w={width} z={nz}>
              {place.name}
            </Line>
            <Pic
              n="line"
              x={x}
              y={y[0] + nz * 1.32}
              w={width * 0.62}
              h={2}
              className="bmw-soft"
            />
            {gold && (
              <Line
                x={x}
                y={y[0] + nz * 1.32 + 7}
                w={width}
                z={z - 1.5}
                className="bmw-gold"
              >
                {gold}
              </Line>
            )}
            {row(1, view.w("level"), view.nf(data.level))}
            {row(
              2,
              view.t("widget_bmw_playtime"),
              clockLabel(data.playtimeSeconds)
            )}
            <Txt
              x={x + width - cx - 180}
              y={y[2]}
              w={180}
              z={z}
              className="bmw-r bmw-dimt"
            >
              {day}
            </Txt>
            <Txt
              x={x + width - 100}
              y={y[2]}
              w={100}
              z={z}
              className="bmw-r bmw-dimt"
            >
              {clock}
            </Txt>
          </>
        )}
      </Pane>
    </>
  );
}

export const BmwSaveWidget = createBmwWidget<SaveDesign>({
  type: "g_bmw_save",
  variants: {
    "3x1": {
      w: 860,
      h: 168,
      r: [-20, -33, 900, 225],
      x: 306,
      y: [23, 91, 117],
      z: 17,
      nz: 27,
      vx: 110,
      cx: 96,
      pr: 38,
    },
    "2x1": {
      w: 568,
      h: 168,
      r: [-13, -33, 594, 225],
      x: 206,
      y: [24, 94, 118],
      z: 14.5,
      nz: 22,
      vx: COMPACT_VALUE_X,
      cx: 64,
      pr: 24,
    },
    "1x1": {
      w: 276,
      h: 168,
      r: [-6, -33, 288, 225],
      x: 18,
      y: [50, 102, 124],
      z: 15,
      nz: 18,
      pr: 18,
      tiny: 1,
    },
  },
  empty: {
    icon: "tab6",
    title: "widget_bmw_save_empty",
    hint: "widget_bmw_save_empty_hint",
    background: "bg_smoke",
  },
  isEmpty: () => false,
  Card: SaveCard,
});
