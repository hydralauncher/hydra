import type { WidgetProps } from "../widget-props";
import { FAMILIAR_STATS, NAT } from "./hades2-constants";
import { Hx2Img, Hx2Video } from "./hades2-media";
import { BannerLabel } from "./hades2-parts";
import { Hades2Widget, Hx2Tip, type Hades2View } from "./hades2-widget";
import type { Hades2Familiar } from "./hades2-types";

const WINDOW_RATIO = 213 / 200;
const TITLE_TOP = { small: 5, large: 20 };
const ROW_TOP = { small: 46, large: 98 };
const FAMILIAR_SUFFIX = "Familiar";

const nameKey = (id: string) => id.replace(FAMILIAR_SUFFIX, "").toLowerCase();

const countOn = (items: readonly Hades2Familiar[]) =>
  items.filter((item) => item.on).length;

const label = ({ data, text }: Hades2View) =>
  `${text.G("FamiliarShopScreen_Title")}: ${text.L("fams", { a: countOn(data.familiars.items), b: data.familiars.items.length })}`;

function Stats({
  view,
  familiar,
}: Readonly<{ view: Hades2View; familiar: Hades2Familiar }>) {
  const key = nameKey(familiar.id);
  const levels = new Map(
    Object.entries(familiar.stats).map(([name, level]) => [
      name.toLowerCase(),
      level,
    ])
  );
  return (
    <span className="st">
      {(FAMILIAR_STATS[key] ?? []).map((stat) => {
        const level = levels.get(stat) ?? 0;
        return (
          <span key={stat} className={level ? "s" : "s off"}>
            <Hx2Img src={view.icon(`famst_${key}_${stat}`)} />
            {level ? <i>{level}</i> : null}
          </span>
        );
      })}
    </span>
  );
}

function FamiliarButton({
  view,
  familiar,
  small,
}: Readonly<{ view: Hades2View; familiar: Hades2Familiar; small: boolean }>) {
  const { text, data } = view;
  const equipped = data.familiars.equipped === familiar.id;
  const name = familiar.on
    ? (text.T("fam", familiar.id) ?? familiar.id)
    : "? ? ?";
  const prefix = equipped ? `${text.L("equipped")} · ` : "";
  const sub = familiar.on
    ? `${prefix}${text.L("level", { n: familiar.ups })}`
    : text.L("locked");
  const width = small ? 80 : 120;
  const classes = ["f", "a", familiar.on ? "" : "off", equipped ? "eq" : ""];
  return (
    <Hx2Tip
      className={classes.filter(Boolean).join(" ")}
      name={name}
      sub={sub}
      body={familiar.on ? text.T("fam", familiar.id, "d") : null}
    >
      <span
        className="win"
        style={{ width, height: Math.round(width * WINDOW_RATIO) }}
      >
        <Hx2Img className="wf" src={view.src("ui/window.webp")} />
        <Hx2Img
          className="pic"
          src={view.icon(`fam_${nameKey(familiar.id)}`)}
        />
      </span>
      {small ? null : (
        <>
          <BannerLabel view={view} className="rb">
            {name}
          </BannerLabel>
          <Stats view={view} familiar={familiar} />
        </>
      )}
    </Hx2Tip>
  );
}

function render(view: Hades2View) {
  const small = view.size === "2x1";
  const frame = small ? "fam_2x1" : "fam_3x2";
  const [, natH] = NAT[small ? "2x1" : "3x2"];
  const kind = small ? "small" : "large";
  return (
    <>
      <Hx2Video
        className="frame"
        src={view.src(`ui/${frame}.mp4`)}
        poster={view.src(`ui/${frame}.jpg`)}
        reduced={view.reduced}
      />
      <div
        className={small ? "bt bt--small a" : "bt a"}
        style={{ top: (TITLE_TOP[kind] * view.height) / natH }}
      >
        {view.text.G("FamiliarShopScreen_Title")}
      </div>
      <div
        className={small ? "row row--small" : "row"}
        style={{ top: ROW_TOP[kind] + (view.height - natH) / 2 }}
      >
        {view.data.familiars.items.map((familiar) => (
          <FamiliarButton
            key={familiar.id}
            view={view}
            familiar={familiar}
            small={small}
          />
        ))}
      </div>
    </>
  );
}

export function HxFamiliarsWidget(props: Readonly<WidgetProps>) {
  return (
    <Hades2Widget
      {...props}
      type="g_hades2_familiars"
      label={label}
      render={render}
    />
  );
}
