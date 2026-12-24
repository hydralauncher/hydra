import type { WidgetProps } from "../widget-props";
import { HadesWidget, HxTip, type HadesView } from "./hades-widget";
import type { HadesBond } from "./hades-types";

const ART_WIDTH = 1300;
const ART_HEIGHT = 671;
const ART_CROP_TOP = 72;
const CARD_WIDTH = 1152;
const CARD_HEIGHT = 536;
const CROPPED_HEIGHT = 599;
const SX = CARD_WIDTH / ART_WIDTH;
const SY = CARD_HEIGHT / CROPPED_HEIGHT;

const fx = (value: number) => value * ART_WIDTH * SX;
const fy = (value: number) => (value * ART_HEIGHT - ART_CROP_TOP) * SY;
const fh = (value: number) => value * ART_HEIGHT * SY;

const label = ({ sample, text }: HadesView) =>
  `${text.L("bonds")}: ` +
  sample.bonds
    .filter((bond) => bond.met)
    .map((bond) => `${text.T("npc", bond.id)} ${bond.hearts}/${bond.max}`)
    .join(", ");

const featuredOf = (bonds: HadesBond[]) =>
  bonds
    .filter((bond) => bond.met)
    .sort(
      (a, b) =>
        Number(b.forged) - Number(a.forged) ||
        b.hearts / b.max - a.hearts / a.max ||
        b.hearts - a.hearts
    )[0];

function render({ sample, text, I, U }: HadesView) {
  const featured = featuredOf(sample.bonds);
  const forged = sample.bonds.filter((bond) => bond.forged).length;
  const status = (bond: HadesBond) => {
    if (!bond.met) return text.L("notMet");
    if (bond.forged) return text.L("forged");
    return text.L("hearts", { a: bond.hearts, b: bond.max });
  };
  return (
    <>
      <img
        className="hx-abs"
        src={U("codexBook")}
        alt=""
        style={{ left: 0, top: 0, width: CARD_WIDTH, height: CARD_HEIGHT }}
      />
      <div
        className="bar f-title hx-abs"
        style={{
          left: fx(0.3),
          width: fx(0.445),
          top: fy(0.208),
          height: fh(0.088),
        }}
      >
        <span>{featured ? text.T("npc", featured.id) : text.L("bonds")}</span>
        <span className="c num">
          {forged} / {sample.bonds.length}
        </span>
      </div>
      {featured ? (
        <>
          <img
            className="port a"
            src={I(`npc:${featured.id}`)}
            alt=""
            style={{
              left: fx(0.155),
              top: fy(0.2),
              width: fx(0.125),
              height: fh(0.6),
            }}
          />
          <div
            className="fq f-ui"
            style={{ left: fx(0.135), width: fx(0.165), top: fy(0.815) }}
          >
            {featured.forged ? (
              <span style={{ color: "#ffd631" }}>{text.L("forged")}</span>
            ) : (
              text.L("hearts", { a: featured.hearts, b: featured.max })
            )}
          </div>
        </>
      ) : (
        <div
          className="fq f-ui"
          style={{
            left: fx(0.135),
            width: fx(0.165),
            top: fy(0.47),
            color: "#8a8273",
          }}
        >
          {text.L("notMet")}
        </div>
      )}
      <div
        className="list hx-abs"
        style={{ left: fx(0.318), width: fx(0.525), top: fy(0.325) }}
      >
        {sample.bonds.map((bond) => {
          const name = bond.met
            ? (text.T("npc", bond.id) ?? "")
            : text.G("undiscovered");
          const state = status(bond);
          return (
            <HxTip
              key={bond.id}
              className={`p ${bond.met ? "" : "unmet"} a`}
              name={name}
              sub={bond.met ? (text.T("npc", bond.id, "d") ?? "") : ""}
              body={state}
              aria-label={`${name}, ${state}`}
            >
              <img className="f" src={I(`npc:${bond.id}`)} alt="" />
              <span className="t">
                <span className="n f-ui">{bond.met ? name : "???"}</span>
                <span className={`h f-ui num ${bond.forged ? "fg" : ""}`}>
                  <img
                    src={I(bond.hearts ? "icon:heart" : "icon:heartEmpty")}
                    alt=""
                  />
                  {bond.hearts} / {bond.max}
                </span>
              </span>
            </HxTip>
          );
        })}
      </div>
    </>
  );
}

export function HxBondsWidget(props: Readonly<WidgetProps>) {
  return (
    <HadesWidget
      {...props}
      type="g_hades_bonds"
      label={label}
      render={render}
    />
  );
}
