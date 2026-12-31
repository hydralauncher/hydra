import cn from "classnames";
import { useTranslation } from "react-i18next";
import { createBmwWidget, Pane, type CardProps } from "./bmw-widget";
import { Background, CountText, Head, Pic, ScrollBox, Txt } from "./bmw-parts";
import { list, record, useBmw } from "./bmw-view";

const PREVIEW_COUNT = 4;

interface AchDesign {
  c?: number;
  count?: number;
}

interface Progress {
  id: number;
  completed: boolean;
  progress?: number;
  required?: number;
}

const achievementsOf = (data: Record<string, unknown>) =>
  list<Progress>(record(data.achievements).list);

function AchCard({ data, v }: Readonly<CardProps<AchDesign>>) {
  const view = useBmw();
  const { tables, T } = view;
  const { t: tAch } = useTranslation("achievement");
  const entries = achievementsOf(data);
  const got = new Set(entries.filter((a) => a.completed).map((a) => a.id));
  const progress = new Map(entries.map((a) => [a.id, a]));
  const total = tables.ach.length;
  const shown = [
    ...tables.ach.filter(([id]) => got.has(id)),
    ...tables.ach.filter(([id, , , hidden]) => !got.has(id) && !hidden),
  ];
  const hidden = total - shown.length;
  const icon = (id: number) => `ac${id}${got.has(id) ? "" : "_g"}`;

  if (v.count) {
    const from = Math.max(
      0,
      shown.filter(([id]) => got.has(id)).length - PREVIEW_COUNT
    );
    return (
      <>
        <Background n="bg_notes" />
        <Pane>
          {shown.slice(from, from + PREVIEW_COUNT).map(([id], i) => (
            <Pic
              key={id}
              n={icon(id)}
              x={v.w - 156 + (i % 2) * 72}
              y={14 + (i >> 1) * 72}
              w={68}
              h={68}
            />
          ))}
          <CountText
            title={view.t("widget_bmw_ach_count")}
            value={got.size}
            total={total}
          />
        </Pane>
      </>
    );
  }

  return (
    <>
      <Background n="bg_notes" />
      <Pane>
        <Head
          text={view.t("widget_bmw_ach_count")}
          x={26}
          y={12}
          w={260}
          z={19}
        />
        <Txt x={v.w - 150} y={13} w={124} z={18} className="bmw-r bmw-gold">
          {got.size} / {total}
        </Txt>
        <ScrollBox
          tabIndex={0}
          style={{ left: 16, top: 42, width: v.w - 32, height: v.h - 54 }}
        >
          <ul
            className="bmw-ag"
            aria-label={view.t("widget_bmw_ach_count")}
            style={{ gridTemplateColumns: `repeat(${v.c},1fr)` }}
          >
            {shown.map(([id, name, description]) => {
              const entry = progress.get(id);
              const ok = got.has(id);
              const required = entry?.required ?? 0;
              return (
                <li key={id} className={cn("bmw-ac", { "bmw-x": !ok })}>
                  <img
                    src={view.url(icon(id))}
                    alt={tAch(ok ? "unlocked" : "locked")}
                  />
                  <div>
                    <b>{T(name)}</b>
                    <p>{T(description)}</p>
                  </div>
                  {!ok && required > 1 ? (
                    <em>
                      {view.nf(entry?.progress)}/{view.nf(required)}
                    </em>
                  ) : null}
                </li>
              );
            })}
            {hidden > 0 && (
              <li className="bmw-ac bmw-x">
                <img src={view.url("hexno")} alt="" />
                <div>
                  <b>{view.t("widget_bmw_hidden", { count: hidden })}</b>
                  <p>{view.t("widget_bmw_hidden_hint")}</p>
                </div>
              </li>
            )}
          </ul>
        </ScrollBox>
      </Pane>
    </>
  );
}

export const BmwAchWidget = createBmwWidget<AchDesign>({
  type: "g_bmw_ach",
  variants: {
    "4x2": { w: 1152, h: 352, c: 3 },
    "3x2": { w: 860, h: 352, c: 2 },
    "2x2": { w: 568, h: 352, c: 1 },
    "1x1": { w: 276, h: 168, count: 1 },
  },
  tall: (height) => ({ w: 400, h: height, tall: true, c: 1 }),
  empty: {
    icon: "ac81001_g",
    title: "widget_bmw_ach_empty",
    hint: "widget_bmw_ach_empty_hint",
    background: "bg_notes",
  },
  isEmpty: (data) => achievementsOf(data).length === 0,
  Card: AchCard,
});
