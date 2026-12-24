import { count, readIds, readTallies } from "./dave-data";
import { fitGrid } from "./dave-layout";
import type { DaveNames } from "./dave-names";
import { delay, Picture } from "../slot-game/stats-parts";
import {
  Backdrop,
  Frames,
  Label,
  Line,
  Meter,
  PixelIcon,
  SheetCell,
  Tally,
} from "./dave-parts";
import { daveWidget } from "./dave-widget";

const WEAPON_STAGGER_SECONDS = 0.12;
const FIGURE_STAGGER_SECONDS = 0.15;
const CARD_STAGGER_SECONDS = 0.12;
const AREA_STAGGER_SECONDS = 0.05;
const TOKEN_SPIN_SECONDS = 1.6;
const TOP_WEAPONS = 4;
const AREAS = [1, 2, 3, 7, 4, 5, 9, 6, 10, 8] as const;
const STARS = [0, 1, 2];
const CARD = { w: 98, h: 130, gap: 7 };
const BOSS_CELL = { w: 33, h: 64 };
const FIGURE_CELL = { w: 58, h: 48 };

interface Weapon {
  name: string;
  icon: string;
  count: number;
}

const topWeapons = (value: unknown, names: DaveNames): Weapon[] => {
  const byName = new Map<string, Weapon>();
  for (const [id, total] of readTallies(value)) {
    const known = names.weapons[id];
    if (!known) continue;
    const [icon, name] = known;
    const weapon = byName.get(name);
    if (weapon) weapon.count += total;
    else byName.set(name, { name, icon, count: total });
  }
  return [...byName.values()]
    .sort((a, b) => b.count - a.count)
    .slice(0, TOP_WEAPONS);
};

const KILLS_WIDE_PX = 800;

export const DaveKillsWidget = daveWidget({
  type: "g_dave_kills",
  read: (data, names) => {
    const total = count(data.total);
    return total ? { total, weapons: topWeapons(data.weapons, names) } : null;
  },
  summary: ({ total, weapons }, { t, number }) =>
    [
      t("widget_dave_kills_summary", { total: number(total) }),
      ...weapons.map((weapon) => `${weapon.name}: ${number(weapon.count)}.`),
    ].join(" "),
  render: ({ total, weapons }, view) => {
    const { box } = view;
    const { t, number } = view.text;
    const isWide = box.w >= KILLS_WIDE_PX;
    const headWidth = isWide ? Math.min(330, box.w * 0.27) : box.w - 32;
    const figureWidth = isWide ? headWidth : headWidth * 0.56;
    const nameWidth = isWide ? box.w - headWidth - 390 : box.w - 206;
    return (
      <div className={isWide ? "dave-kills dave-kills--wide" : "dave-kills"}>
        <div className="dave-kills__head" style={{ width: headWidth }}>
          <Line
            width={figureWidth - 8}
            size={isWide ? 124 : 72}
            className="dave-hero"
          >
            {number(total)}
          </Line>
          <Label
            width={isWide ? headWidth : headWidth - figureWidth - 14}
            size={isWide ? 32 : 22}
            wraps={!isWide}
          >
            {t("widget_dave_fish_defeated", { count: total })}
          </Label>
          {weapons.length > 0 && isWide && (
            <Line width={headWidth} size={20} className="dave-kills__note">
              {t("widget_dave_top_weapons")}
            </Line>
          )}
        </div>
        <div className="dave-kills__list">
          {weapons.map((weapon, index) => (
            <div key={weapon.name} className="dave-kills__weapon">
              <span className="dave-kills__icon">
                <Picture view={view} id="ui/weapon-box" />
                <PixelIcon
                  view={view}
                  id={`weapon/${weapon.icon}`}
                  width={isWide ? 146 : 76}
                  height={isWide ? 58 : 38}
                />
              </span>
              <span className="dave-kills__bar">
                <Line width={nameWidth} size={20}>
                  {weapon.name}
                </Line>
                <Meter
                  share={weapon.count / weapons[0].count}
                  wait={index * WEAPON_STAGGER_SECONDS}
                />
              </span>
              <Line
                width={isWide ? 110 : 54}
                size={isWide ? 40 : 28}
                className="dave-kills__count"
              >
                {number(weapon.count)}
              </Line>
            </div>
          ))}
        </div>
      </div>
    );
  },
});

