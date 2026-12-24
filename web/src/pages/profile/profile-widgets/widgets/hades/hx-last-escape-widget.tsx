import cn from "classnames";
import type { WidgetProps } from "../widget-props";
import { GODLIST, RAR } from "./hades-constants";
import type { HadesLastEscape, HadesSample } from "./hades-types";
import { HadesWidget, HxSprite, HxTip, type HadesView } from "./hades-widget";

const GAUGE_STEPS = 20;
const GAUGE_RATIO = 60 / 346;
const GAUGE_SMALL = 150;
const GAUGE_LARGE = 272;
const WIDE_CAP = 27;
const NARROW_CAP = 18;
const KEEPSAKE_ICON_HEIGHT = 34;
const KEEPSAKE_NAME_STYLE = {
  fontSize: 16,
  color: "#e5e5e5",
  whiteSpace: "nowrap",
  overflow: "hidden",
  textOverflow: "ellipsis",
} as const;
const NONE_ICON_STYLE = { height: 44, opacity: 0.6 } as const;

const aspectTrait = (sample: HadesSample, escape: HadesLastEscape) => {
  const weapon = sample.arms.find((arm) => arm.id === escape.weapon);
  return weapon?.aspects[(escape.aspect || 1) - 1]?.trait ?? null;
};

const label = ({ sample, text }: HadesView) => {
  const escape = sample.lastEscape;
  if (!escape) return text.L("noEscape");
  const trait = aspectTrait(sample, escape) ?? "";
  return `${text.G("escaped")}: ${text.T("aspect", trait)}, ${text.T("weapon", escape.weapon)}, ${text.G("heat")} ${escape.heat}, ${text.time(escape.time)}, ${escape.boons.length} ${text.G("boons").toLowerCase()}`;
};

function Gauge({
  escape,
  width,
}: Readonly<{ escape: HadesLastEscape; width: number }>) {
  const height = Math.round(width * GAUGE_RATIO);
  let fill = 0;
  if (escape.target) fill = Math.min(1, escape.heat / escape.target);
  else if (escape.heat) fill = 1;
  const full =
    escape.heat > 0 && (!escape.target || escape.heat >= escape.target);
  return (
    <span className="gauge" style={{ width, height }}>
      <HxSprite
        name="gauge"
        w={width}
        h={height}
        mode="still"
        frame={Math.min(GAUGE_STEPS, Math.round(fill * GAUGE_STEPS))}
      />
      {full ? (
        <HxSprite
          name="gaugeFull"
          w={width}
          h={height * 2}
          mode="loop"
          className="add"
          style={{ position: "absolute", left: 0, top: -height / 2 }}
        />
      ) : null}
    </span>
  );
}

