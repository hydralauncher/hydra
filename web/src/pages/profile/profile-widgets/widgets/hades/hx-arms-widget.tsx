import type { WidgetProps } from "../widget-props";
import { HadesWidget, HxTip, type HadesView } from "./hades-widget";
import type { HadesArm } from "./hades-types";

const WIDE_COLUMNS = 6;
const NARROW_COLUMNS = 3;
const NARROW_ROWS = 2;

const label = ({ sample, text }: HadesView) =>
  `${text.G("arms")}: ` +
  sample.arms
    .filter((arm) => arm.unlocked)
    .map(
      (arm) =>
        `${text.T("weapon", arm.id)} (${arm.aspects.filter((aspect) => aspect.unlocked).length}/4)`
    )
    .join(", ");

function render({ sample, size, text, I }: HadesView) {
  const wide = size === "4x2";
  const renderArm = (arm: HadesArm) => {
    const equipped = arm.aspects[(arm.equipped || 1) - 1] ?? arm.aspects[0];
    const aspects = arm.aspects.map((aspect) => {
      const isEquipped = aspect.i === arm.equipped && arm.unlocked;
      const name = aspect.unlocked
        ? (text.T("aspect", aspect.trait) ?? "")
        : text.G("locked");
      return (
        <HxTip
          key={aspect.i}
          className={`as ${aspect.unlocked ? "" : "lock"} ${isEquipped ? "eq" : ""}`}
          name={name}
          sub={
            aspect.unlocked
              ? `${text.L("level", { n: aspect.level })} / ${aspect.max}`
              : ""
          }
          body={isEquipped ? text.L("equipped") : ""}
          aria-label={
            aspect.unlocked
              ? `${name}, ${text.L("level", { n: aspect.level })}`
              : name
          }
        >
          <img src={I(`aspect:${aspect.trait}`)} alt="" />
          {aspect.unlocked ? (
            <>
              <img className="thi" src={I("trayHi")} alt="" />
              <span className="lv f-ui num">{aspect.level}</span>
            </>
          ) : null}
        </HxTip>
      );
    });
    const portrait = I(`wport:${arm.id}:${arm.unlocked ? arm.equipped : 1}`);
    const art = (
      <div
        className="strip"
        style={
          portrait
            ? { backgroundImage: `url(${JSON.stringify(portrait)})` }
            : undefined
        }
      />
    );
    const names = (
      <>
        <div className="wn f-ui">{text.T("weapon", arm.id)}</div>
        {arm.unlocked ? (
          <div className="an f-ui">
            {equipped ? text.T("aspect", equipped.trait) : null}
          </div>
        ) : (
          <div className="lk f-ui">
            <img src={I("icon:locked")} alt="" />
            {text.L("locked")}
          </div>
        )}
      </>
    );
    const lock = arm.unlocked ? "" : "lock";
    return wide ? (
      <div key={arm.id} className={`wp v ${lock} a`}>
        <div className="row">
          {art}
          <div className="asps">{arm.unlocked ? aspects : null}</div>
        </div>
        <div className="info">{names}</div>
      </div>
    ) : (
      <div key={arm.id} className={`wp ${lock} a`}>
        {art}
        <div className="info">
          {names}
          {arm.unlocked ? <div className="asps">{aspects}</div> : null}
        </div>
      </div>
    );
  };
  return (
    <div className={`body ar ${wide ? "w" : ""}`}>
      <div
        className="grid"
        style={{
          gridTemplateColumns: `repeat(${wide ? WIDE_COLUMNS : NARROW_COLUMNS},minmax(0,1fr))`,
          gridTemplateRows: `repeat(${wide ? 1 : NARROW_ROWS},1fr)`,
        }}
      >
        {sample.arms.map(renderArm)}
      </div>
    </div>
  );
}

export function HxArmsWidget(props: Readonly<WidgetProps>) {
  return (
    <HadesWidget {...props} type="g_hades_arms" label={label} render={render} />
  );
}
