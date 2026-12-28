import type { WidgetProps } from "../widget-props";
import {
  GODLIST,
  GOD_BOON_RARITIES,
  GOD_BOON_STEP,
  LOOT_COLOR,
  godName,
} from "./hades2-constants";
import { Hx2Img, Hx2Video } from "./hades2-media";
import { BoonTile, coverRect } from "./hades2-parts";
import { Hades2Widget, type Hades2View } from "./hades2-widget";

const SCENE_WIDTH = 1152;
const SCENE_HEIGHT = 636;
const NONE_SYMBOLS = 6;
const SLOT_COUNT = 3;
const FALLBACK_COLOR = [127, 240, 199] as const;

interface GodCount {
  id: string;
  n: number;
}

const rankGods = (gods: Record<string, number>): GodCount[] =>
  GODLIST.map((id) => ({ id, n: gods[id] ?? 0 })).sort((a, b) => b.n - a.n);

const pickGod = (gods: Record<string, number>): GodCount | null => {
  const top = rankGods(gods)[0];
  return top?.n ? top : null;
};

const label = ({ data, text }: Hades2View) => {
  const fav = pickGod(data.gods);
  if (!fav) return text.L("noPicks");
  return `${text.L("favGod")}: ${text.T("god", fav.id)}, ${text.L("picked", { n: text.N(fav.n) })}`;
};

function Empty({ view }: Readonly<{ view: Hades2View }>) {
  return (
    <>
      <Hx2Img className="cover dim" src={view.src("god/olympus.jpg")} />
      <div className="none">
        <div className="syms">
          {GODLIST.slice(0, NONE_SYMBOLS).map((id) => (
            <Hx2Img key={id} src={view.src(`god/sym_${godName(id)}.webp`)} />
          ))}
        </div>
        <div className="t a">{view.text.L("noPicks")}</div>
      </div>
    </>
  );
}

function Slots({ view, god }: Readonly<{ view: Hades2View; god: string }>) {
  const { text, data } = view;
  const color = LOOT_COLOR[god] ?? FALLBACK_COLOR;
  return (
    <div className="slots">
      {(data.godBoons[god] ?? []).slice(0, SLOT_COUNT).map((boon) => (
        <div key={boon.id} className="bs a">
          <Hx2Img className="bk" src={view.src("god/slot.webp")} />
          <BoonTile
            view={view}
            id={boon.id}
            size={70}
            rarity={
              GOD_BOON_RARITIES[
                Math.min(
                  GOD_BOON_RARITIES.length - 1,
                  Math.floor(boon.n / GOD_BOON_STEP)
                )
              ]
            }
            name={text.T("boon", boon.id) ?? boon.id}
            sub={text.T("god", god) ?? undefined}
            body={text.T("boon", boon.id, "d")}
            color={`rgb(${color.join(",")})`}
          />
          <div className="tx">
            <b>{text.T("boon", boon.id)}</b>
            <span>{text.L("picked", { n: text.N(boon.n) })}</span>
          </div>
        </div>
      ))}
    </div>
  );
}

function render(view: Hades2View) {
  const { data, size, text, reduced } = view;
  const fav = pickGod(data.gods);
  if (!fav) return <Empty view={view} />;
  const wide = size === "4x2";
  const zoom = wide ? 1.05 : 1;
  const god = fav.id;
  const video = coverRect(
    {
      left: 0,
      top: wide ? -52 : -50,
      width: SCENE_WIDTH * zoom,
      height: SCENE_HEIGHT * zoom,
    },
    view,
    0,
    0
  );
  return (
    <>
      <div className="scene">
        <Hx2Video
          src={view.src(`god/fav_${godName(god)}.mp4`)}
          reduced={reduced}
          style={video.style}
        />
      </div>
      <div className={wide ? "shade shade--wide" : "shade shade--compact"} />
      {wide ? (
        <div className="title title--wide">
          <div className="t a">
            {text.G(`UpgradeChoiceMenu_Title_${god}`) || text.L("favGod")}
          </div>
          <Hx2Img className="a" src={view.src("god/header.webp")} />
          <div className="ct a">{text.L("picked", { n: text.N(fav.n) })}</div>
        </div>
      ) : (
        <div className="title title--compact">
          <div className="t a">
            {text.L("favOf", { g: text.T("god", god) ?? god })}
          </div>
          <Hx2Img className="a" src={view.src("god/header.webp")} />
          <div className="ct a">{text.T("god", god, "d")}</div>
        </div>
      )}
      {wide ? <Slots view={view} god={god} /> : null}
    </>
  );
}

export function HxFavoriteGodWidget(props: Readonly<WidgetProps>) {
  return (
    <Hades2Widget
      {...props}
      type="g_hades2_favorite_god"
      label={label}
      render={render}
    />
  );
}
