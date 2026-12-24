import type { CSSProperties, ReactNode } from "react";
import type { WidgetProps } from "../widget-props";
import { NAT } from "./hades2-constants";
import { Hx2Img } from "./hades2-media";
import { Hades2Widget, type Hades2View } from "./hades2-widget";

const BOOK = { left: -24, top: -30, width: 620, height: (620 * 564) / 792 };
const LEFT_PAGE = { left: 44, width: 218 };
const RIGHT_PAGE = { left: 300, width: 228 };
const PAGE_TOP = 17;
const ROW_HEIGHT = 37.6;
const TITLE_WIDTH = LEFT_PAGE.width;
const TITLE_MAX_SIZE = 18;
const TITLE_CHAR_RATIO = 0.58;

const label = ({ data, text }: Hades2View) =>
  `${text.G("GameStatsScreen_Title")}: ${text.N(data.profile.runs)} ${text.L("nights").toLowerCase()}, ${text.N(data.profile.clears)} ${text.L("clears").toLowerCase()}`;

function Row({
  name,
  value,
  style,
}: Readonly<{ name: string; value: ReactNode; style: CSSProperties }>) {
  return (
    <div className="r a" style={style}>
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
  const [natW, natH] = NAT["2x2"];
  const sx = view.width / natW;
  const sy = view.height / natH;
  const row = { height: ROW_HEIGHT * sy };
  const page = (left: number, width: number): CSSProperties => ({
    left: left * sx,
    top: PAGE_TOP * sy,
    width: width * sx,
  });
  return (
    <>
      <Hx2Img
        className="bgimg"
        src={view.src("bg/gamestats.webp")}
        style={{
          left: BOOK.left * sx,
          top: BOOK.top * sy,
          width: BOOK.width * sx,
          height: BOOK.height * sy,
        }}
      />
      <div className="pg" style={page(LEFT_PAGE.left, LEFT_PAGE.width)}>
        <div
          className="t a"
          style={{ ...row, fontSize: Number(titleSize.toFixed(1)) }}
        >
          {title}
        </div>
        <Row style={row} name={text.L("nights")} value={text.N(profile.runs)} />
        <Row
          style={row}
          name={text.L("clears")}
          value={text.N(profile.clears)}
        />
        <Row
          style={row}
          name={text.L("vanquished")}
          value={text.N(records.kills)}
        />
        <Row
          style={row}
          name={text.L("prophecies")}
          value={text.N(records.quests)}
        />
      </div>
      <div className="pg" style={page(RIGHT_PAGE.left, RIGHT_PAGE.width)}>
        <div className="t a" style={row}>
          {text.L("fastest")} · {fear}
        </div>
        <Row
          style={row}
          name={text.L("underworld")}
          value={time(routes.fastest.underworld)}
        />
        <Row
          style={row}
          name={text.L("surface")}
          value={time(routes.fastest.surface)}
        />
        <Row
          style={row}
          name={`${text.L("underworld")} · ${fear}`}
          value={routes.fear.underworld ?? "—"}
        />
        <Row
          style={row}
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