function render(view: HadesView) {
  const { sample, size, text, I } = view;
  const escape = sample.lastEscape;
  const trayHi = <img className="thi" src={I("trayHi")} alt="" />;

  if (size === "1x1") {
    if (!escape) {
      return (
        <div className="le1 none1">
          <div className="t f-title">{text.L("noEscape")}</div>
        </div>
      );
    }
    const trait = aspectTrait(sample, escape) ?? "";
    return (
      <div className="le1">
        <HxTip
          as="div"
          className="top"
          name={text.T("aspect", trait) ?? ""}
          sub={text.T("weapon", escape.weapon) ?? ""}
          body={escape.boons
            .map((boon) => text.T("boon", boon.id) ?? boon.id)
            .join(" · ")}
        >
          <img className="asp a" src={I(`aspect:${trait}`)} alt="" />
          <div>
            <div className="esc f-title">{text.G("escaped")}</div>
            <div className="tm f-ui num">{text.time(escape.time)}</div>
          </div>
        </HxTip>
        <div className="gr a">
          <Gauge escape={escape} width={GAUGE_SMALL} />
          <span className="hv f-ui num">{escape.heat}</span>
          <img className="hic" src={I("icon:heat")} alt="" />
        </div>
      </div>
    );
  }

  if (!escape) {
    return (
      <div className="body">
        <div className="none a">
          <img src={I("icon:laurel")} alt="" style={NONE_ICON_STYLE} />
          <div className="t f-title">{text.L("noEscape")}</div>
          <div className="s">{text.L("noEscapeSub")}</div>
        </div>
      </div>
    );
  }

  const trait = aspectTrait(sample, escape) ?? "";
  const cap = size === "4x2" ? WIDE_CAP : NARROW_CAP;
  const boons = escape.boons;
  const shown = boons.length > cap ? boons.slice(0, cap - 1) : boons;
  const hidden = boons.length - shown.length;
  const rest = boons.slice(shown.length);
  const message = escape.message ? text.G(`msg:${escape.message}`) : "";
  const hammerName = text.G("hammer");
  const heatName = `${text.G("heat")} ${escape.heat}`;

  return (
    <div className="body le">
      <div className="head">
        <span className="esc f-title">{text.G("escaped")}</span>
        {message ? <span className="msg">{message}</span> : null}
      </div>
      <div className="cols">
        <div
          className={cn("who", {
            dense: Boolean(escape.keepsake) && escape.hammers.length > 0,
          })}
        >
          <div className="asp a">
            <img src={I(`aspect:${trait}`)} alt="" />
            <div>
              <div className="n f-ui">{text.T("aspect", trait)}</div>
              <div className="w f-ui">{text.T("weapon", escape.weapon)}</div>
            </div>
          </div>
          <HxTip
            as="div"
            className="gr a"
            name={heatName}
            sub={escape.target ? `${escape.heat} / ${escape.target}` : ""}
          >
            <Gauge escape={escape} width={GAUGE_LARGE} />
            <span className="hv f-ui num">{escape.heat}</span>
            <img className="hic" src={I("icon:heat")} alt="" />
          </HxTip>
          <div className="kv a">
            <span className="k f-ui">{text.G("time")}</span>
            <span className="v f-ui num">{text.time(escape.time)}</span>
          </div>
          {escape.keepsake ? (
            <div className="kv a">
              <span className="k f-ui">{text.G("keepsake")}</span>
              <img
                src={I(`keep:${escape.keepsake}`)}
                alt=""
                style={{ height: KEEPSAKE_ICON_HEIGHT }}
              />
              <span className="f-ui" style={KEEPSAKE_NAME_STYLE}>
                {text.T("keep", escape.keepsake)}
              </span>
            </div>
          ) : null}
          {escape.hammers.length > 0 ? (
            <div className="kv hm a">
              <span className="k f-ui">{hammerName}</span>
              <span className="hams">
                {escape.hammers.map((hammer) => {
                  const name = text.T("boon", hammer.id) ?? "";
                  return (
                    <HxTip
                      key={hammer.id}
                      className="tile ham a"
                      name={name}
                      sub={hammerName}
                      body={text.T("boon", hammer.id, "d") ?? ""}
                      aria-label={`${name}, ${hammerName}`}
                    >
                      <img className="ic" src={I(`boon:${hammer.id}`)} alt="" />
                      <img
                        className="fr"
                        src={I("frame:special_hammer")}
                        alt=""
                      />
                      {trayHi}
                    </HxTip>
                  );
                })}
              </span>
            </div>
          ) : null}
        </div>
        <div className="grid">
          {shown.map((boon, index) => {
            const name = text.T("boon", boon.id) ?? "";
            const rarity = text.G(`r${boon.rarity}`);
            const source =
              boon.from && (GODLIST as readonly string[]).includes(boon.from)
                ? ` · ${text.T("npc", boon.from) ?? ""}`
                : "";
            return (
              <HxTip
                key={`${boon.id}-${index}`}
                className="tile a"
                name={name}
                sub={`${rarity}${source}`}
                body={text.T("boon", boon.id, "d") ?? ""}
                tone={`r-${boon.rarity}`}
                aria-label={`${name}, ${rarity}`}
              >
                <img className="ic" src={I(`boon:${boon.id}`)} alt="" />
                <img
                  className="fr"
                  src={I(`frame:${RAR[boon.rarity] || "common"}`)}
                  alt=""
                />
                {trayHi}
              </HxTip>
            );
          })}
          {hidden > 0 ? (
            <HxTip
              as="div"
              className={cn("tile", "more", "f-ui", "num", "a")}
              name={text.G("boons")}
              sub={`+${hidden}`}
              body={rest
                .map((boon) => text.T("boon", boon.id) ?? boon.id)
                .join(" · ")}
            >
              +{hidden}
            </HxTip>
          ) : null}
        </div>
      </div>
    </div>
  );
}

export function HxLastEscapeWidget(props: Readonly<WidgetProps>) {
  return (
    <HadesWidget
      {...props}
      type="g_hades_last_escape"
      label={label}
      render={render}
    />
  );
}
