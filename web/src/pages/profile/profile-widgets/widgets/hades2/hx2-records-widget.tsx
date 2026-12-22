import type { ReactNode } from "react";
import type { WidgetProps } from "../widget-props";
import { Hx2Img } from "./hades2-media";
import { Hades2Widget, type Hades2View } from "./hades2-widget";

const TITLE_WIDTH = 218;
const TITLE_MAX_SIZE = 18;
const TITLE_CHAR_RATIO = 0.58;

const label = ({ data, text }: Hades2View) =>
  `${text.G("GameStatsScreen_Title")}: ${text.N(data.profile.runs)} ${text.L("nights").toLowerCase()}, ${text.N(data.profile.clears)} ${text.L("clears").toLowerCase()}`;

function Row({ name, value }: Readonly<{ name: string; value: ReactNode }>) {
  return (
    <div className="r a">
      <span>{name}</span>
      <b className="num">{value}</b>
    </div>
  );
}

function render(view: Hades2View) {
  const { data, text } = view;
  const { routes, profile, records } = data;
  const title = text.G("GameStatsScreen_Title");
  const time = (seconds: number | null) => (seconds ? text.time(seconds) : "—");
  const fear = text.L("fear");
  const titleSize = Math.min(
    TITLE_MAX_SIZE,
    TITLE_WIDTH / (Math.max(title.length, 1) * TITLE_CHAR_RATIO)
  );
  return (
    <>
      <Hx2Img className="bgimg" src={view.src("bg/gamestats.webp")} />
      <div className="pg pg--left">
        <div className="t a" style={{ fontSize: Number(titleSize.toFixed(1)) }}>
          {title}
        </div>
        <Row name={text.L("nights")} value={text.N(profile.runs)} />
        <Row name={text.L("clears")} value={text.N(profile.clears)} />
        <Row name={text.L("vanquished")} value={text.N(records.kills)} />
        <Row name={text.L("prophecies")} value={text.N(records.quests)} />
      </div>
      <div className="pg pg--right">
        <div className="t a">
          {text.L("fastest")} · {fear}
        </div>
        <Row
          name={text.L("underworld")}
          value={time(routes.fastest.underworld)}
        />
        <Row name={text.L("surface")} value={time(routes.fastest.surface)} />
        <Row
          name={`${text.L("underworld")} · ${fear}`}
          value={routes.fear.underworld ?? "—"}
        />
        <Row
          name={`${text.L("surface")} · ${fear}`}
          value={routes.fear.surface ?? "—"}
        />
      </div>
    </>
  );
}

export function HxRecordsWidget(props: Readonly<WidgetProps>) {
  return (
    <Hades2Widget
      {...props}
      type="g_hades2_records"
      label={label}
      render={render}
    />
  );
}
