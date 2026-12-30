import { useTranslation } from "react-i18next";
import type { CSSProperties } from "react";
import {
  readTreasure,
  type StartingWeapon,
  type TreasureValue,
} from "./vampire-survivors-data";
import { gameName, uiText } from "./vampire-survivors-names";
import {
  Card,
  Fit,
  Sprite,
  Tipped,
  type Surface,
  SHORT_BELOW,
} from "./vampire-survivors-parts";
import {
  vampireSurvivorsWidget,
  type VampireSurvivorsView,
} from "./vampire-survivors-widget";

const POPUP = { width: 431, height: 576 };
const MOUTH_Y = 406;
const DISCS = [
  [0, 196],
  [-125, 115],
  [125, 115],
  [-162, 262],
  [162, 262],
];
const BEAM_COLORS = [
  "#dc0a1ea6",
  "#eb8210a0",
  "#eb8210a0",
  "#ebeb0a94",
  "#ebeb0a94",
];
const BEAM_FEET = [
  [0, 6.2],
  [-3.9, 6.1],
  [3.9, 6.1],
  [-7.5, 8.5],
  [7.5, 8.5],
];
const BEAM_TOP = -60;
const COINS = { small: 5, large: 14 };
const GOLDEN = 0.61803;
const MINI = { scale: 0.42, chestX: 84, top: -62, beams: 3 };

const spread = (index: number, step: number) =>
  (index * step * GOLDEN + step * 0.37) % 1;

function stage(surface: Surface, isMini: boolean) {
  const { width, height } = surface;
  const scale = isMini
    ? MINI.scale
    : Math.min(width / POPUP.width, height / POPUP.height);
  const spreadX = isMini
    ? scale
    : Math.max(scale, Math.min(width / POPUP.width, scale * 1.75));
  const center = isMini ? MINI.chestX : width / 2;
  const top = isMini ? MINI.top : (height - POPUP.height * scale) / 2;
  const mouth = top + MOUTH_Y * scale;
  const zoom = Math.max(1.5, Math.round(10.8 * scale) / 2);
  let border = 11;
  if (scale > 1) border = 22;
  else if (scale > 0.5) border = 16.5;
  return { scale, spreadX, center, top, mouth, zoom, border };
}

type Stage = ReturnType<typeof stage>;

function Beams({
  surface,
  layout,
  count,
}: Readonly<{ surface: Surface; layout: Stage; count: number }>) {
  const { center, top, mouth, zoom, scale, spreadX } = layout;
  const points = ([dx, dy]: number[], index: number) => {
    const half = BEAM_FEET[index][1] * zoom;
    const foot = center + BEAM_FEET[index][0] * zoom;
    const disc = center + dx * spreadX;
    const end =
      foot + ((disc - foot) * (BEAM_TOP - mouth)) / (top + dy * scale - mouth);
    return `${end - half},${BEAM_TOP} ${end + half},${BEAM_TOP} ${foot + half},${mouth} ${foot - half},${mouth}`;
  };
  return (
    <svg
      aria-hidden="true"
      className="vs-beams"
      width={surface.width}
      height={surface.height}
    >
      {DISCS.slice(0, count).map((disc, index) => (
        <polygon
          key={index}
          fill={BEAM_COLORS[index]}
          points={points(disc, index)}
        />
      ))}
    </svg>
  );
}

function Chest({ layout, row }: Readonly<{ layout: Stage; row: number }>) {
  const { center, mouth, zoom } = layout;
  return (
    <span
      aria-hidden="true"
      className="vs-sprite vs-chest"
      style={
        {
          left: center - 17 * zoom,
          top: mouth - 15 * zoom,
          width: 38 * zoom,
          height: 26 * zoom,
          backgroundSize: `${304 * zoom}px ${52 * zoom}px`,
          backgroundPositionY: -26 * zoom * row,
          "--vs-chest-run": `${-304 * zoom}px`,
          "--vs-chest-rest": `${-266 * zoom}px`,
        } as CSSProperties
      }
    />
  );
}

function Coins({
  view,
  layout,
  isMini,
}: Readonly<{
  view: VampireSurvivorsView;
  layout: Stage;
  isMini: boolean;
}>) {
  const zoom =
    Math.max(1, Math.round(layout.scale * 4) / 2) * (isMini ? 0.75 : 1);
  return Array.from(
    { length: isMini ? COINS.small : COINS.large },
    (_, index) => (
      <Sprite
        key={index}
        view={view}
        sheet="loot"
        name={(index % 4 === 3 ? "s" : "g") + [3, 2, 3, 1][index % 4]}
        zoom={zoom}
        className="vs-coin"
        style={
          {
            left: `${spread(index, 1) * (isMini ? 46 : 92) + 3}%`,
            top: `${(((index * 5) % 14) / 14) * 72 + 4}%`,
            rotate: `${Math.round(spread(index, 53) * 180)}deg`,
            animationDuration: `${(3 + spread(index, 71) * 3).toFixed(1)}s`,
            animationDelay: `${(-spread(index, 97) * 6).toFixed(1)}s`,
          } as CSSProperties
        }
      />
    )
  );
}

