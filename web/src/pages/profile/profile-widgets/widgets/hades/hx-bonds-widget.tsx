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

const statusOf = (bond: HadesBond, text: HadesView["text"]) => {
  if (!bond.met) return text.L("notMet");
  if (bond.forged) return text.L("forged");
  return text.L("hearts", { a: bond.hearts, b: bond.max });
};

const PORTRAIT_SHIFT: Record<string, number> = {
  NPC_Cerberus_01: 5,
  NPC_Dusa_01: 25,
  NPC_Eurydice_01: 11,
  NPC_Orpheus_01: 6,
  NPC_Patroclus_01: 6,
  NPC_Persephone_Home_01: 8,
  NPC_Thanatos_01: 13,
};

const listLabel = ({ sample, text }: HadesView) =>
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

const label = (view: HadesView) => {
  if (view.size !== "1x2") return listLabel(view);
  const { sample, text } = view;
  const main = featuredOf(sample.bonds);
  return main
    ? `${text.L("bonds")}: ${text.T("npc", main.id)}, ${statusOf(main, text)}`
    : `${text.L("bonds")}: ${text.L("notMet")}`;
};

function renderMain({ sample, text, I }: HadesView) {
  const main = featuredOf(sample.bonds);
  const frame = <div className="frame-plum s1 over" />;
  if (!main) {
    return (
      <>
        <div className="bm-in" />
        <div className="bm none">
          <img src={I("icon:heartEmpty")} alt="" />
          <div className="nm">{text.L("bonds")}</div>
          <div className="st f-ui">{text.L("notMet")}</div>
        </div>
        {frame}
      </>
    );
  }
  const name = text.T("npc", main.id) ?? "";
  const state = statusOf(main, text);
  const portrait = I(`npc:${main.id}`);
  return (
    <>
      <div className="bm-in">
        <img className="bg" src={portrait} alt="" />
      </div>
      <div className="bm">
        <HxTip
          className="pt a"
          name={name}
          sub={text.T("npc", main.id, "d") ?? ""}
          body={text.L("hearts", { a: main.hearts, b: main.max })}
          aria-label={`${name}, ${state}`}
        >
          <img
            src={portrait}
            alt=""
            style={{
              transform: `translateY(-${PORTRAIT_SHIFT[main.id] ?? 0}%)`,
            }}
          />
        </HxTip>
        <div className="nm a">{name}</div>
        <div className="hs a" aria-hidden="true">
          {Array.from({ length: main.max }, (_, index) => (
            <img
              key={index}
              src={I(`icon:${index < main.hearts ? "heart" : "heartEmpty"}`)}
              alt=""
            />
          ))}
        </div>
        <div className={`st f-ui num a ${main.forged ? "forged" : ""}`}>
          {state}
        </div>
      </div>
      {frame}
    </>
  );
}

function render(view: HadesView) {
  if (view.size === "1x2") return renderMain(view);
  const { sample, text, I, U } = view;
  const featured = featuredOf(sample.bonds);
  const forged = sample.bonds.filter((bond) => bond.forged).length;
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
          const state = statusOf(bond, text);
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
