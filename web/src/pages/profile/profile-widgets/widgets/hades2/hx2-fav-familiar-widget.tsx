import type { WidgetProps } from "../widget-props";
import {
  FALLBACK_FAMILIAR,
  PET_BY_FAMILIAR,
  PET_LOOKS,
  PET_PREFIX,
  PET_SIZE,
} from "./hades2-constants";
import { Hx2Video } from "./hades2-media";
import { BannerLabel } from "./hades2-parts";
import { Hades2Widget, Hx2Tip, type Hades2View } from "./hades2-widget";
import type { Hades2Familiar, Hades2Familiars } from "./hades2-types";

const DEFAULT_LOOK = "Default";

interface Favorite {
  familiar: Hades2Familiar;
  pet: string;
  look: string;
  index: number;
  equipped: boolean;
}

const pickFavorite = (familiars: Hades2Familiars): Favorite => {
  const known = familiars.items.filter((item) => item.id in PET_BY_FAMILIAR);
  const familiar = known.find((item) => item.id === familiars.equipped) ??
    known.find((item) => item.on) ??
    known.find((item) => item.id === FALLBACK_FAMILIAR) ?? {
      id: FALLBACK_FAMILIAR,
      on: false,
      stats: {},
      ups: 0,
    };
  const pet = PET_BY_FAMILIAR[familiar.id];
  const looks = PET_LOOKS[pet];
  const worn = familiars.costumes[familiar.id];
  const look = worn && looks.includes(worn) ? worn : DEFAULT_LOOK;
  return {
    familiar,
    pet,
    look,
    index: looks.indexOf(look),
    equipped: familiars.equipped === familiar.id,
  };
};

const label = ({ data, text }: Hades2View) => {
  const { familiar, look } = pickFavorite(data.familiars);
  if (!familiar.on) return `${text.L("favFamiliar")}: ${text.L("locked")}`;
  const costume =
    look === DEFAULT_LOOK
      ? ""
      : ` (${text.T("costume", PET_PREFIX[familiar.id] + look)})`;
  return `${text.L("favFamiliar")}: ${text.T("fam", familiar.id)}${costume}`;
};

function render(view: Hades2View) {
  const { data, size, text, reduced } = view;
  const { familiar, pet, look, index, equipped } = pickFavorite(data.familiars);
  const small = size === "1x1";
  const [clipWidth, clipHeight] = PET_SIZE[pet];
  const name = familiar.on
    ? (text.T("fam", familiar.id) ?? familiar.id)
    : "? ? ?";
  const costume = familiar.on
    ? (text.T("costume", PET_PREFIX[familiar.id] + look) ?? look)
    : text.L("locked");
  const prefix = equipped ? `${text.L("equipped")} · ` : "";
  const width = small ? 236 : 400;
  const height = Math.round((width * clipHeight) / clipWidth);
  const tiles = PET_LOOKS[pet].length;
  const bed = (
    <Hx2Tip
      className={familiar.on ? "ph a" : "ph a off"}
      style={{ width }}
      name={name}
      sub={familiar.on ? `${prefix}${costume}` : text.L("locked")}
      body={familiar.on ? text.T("fam", familiar.id, "d") : null}
    >
      <span className="bd" style={{ height }}>
        <Hx2Video
          className="pv"
          src={view.src(`pets/${pet}.webm`)}
          reduced={reduced}
          play={familiar.on}
          style={{ height: `${tiles * 100}%`, top: `${-index * 100}%` }}
        />
      </span>
    </Hx2Tip>
  );

  if (small) {
    return (
      <>
        <div className="row row--small">{bed}</div>
        <BannerLabel view={view} className="rb1 a">
          {name}
        </BannerLabel>
      </>
    );
  }
  return (
    <>
      <Hx2Video
        className="frame"
        src={view.src("ui/fam_2x2.mp4")}
        poster={view.src("ui/fam_2x2.jpg")}
        reduced={reduced}
      />
      <div className="bt a">{text.L("favFamiliar")}</div>
      <div className="row">{bed}</div>
      <BannerLabel view={view} className="rb a">
        {name}
        <small>{costume}</small>
      </BannerLabel>
    </>
  );
}

export function HxFavFamiliarWidget(props: Readonly<WidgetProps>) {
  return (
    <Hades2Widget
      {...props}
      type="g_hades2_fav_familiar"
      label={label}
      render={render}
    />
  );
}
