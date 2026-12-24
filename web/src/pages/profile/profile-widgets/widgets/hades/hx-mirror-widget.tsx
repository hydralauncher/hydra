import cn from "classnames";
import type { WidgetProps } from "../widget-props";
import type { HadesMirrorRow } from "./hades-types";
import { HadesWidget, HxTip, type HadesView } from "./hades-widget";

const FRAME_WIDTH = 568;
const FRAME_HEIGHT = 536;
const FRAME_STRAY_PIXELS_CLIP =
  "polygon(0 6.2%, 4.4% 0, 65% 0, 65% 0.7%, 83% 0.7%, 83% 0, 100% 0, 100% 100%, 0 100%)";

const pick = (row: HadesMirrorRow) =>
  row.active === "a"
    ? { id: row.a, rank: row.ra, max: row.ma }
    : { id: row.b, rank: row.rb, max: row.mb };

const label = ({ sample, text }: HadesView) =>
  `${text.G("mirror")}: ${sample.mirror.rows
    .filter((row) => row.open)
    .map((row) => {
      const { id, rank, max } = pick(row);
      return `${text.T("mirror", id)} ${rank}/${max}`;
    })
    .join(", ")}`;

function render({ sample, text, I, U }: HadesView) {
  const fw = FRAME_WIDTH;
  const fh = FRAME_HEIGHT;
  return (
    <>
      <img
        className="hx-abs"
        src={U("mirrorTall")}
        alt=""
        style={{
          left: 0,
          top: 0,
          width: fw,
          height: fh,
          clipPath: FRAME_STRAY_PIXELS_CLIP,
        }}
      />
      <div
        className="ttl f-title hx-abs"
        style={{ left: fw * 0.23, width: fw * 0.54, top: fh * 0.18 }}
      >
        {text.G("mirror")}
      </div>
      <div
        className="glass hx-abs"
        style={{
          left: fw * 0.25,
          width: fw * 0.5,
          top: fh * 0.255,
          height: fh * 0.675,
          gridTemplateColumns: "repeat(3,1fr)",
          gridAutoRows: "1fr",
        }}
      >
        {sample.mirror.rows.map((row) => {
          const { id, rank, max } = pick(row);
          const lock = !row.open;
          let tone = "rB";
          if (lock) tone = "rL";
          else if (row.active === "a") tone = "rA";
          const name = text.T("mirror", id) ?? "";
          let sub = text.G("locked");
          if (!lock) {
            const state =
              row.active === "a" ? text.L("active") : text.L("alternate");
            sub = `${state} · ${text.L("rank", { a: rank, b: max })}`;
          }
          return (
            <HxTip
              key={`${row.a}-${row.b}`}
              className={cn("tal", "a", { lock })}
              name={name}
              sub={sub}
              tone={tone}
              aria-label={`${name}, ${lock ? text.G("locked") : text.L("rank", { a: rank, b: max })}`}
            >
              <img src={I(`mirror:${id}`)} alt="" />
              <span className={cn("r", "f-ui", "num", tone)}>
                {lock ? "—" : `${rank}/${max}`}
              </span>
            </HxTip>
          );
        })}
      </div>
    </>
  );
}

export function HxMirrorWidget(props: Readonly<WidgetProps>) {
  return (
    <HadesWidget
      {...props}
      type="g_hades_mirror"
      label={label}
      render={render}
    />
  );
}
