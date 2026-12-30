import { isRecord } from "../slot-game/slot-section";
import {
  geometryDashWidget,
  type GeometryDashView,
} from "./geometry-dash-widget";
import {
  ICON_KINDS,
  count,
  counts,
  readColors,
  type IconColors,
} from "./geometry-dash-data";
import {
  Backdrop,
  Icon,
  Sprite,
  Stage,
  Text,
  useIconLooks,
} from "./geometry-dash-parts";

const STATS = [
  ["stars", "star"],
  ["moons", "moon"],
  ["secretCoins", "coin"],
  ["userCoins", "userCoin"],
  ["demons", "demon"],
  ["diamonds", "diamond"],
] as const;
const CLASSIC = [
  ["easy", 1],
  ["normal", 2],
  ["hard", 3],
  ["harder", 4],
  ["insane", 5],
] as const;
const DEMONS = [
  ["easy_demon", 7],
  ["medium_demon", 8],
  ["hard_demon", 6],
  ["insane_demon", 9],
  ["extreme_demon", 10],
] as const;

interface Profile {
  stats: number[];
  iconType: number;
  icons: number[];
  colors: IconColors;
  classic: number[];
  demons: number[];
  weekly: number;
}

function Cell({
  view,
  label,
  value,
  face,
  tag,
}: Readonly<{
  view: GeometryDashView;
  label: string;
  value: number;
  face?: number;
  tag?: string;
}>) {
  return (
    <div
      className="gd-cell"
      role="img"
      aria-label={`${label}: ${view.text.number(value)}`}
      style={{ opacity: value ? 1 : 0.45 }}
    >
      {tag ? (
        <div className="gd-cell__tag">
          <Text view={view} px={11} max={46}>
            {tag}
          </Text>
        </div>
      ) : (
        <Sprite view={view} name={`face${face}`} height={34} />
      )}
      <Text view={view} px={13}>
        {view.text.number(value)}
      </Text>
    </div>
  );
}

function Card({
  profile,
  view,
}: Readonly<{ profile: Profile; view: GeometryDashView }>) {
  const { t, number } = view.text;
  const { player } = useIconLooks(view, profile.colors);

  return (
    <Stage
      view={view}
      width={378}
      height={338}
      background={
        <Backdrop view={view} image="gradient" color="rgb(0, 46, 118)" />
      }
    >
      <div
        className="gd-profile"
        style={{ backgroundImage: `url(${view.art.src("profile_panel")})` }}
      >
        {player.defs}
        <div className="gd-profile__stats">
          {STATS.map(([key, icon], index) => (
            <div
              key={key}
              className="gd-profile__stat"
              role="img"
              aria-label={`${t(`widget_geometry_dash_${key}`)}: ${number(profile.stats[index])}`}
            >
              <Text view={view} px={13} max={31}>
                {number(profile.stats[index])}
              </Text>
              <Sprite view={view} name={icon} height={17} />
            </div>
          ))}
        </div>
        <div className="gd-slab gd-profile__forms">
          {ICON_KINDS.map((kind, index) => (
            <Icon
              key={kind}
              view={view}
              kind={kind}
              id={profile.icons[index]}
              size={32}
              look={player}
              label={t(`widget_geometry_dash_${kind}`)}
            />
          ))}
        </div>
        <div className="gd-profile__row">
          <Text view={view} px={14} font="gold_font">
            {t("widget_geometry_dash_classic_levels")}
          </Text>
          <div className="gd-slab gd-profile__cells">
            {CLASSIC.map(([key, face], index) => (
              <Cell
                key={key}
                view={view}
                label={t(`widget_geometry_dash_${key}`)}
                face={face}
                value={profile.classic[index]}
              />
            ))}
          </div>
        </div>
        <div className="gd-profile__row">
          <Text view={view} px={14} font="gold_font">
            {t("widget_geometry_dash_demons")}
          </Text>
          <div className="gd-slab gd-profile__cells">
            {DEMONS.map(([key, face], index) => (
              <Cell
                key={key}
                view={view}
                label={t(`widget_geometry_dash_${key}`)}
                face={face}
                value={profile.demons[index]}
              />
            ))}
            <Cell
              view={view}
              label={t("widget_geometry_dash_weekly_demons")}
              tag={t("widget_geometry_dash_weekly")}
              value={profile.weekly}
            />
          </div>
        </div>
      </div>
    </Stage>
  );
}

export const GeometryDashProfileWidget = geometryDashWidget<Profile>({
  type: "g_gd_profile",
  needsNames: true,
  hasControls: true,
  read: (data) => {
    if (!isRecord(data.colors)) return null;
    return {
      stats: STATS.map(([key]) => count(data[key])),
      iconType: count(data.iconType),
      icons: counts(data.icons, ICON_KINDS.length),
      colors: readColors(data.colors),
      classic: counts(data.classic, CLASSIC.length),
      demons: counts(data.demonList, DEMONS.length),
      weekly: count(data.weekly),
    };
  },
  summary: (profile, { t, number }) =>
    t("widget_geometry_dash_profile_summary", {
      stars: number(profile.stats[0]),
      demons: number(profile.stats[4]),
      diamonds: number(profile.stats[5]),
    }),
  render: (profile, view) => <Card profile={profile} view={view} />,
});