const ownedOf = (value: unknown, order: readonly number[]) => {
  const ids = readIds(value);
  const owned = order.map((id) => ids.has(id));
  const total = owned.filter(Boolean).length;
  return total ? { owned, total } : null;
};

export const DaveBossesWidget = daveWidget({
  type: "g_dave_bosses",
  needsNames: true,
  read: (data, names) => ownedOf(data.ids, names.bosses),
  summary: ({ owned, total }, { t }) =>
    t("widget_dave_bosses_summary", { total, all: owned.length }),
  render: ({ owned, total }, view) => {
    const { box, isWide, text } = view;
    const width = isWide ? 232 : 112;
    const { columns, scale } = fitGrid(
      owned.length,
      BOSS_CELL,
      { x: 9, y: 8 },
      { w: box.w - width - 16, h: box.h - 27 }
    );
    return (
      <div className="dave-shelf">
        <Tally
          width={width}
          size={76}
          wraps={!isWide}
          figure={`${total}/${owned.length}`}
          label={text.t("widget_dave_bosses_beaten")}
        />
        <div
          className="dave-shelf__grid"
          style={{ gridTemplateColumns: `repeat(${columns}, max-content)` }}
        >
          {owned.map((isLit, column) => (
            <span
              key={column}
              className={isLit ? "dave-boss dave-boss--beaten" : "dave-boss"}
            >
              <SheetCell
                view={view}
                id="sheet/bosses"
                columns={owned.length}
                column={column}
                isLit={isLit}
                scale={scale}
              />
            </span>
          ))}
        </div>
      </div>
    );
  },
});

export const DaveKaijuWidget = daveWidget({
  type: "g_dave_kaiju",
  needsNames: true,
  read: (data, names) => ownedOf(data.ids, names.figures),
  summary: ({ owned, total }, { t }) =>
    t("widget_dave_kaiju_summary", { total, all: owned.length }),
  render: ({ owned, total }, view) => {
    const { box, isWide, text } = view;
    const width = isWide ? 222 : 112;
    const { columns, scale } = fitGrid(
      owned.length,
      FIGURE_CELL,
      { x: 5, y: 13 },
      { w: box.w - width - 12, h: box.h - 32 }
    );
    return (
      <div className="dave-shelf">
        <Tally
          width={width}
          size={80}
          wraps={!isWide}
          figure={`${total}/${owned.length}`}
          label={text.t("widget_dave_kaiju_figures")}
        />
        <div
          className="dave-shelf__grid"
          style={{ gridTemplateColumns: `repeat(${columns}, max-content)` }}
        >
          {owned.map((isLit, column) => (
            <span
              key={column}
              className={
                isLit ? "dave-figure dave-figure--found" : "dave-figure"
              }
            >
              <SheetCell
                view={view}
                id="sheet/kaiju"
                columns={owned.length}
                column={column}
                isLit={isLit}
                scale={scale}
                style={
                  isLit ? delay(column * FIGURE_STAGGER_SECONDS) : undefined
                }
              />
            </span>
          ))}
        </div>
      </div>
    );
  },
});

const totalFish = (names: DaveNames) => Object.keys(names.fish).length;