function Disc({
  view,
  entry,
  index,
  layout,
}: Readonly<{
  view: VampireSurvivorsView;
  entry: StartingWeapon;
  index: number;
  layout: Stage;
}>) {
  const { t, i18n: locale } = useTranslation("user_profile");
  const { scale, spreadX, center, top } = layout;
  const size = Math.round(64 * scale);
  const [dx, dy] = DISCS[index];
  const name =
    gameName(view.names, locale.language, "weapon", entry.weapon) ??
    entry.weapon;
  const detail = entry.value
    ? t(
        entry.byRuns
          ? "widget_vampire_survivors_runs_count"
          : "widget_vampire_survivors_clears_count",
        { total: view.text.number(entry.value) }
      )
    : undefined;
  const rays = (angles: number[], length: number) =>
    angles.map((angle) => (
      <i
        key={angle}
        style={{
          height: length,
          transform: `rotate(${angle + index * 17}deg)`,
        }}
      />
    ));
  return (
    <Tipped
      view={view}
      title={name}
      text={detail}
      className="vs-disc vs-in"
      style={{
        width: size,
        height: size,
        left: center + dx * spreadX - size / 2,
        top: top + dy * scale - size / 2,
        animationDelay: `${350 + index * 90}ms`,
      }}
    >
      <span className="vs-spin" style={{ animationDelay: `${-index * 1.3}s` }}>
        {rays([0, 90, 180, 270], 78 * scale)}
        {rays([45, 135, 225, 315], 42 * scale)}
      </span>
      <Sprite
        view={view}
        sheet="loot"
        name="disc"
        zoom={size / 32}
        className="vs-disc__back"
      />
      <span className="vs-disc__icon">
        <Fit
          view={view}
          sheet="icons"
          name={view.names.weapons[entry.weapon]}
          width={size * 0.62}
          height={size * 0.62}
          max={4}
        />
      </span>
      {entry.value > 0 && (
        <span
          className="vs-disc__num"
          style={{ fontSize: Math.max(16, 26 * scale) }}
        >
          ×{view.text.number(entry.value)}
        </span>
      )}
    </Tipped>
  );
}

function Treasure({
  view,
  value,
  surface,
}: Readonly<{
  view: VampireSurvivorsView;
  value: TreasureValue;
  surface: Surface;
}>) {
  const { t, i18n: locale } = useTranslation("user_profile");
  const isMini = view.box.h < SHORT_BELOW;
  const layout = stage(surface, isMini);
  const { scale, border, top } = layout;
  const gold = view.text.number(value.gold);
  const fontSize = Math.max(22, Math.round(3 * scale) * 11);
  const beams = isMini ? MINI.beams : value.weapons.length;
  return (
    <div
      className="vs-panel vs-orn"
      style={{ "--vs-border": `${border}px` } as CSSProperties}
    >
      <div className="vs-clip" style={{ inset: border * 0.3 }}>
        <div style={{ position: "absolute", inset: -border * 0.3 }}>
          <Chest layout={layout} row={0} />
          <Beams surface={surface} layout={layout} count={beams} />
        </div>
      </div>
      {isMini ? (
        <>
          <Chest layout={layout} row={1} />
          <Coins view={view} layout={layout} isMini />
          <div className="vs-mini">
            <span className="vs-lime vs-mini__figure">
              {view.text.number(value.chests)}
            </span>
            <span className="vs-dim vs-mini__label">
              {t("widget_vampire_survivors_five_item_chests")}
            </span>
          </div>
        </>
      ) : (
        <>
          <Coins view={view} layout={layout} isMini={false} />
          <Chest layout={layout} row={1} />
          {value.weapons.map((entry, index) => (
            <Disc
              key={entry.weapon}
              view={view}
              entry={entry}
              index={index}
              layout={layout}
            />
          ))}
          <Tipped
            view={view}
            title={uiText(view.names, locale.language, "gold")}
            text={gold}
            className="vs-gold-total"
            style={{ top: top + 514 * scale - fontSize / 2 }}
          >
            <span
              className="vs-row vs-lime"
              style={{ gap: 8 * scale, fontSize }}
            >
              {gold}
              <Sprite
                view={view}
                sheet="loot"
                name="g0"
                zoom={Math.max(1, Math.round(scale * 4) / 2)}
              />
            </span>
          </Tipped>
        </>
      )}
    </div>
  );
}

export const VampireSurvivorsTreasureWidget =
  vampireSurvivorsWidget<TreasureValue>({
    type: "g_vampire_survivors_treasure",
    needsNames: true,
    hasControls: true,
    read: readTreasure,
    summary: (value, text) =>
      text.t("widget_vampire_survivors_treasure_summary", {
        weapons: text.number(value.weapons.length),
        gold: text.number(value.gold),
        chests: text.number(value.chests),
      }),
    render: (value, view) => (
      <Card view={view}>
        {(surface) => <Treasure view={view} value={value} surface={surface} />}
      </Card>
    ),
  });
