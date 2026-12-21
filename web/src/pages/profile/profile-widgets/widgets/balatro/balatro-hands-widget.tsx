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
import type { BalatroText } from "./balatro-text";
import { BalatroWidget, Panel, type BalatroView } from "./balatro-widget";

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
        {example
          .split(" ")
          .filter(Boolean)
          .map((key, index) => (
            <img
              key={index}
              className={key.endsWith("+") ? "bal-on" : undefined}
              style={{ animationDelay: `${index * 0.05}s` }}
              src={art.src(`pc_${key.replace("+", "")}`)}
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
        {text.T(
          `Played ${count} times · ${percent}%`,
          `Jogada ${count} vezes · ${percent}%`
        )}
      </span>
    </span>
  );
}

function renderHands({ data, art, text }: BalatroView) {
  const counts = new Map(readHands(data).map((hand) => [hand.id, hand.count]));
  const total = readNumber(data, "handsPlayed");
  const most = readString(data, "mostPlayed");
  const max = Math.max(1, ...counts.values());
  const rows = HAND_IDS.filter(
    (id) => !SECRET_HANDS.has(id) || (counts.get(id) ?? 0) > 0
  );
  return (
    <Panel
      title={text.label("b_poker_hands")}
      subtitle={text.T(
        `${text.num(total)} hands played`,
        `${text.num(total)} mãos jogadas`
      )}
    >
      {rows.map((id) => {
        const count = counts.get(id) ?? 0;
        const level = Math.min(6, Math.ceil((count / max) * 6));
        return (
          <div
            key={id}
            className={cn("bal-hd bal-tw", {
              "bal-hd--top": id === most,
              "bal-hd--zero": count === 0,
            })}
            tabIndex={0}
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
            <HandTip
              id={id}
              count={count}
              total={total}
              art={art}
              text={text}
            />
          </div>
        );
      })}
    </Panel>
  );
}

export function BalHandsWidget(props: Readonly<WidgetProps>) {
  return <BalatroWidget {...props} type="g_bal_hands" render={renderHands} />;
}