export const DaveStarsWidget = daveWidget({
  type: "g_dave_stars",
  needsNames: true,
  read: (data, names) => {
    const ids = [...readIds(data.ids)].filter((id) => id in names.fish);
    if (!ids.length) return null;
    const bosses = new Set(names.bosses);
    const rank = (id: number) => (bosses.has(id) ? 0 : 1);
    return {
      ids: ids.sort((a, b) => rank(a) - rank(b) || b - a),
      all: totalFish(names),
    };
  },
  summary: ({ ids, all }, { t }) =>
    t("widget_dave_stars_summary", { total: ids.length, all }),
  render: ({ ids, all }, view) => {
    const { box, isWide, text } = view;
    const width = isWide ? Math.min(310, box.w * 0.36) : 138;
    const columns = Math.max(
      1,
      Math.floor((box.w - width - 8) / (CARD.w + CARD.gap))
    );
    const rows = Math.max(1, Math.floor((box.h - 32) / (CARD.h + CARD.gap)));
    return (
      <div className="dave-shelf">
        <Tally
          width={width}
          size={132}
          wraps={!isWide}
          figure={text.number(ids.length)}
          label={text.t("widget_dave_three_star_cards", { count: ids.length })}
          note={text.t("widget_dave_of_fish_cards", { total: all })}
          extra={
            <span className="dave-stars__marks">
              {STARS.map((star) => (
                <Picture key={star} view={view} id="ui/star" />
              ))}
            </span>
          }
        />
        <div
          className="dave-shelf__grid"
          style={{
            gap: CARD.gap,
            gridTemplateColumns: `repeat(${Math.min(columns, ids.length)}, ${CARD.w}px)`,
          }}
        >
          {ids.slice(0, columns * rows).map((id, index) => (
            <span key={id} className="dave-stars__card">
              <Picture view={view} id="ui/card" />
              <span className="dave-stars__row">
                {STARS.map((star) => (
                  <Picture key={star} view={view} id="ui/card-star" />
                ))}
              </span>
              <PixelIcon view={view} id={`fish/${id}`} width={88} height={78} />
              <i style={delay((index % columns) * CARD_STAGGER_SECONDS)} />
            </span>
          ))}
        </div>
      </div>
    );
  },
});

export const DaveFishWidget = daveWidget({
  type: "g_dave_fish",
  needsNames: true,
  read: (data, names) => {
    const ids = readIds(data.ids);
    const areas = new Map(AREAS.map((area) => [area as number, [0, 0]]));
    let total = 0;
    for (const [id, [area]] of Object.entries(names.fish)) {
      const tally = areas.get(area);
      if (!tally) continue;
      tally[1] += 1;
      if (!ids.has(Number(id))) continue;
      tally[0] += 1;
      total += 1;
    }
    return total ? { total, all: totalFish(names), areas } : null;
  },
  summary: ({ total, all, areas }, { t }) =>
    [
      t("widget_dave_fish_summary", { total, all }),
      ...Array.from(
        areas,
        ([area, [owned, cards]]) =>
          `${t(`widget_dave_area_${area}`)}: ${owned}/${cards}.`
      ),
    ].join(" "),
  render: ({ total, all, areas }, view) => {
    const { box, isSmall, isWide } = view;
    const { t } = view.text;
    if (isSmall) {
      return (
        <div className="dave-token">
          <Frames
            view={view}
            id="sheet/token"
            count={5}
            scale={4}
            seconds={TOKEN_SPIN_SECONDS}
          />
          <div>
            <Line width={140} size={58} className="dave-hero">
              {String(total)}
            </Line>
            <Line width={140} size={20}>
              {t("widget_dave_of_fish", { total: all })}
            </Line>
          </div>
        </div>
      );
    }
    const share = `${Math.floor((total * 100) / all)}%`;
    const headWidth = box.w * 0.4;
    const labelWidth = isWide ? 170 : 134;
    return (
      <>
        <Backdrop view={view} id="ui/collection" />
        <div className="dave-areas">
          <div className="dave-areas__head">
            <Line width={headWidth} size={86} className="dave-hero">
              {share}
            </Line>
            <div>
              <Label width={box.w - headWidth - 60} size={28} wraps={!isWide}>
                {t("widget_dave_fish_collection")}
              </Label>
              <Line width={box.w - headWidth - 60} size={22}>
                {t("widget_dave_cards_of", { total, all })}
              </Line>
            </div>
          </div>
          {[...areas].map(([area, [found, size]], index) => (
            <div
              key={area}
              className={
                found === size
                  ? "dave-areas__row dave-areas__row--full"
                  : "dave-areas__row"
              }
            >
              <span style={{ width: labelWidth }}>
                <Line width={labelWidth - 8} size={20}>
                  {t(`widget_dave_area_${area}`)}
                </Line>
              </span>
              <Meter share={found / size} wait={index * AREA_STAGGER_SECONDS} />
              <span className="dave-line dave-areas__count">
                {found}/{size}
              </span>
            </div>
          ))}
        </div>
      </>
    );
  },
});
