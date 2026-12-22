import type { CSSProperties } from "react";
import cn from "classnames";
import type { WidgetProps } from "../widget-props";
import {
  HAND_BASE,
  HAND_IDS,
  LEVEL_COLORS,
  SECRET_HANDS,
} from "./balatro-constants";
import { readHands, readNumber, readString } from "./balatro-data";
import type { BalatroArt } from "./balatro-assets";
import { DetailTip, MoreChip } from "./balatro-parts";
import type { BalatroText } from "./balatro-text";
import { BalatroWidget, Panel, type BalatroView } from "./balatro-widget";

const exampleCards = (example: string) => {
  const seen = new Map<string, number>();
  return example
    .split(" ")
    .filter(Boolean)
    .map((key) => {
      const face = key.replace("+", "");
      const copy = (seen.get(key) ?? 0) + 1;
      seen.set(key, copy);
      return { id: `${key}:${copy}`, face, lifted: key.endsWith("+") };
    });
};

function HandTip({
  id,
  count,
  total,
  art,
  text,
}: Readonly<{
  id: string;
  count: number;
  total: number;
  art: BalatroArt;
  text: BalatroText;
}>) {
  const [chips, mult, example] = HAND_BASE[id] ?? [0, 0, ""];
  const percent = total ? Math.round((count / total) * 100) : 0;
  return (
    <span className="bal-tp bal-htp">
      <b>{text.hand(id)}</b>
      <i>{text.handDescription(id)}</i>
      <span className="bal-ex">
        {exampleCards(example).map((card, position) => (
          <img
            key={card.id}
            className={card.lifted ? "bal-on" : undefined}
            style={{ animationDelay: `${position * 0.05}s` }}
            src={art.src(`pc_${card.face}`)}
            alt=""
            draggable={false}
          />
        ))}
      </span>
      <span className="bal-cm">
        <span className="bal-chp">{chips}</span>
        <span className="bal-xx">X</span>
        <span className="bal-mlt">{mult}</span>
      </span>
      <span className="bal-pl">
        {text.t("widget_bal_ui_hand_played_times", { count, percent })}
      </span>
    </span>
  );
}

const HAND_PREVIEW_ROWS = 5;

function HandRow({
  view,
  id,
  count,
  max,
  total,
  most,
  bar,
}: Readonly<{
  view: BalatroView;
  id: string;
  count: number;
  max: number;
  total: number;
  most: string | null;
  bar?: boolean;
}>) {
  const { art, text } = view;
  const level = Math.min(6, Math.ceil((count / max) * 6));
  return (
    <button
      type="button"
      className={cn("bal-hd bal-tw", {
        "bal-hd--top": id === most,
        "bal-hd--zero": count === 0,
        "bal-hd--bar": bar,
      })}
    >
      <span>{text.hand(id)}</span>
      <span
        className="bal-c"
        style={
          count
            ? { background: LEVEL_COLORS[level] }
            : { background: "#2b3436", color: "#b9c6c8" }
        }
      >
        {count}
      </span>
      {bar && (
        <span className="bal-hbar">
          <i
            style={{
              width: `${(count / max) * 100}%`,
              background: count ? LEVEL_COLORS[level] : undefined,
            }}
          />
        </span>
      )}
      <HandTip id={id} count={count} total={total} art={art} text={text} />
    </button>
  );
}

function renderHands(view: BalatroView) {
  const { data, text, size } = view;
  const counts = new Map(readHands(data).map((hand) => [hand.id, hand.count]));
  const total = readNumber(data, "handsPlayed");
  const most = readString(data, "mostPlayed");
  const max = Math.max(1, ...counts.values());
  const all = HAND_IDS.filter(
    (id) => !SECRET_HANDS.has(id) || (counts.get(id) ?? 0) > 0
  );
  const mini = size.w === 1;
  const ranked = [...all].sort(
    (a, b) => (counts.get(b) ?? 0) - (counts.get(a) ?? 0)
  );
  const rows = mini ? ranked.slice(0, HAND_PREVIEW_ROWS - 1) : all;
  const hidden = mini ? ranked.slice(HAND_PREVIEW_ROWS - 1) : [];
  const columns = size.w >= 2 && size.h === 2 ? 2 : 1;
  const subtitle = text.t("widget_bal_ui_hands_played_count", {
    total: text.num(total),
  });
  const list = (
    <div
      className={cn("bal-hlist bal-fill", { "bal-hlist--cols": columns > 1 })}
      style={{ "--cols": columns } as CSSProperties}
    >
      {rows.map((id) => (
        <HandRow
          key={id}
          view={view}
          id={id}
          count={counts.get(id) ?? 0}
          max={max}
          total={total}
          most={most}
          bar={size.h >= 4}
        />
      ))}
      {mini && (
        <MoreChip
          label={`+${hidden.length}`}
          tip={
            <DetailTip
              title={subtitle}
              rows={hidden.map((id) => [text.hand(id), counts.get(id) ?? 0])}
            />
          }
        />
      )}
    </div>
  );
  if (size.w >= 4) {
    return (
      <Panel title={text.label("b_poker_hands")} subtitle={subtitle}>
        <div
          className="bal-split bal-fill"
          style={{ gridTemplateColumns: "1fr 3.2fr" }}
        >
          <div className="bal-box bal-ctr bal-stat">
            <div className="bal-lbl">{text.label("ph_score_poker_hand")}</div>
            <div className="bal-o" style={{ fontSize: 26, margin: "6px 0" }}>
              {most ? text.hand(most) : "–"}
            </div>
            <div className="bal-big" style={{ fontSize: 40 }}>
              {text.num(most ? (counts.get(most) ?? 0) : 0)}
            </div>
          </div>
          {list}
        </div>
      </Panel>
    );
  }
  return (
    <Panel
      variant={mini ? "mini" : undefined}
      title={text.label("b_poker_hands")}
      subtitle={mini ? undefined : subtitle}
    >
      {list}
    </Panel>
  );
}

export function BalHandsWidget(props: Readonly<WidgetProps>) {
  return <BalatroWidget {...props} type="g_bal_hands" render={renderHands} />;
}
