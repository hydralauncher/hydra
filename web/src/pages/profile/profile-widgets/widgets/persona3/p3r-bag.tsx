import { type CSSProperties } from "react";
import { mapRecords, readNum } from "../slot-game/raw-read";
import { arcanaIndex, readText, heroName } from "./p3r-data";
import {
  Dg,
  Fit,
  formatNumber,
  gameName,
  Shards,
  Sp,
  Tip,
  TipHead,
  useP3R,
} from "./p3r-kit";
import { Tile } from "./p3r-tile";
import type { P3RCardProps } from "./p3r-widget";

const COMPENDIUM_TOTAL = 194;
const BAR_SEGMENTS = 22;

export function CompendiumCard({ data, size }: Readonly<P3RCardProps>) {
  const view = useP3R();
  const count = readNum(data, "registered");
  const names = Array.isArray(data.arcana) ? data.arcana.map(String) : [];
  const wide = size.w === 2;
  const owned = names
    .map((name) => arcanaIndex(view, name))
    .filter((index) => index >= 0)
    .slice(0, wide ? 7 : 3)
    .map(String);
  const blank = Array<string>(wide ? 5 : 3).fill("b");
  const cards = count ? owned : blank;
  const part = Math.min(1, count / COMPENDIUM_TOTAL);
  const lit = Math.round(part * BAR_SEGMENTS);

  return (
    <Tile
      size={size}
      name="comp"
      className={count ? "comp2" : "comp2 e0"}
      summary={`${view.t("widget_p3r_compendium")}: ${count}/${COMPENDIUM_TOTAL}`}
      bg={<i className="vbg" />}
    >
      <div className="ccs">
        {cards.map((card, index) => (
          <span
            key={`${card}-${index}`}
            className="ccd"
            style={{ "--i": index, "--n": cards.length } as CSSProperties}
          >
            <Sp id={`tc:${card}`} h={118} />
          </span>
        ))}
      </div>
      <span className="clb">{view.t("widget_p3r_compendium")}</span>
      <div className="cv">
        <Dg value={count} set="wn" h={count > 99 ? 34 : 40} />
        <i>/{COMPENDIUM_TOTAL}</i>
      </div>
      {count ? (
        <>
          <div className="cbar">
            {Array.from({ length: BAR_SEGMENTS }, (_, index) => (
              <i key={index} className={index < lit ? "on" : ""} />
            ))}
          </div>
          <span className="cpc">{Math.round(part * 100)}%</span>
        </>
      ) : (
        <Fit as="div" className="cem" max={148}>
          {view.t("widget_p3r_empty_compendium")}
        </Fit>
      )}
    </Tile>
  );
}

const CATEGORY_ICONS: Readonly<Record<string, string>> = {
  weapon: "Weapons",
  armor: "Armor",
  footwear: "Footwear",
  accessory: "Accessories",
  consumable: "Items",
  key_item: "Event Items",
  material: "Materials",
  skill_card: "Skill Cards",
  costume: "Costumes",
};

interface Category {
  id: string;
  total: number;
  more: number;
  items: { name: string; count: number }[];
}

const countWidth = (total: number) => {
  if (total > 9999) return 35;
  if (total > 999) return 47;
  return total > 99 ? 58 : 66;
};

export function ItemsCard({ data, size }: Readonly<P3RCardProps>) {
  const view = useP3R();
  const categories = mapRecords<Category>(data.categories, (item) => {
    const id = readText(item, "category");
    return CATEGORY_ICONS[id]
      ? {
          id,
          total: readNum(item, "total"),
          more: readNum(item, "more"),
          items: mapRecords(item.items, (entry) => ({
            name: readText(entry, "name"),
            count: readNum(entry, "count"),
          })),
        }
      : null;
  });
  const total = categories.reduce((sum, entry) => sum + entry.total, 0);
  const wide = size.w === 2;

  if (!total) {
    return (
      <Tile
        size={size}
        name="items"
        className="items2 e0"
        summary={view.t("widget_p3r_empty_bag")}
        bg={<i className="ibg" />}
      >
        <span className="ih">
          <Sp id="h:item" h={24} />
        </span>
        <div className="ie">
          {["Items", "Accessories", "Materials"].map((icon, index) => (
            <span key={icon} style={{ "--i": index } as CSSProperties}>
              <Sp id={`ic:${icon}`} h={30} />
            </span>
          ))}
        </div>
        <span className="ien">
          <Sp id="no:none" h={26} />
        </span>
        <Fit as="div" className="iet" max={148}>
          {view.t("widget_p3r_empty_bag")}
        </Fit>
      </Tile>
    );
  }

  const shown = categories.slice(0, wide ? 8 : 4);
  const label = (id: string) => view.t(`widget_p3r_category_${id}`);

  return (
    <Tile
      size={size}
      name="items"
      className="items2"
      summary={shown
        .map((entry) => `${label(entry.id)} ${entry.total}`)
        .join(", ")}
      interactive
      bg={<i className="ibg" />}
    >
      <span className="ih">
        <Sp id="h:item" h={24} />
      </span>
      <div
        className="il"
        style={{ "--r": Math.ceil(shown.length / 2) } as CSSProperties}
      >
        {shown.map((entry, index) => {
          const icon = `ic:${CATEGORY_ICONS[entry.id]}`;
          return (
            <div
              key={entry.id}
              className="ir p3r-host"
              tabIndex={0}
              style={{ "--i": index } as CSSProperties}
            >
              <span className="iic">
                <Sp id={icon} h={22} />
              </span>
              {wide && (
                <Fit as="em" className="zi4" max={countWidth(entry.total)}>
                  {label(entry.id)}
                </Fit>
              )}
              <b>{formatNumber(view, entry.total)}</b>
              <Tip className="ki4" shards={3}>
                <TipHead
                  title={
                    <>
                      <Sp id={icon} h={20} />
                      {label(entry.id)}
                    </>
                  }
                  side={
                    <Dg
                      value={formatNumber(view, entry.total)}
                      set="pn"
                      h={17}
                    />
                  }
                />
                <div className="k4l">
                  {entry.items.map((item) => (
                    <span key={item.name}>
                      <Sp id={icon} h={13} />
                      <b>{gameName(view, item.name)}</b>
                      <em>×{item.count}</em>
                    </span>
                  ))}
                  {entry.more > 0 && (
                    <span className="mr">
                      <b>+{entry.more}</b>
                    </span>
                  )}
                </div>
              </Tip>
            </div>
          );
        })}
      </div>
      <div className="it">
        <b>{formatNumber(view, total)}</b> {view.t("widget_p3r_owned")}
      </div>
    </Tile>
  );
}

const SOCIAL_PLACES: Readonly<Record<string, readonly [number, number]>> = {
  Charm: [214, 130],
  Courage: [124, 228],
  Academics: [252, 246],
};
const SOCIAL_WIDE: Readonly<Record<string, readonly [number, number]>> = {
  Academics: [130, 102],
  Charm: [288, 98],
  Courage: [446, 102],
};
const SOCIAL_LABELS: Readonly<
  Record<string, readonly [number, number, number, boolean]>
> = {
  Charm: [152, 55, 190, false],
  Courage: [4, 160, 196, true],
  Academics: [150, 232, 198, false],
};
const THRESHOLDS: Readonly<Record<string, readonly number[]>> = {
  Academics: [0, 20, 55, 100, 155, 230],
  Charm: [0, 15, 30, 45, 70, 100],
  Courage: [0, 15, 30, 45, 60, 80],
};
const SOCIAL_ORDER = ["Academics", "Charm", "Courage"];

const socialName = (value: string) =>
  value.charAt(0).toUpperCase() + value.slice(1);

export function SocialCard({ data, size, aigis }: Readonly<P3RCardProps>) {
  const view = useP3R();
  const wide = size.w === 3;
  const read = mapRecords(data.stats, (item) => {
    const name = socialName(readText(item, "stat"));
    return SOCIAL_PLACES[name]
      ? {
          name,
          points: readNum(item, "points"),
          rank: Math.max(1, Math.min(6, readNum(item, "rank", 1))),
          next: readNum(item, "nextRankAt"),
        }
      : null;
  });
  const stats =
    read.length || !aigis
      ? read
      : SOCIAL_ORDER.map((name) => ({ name, points: 0, rank: 1, next: 0 }));
  const places = wide ? SOCIAL_WIDE : SOCIAL_PLACES;
  const radius = (rank: number) => {
    if (aigis) return wide ? 62 : 82;
    return Math.round(wide ? 40 + rank * 4.5 : 52 + rank * 7);
  };
  const title = (name: string, rank: number) =>
    view.t(`widget_p3r_rank_${name.toLowerCase()}_${rank}`);
  const label = (name: string) =>
    view.t(`widget_p3r_social_${name.toLowerCase()}`);
  const caption = (name: string, rank: number) =>
    aigis
      ? (view.text.abyss.social[name]?.[view.pt ? 1 : 0] ?? "")
      : title(name, rank);
  const points = stats.map((stat) => places[stat.name]);
  const centre = [0, 1].map(
    (axis) =>
      points.reduce((sum, point) => sum + point[axis], 0) / (points.length || 1)
  );
  const triangle = points
    .map((point) =>
      [0, 1]
        .map((axis) =>
          (centre[axis] + (point[axis] - centre[axis]) * 0.3).toFixed(1)
        )
        .join(",")
    )
    .join(" ");

  return (
    <Tile
      size={size}
      name="soc"
      className="soc2"
      summary={stats
        .map((stat) => `${label(stat.name)} ${caption(stat.name, stat.rank)}`)
        .join(", ")}
      interactive
      bg={
        <>
          <i className="vcw" />
          <div className="vsea">
            <i />
            <i className="s2" />
          </div>
          <i className="vln" />
          <Shards count={14} seed={11} />
        </>
      }
    >
      <span className="vtt">
        <small>{heroName(view, data.name, aigis)}</small>
        <span>
          {!view.pt && <Sp id="h:social" h={22} />}
          <Sp id="h:stats" h={22} />
        </span>
      </span>
      <div className="vw">
        {stats.map((stat, index) => {
          const [x, y] = places[stat.name];
          const r = radius(stat.rank);
          const floor = THRESHOLDS[stat.name][stat.rank - 1];
          const ceiling = THRESHOLDS[stat.name][stat.rank];
          return (
            <div
              key={stat.name}
              className={[
                "vc",
                `n-${stat.name}`,
                stat.rank >= 6 ? "mx" : "",
                aigis ? "" : "p3r-host",
              ].join(" ")}
              tabIndex={aigis ? undefined : 0}
              style={
                {
                  left: x - r,
                  top: y - r,
                  width: 2 * r,
                  height: 2 * r,
                  "--i": index,
                } as CSSProperties
              }
            >
              <i className="vrp" />
              <i className="vrp v2" />
              <span>
                <i />
              </span>
              {!aigis && (
                <Tip className="kv4" shards={4}>
                  <TipHead
                    title={
                      <>
                        <Sp id={`sb:${stat.name}`} h={20} />
                        {label(stat.name)}
                      </>
                    }
                    side={
                      <Dg
                        value={formatNumber(view, stat.points)}
                        set="pn"
                        h={18}
                      />
                    }
                  />
                  {ceiling !== undefined && (
                    <>
                      <div className="k4u">
                        <i
                          style={{
                            width: `${Math.max(4, Math.min(100, ((stat.points - floor) / (ceiling - floor)) * 100))}%`,
                          }}
                        />
                      </div>
                      <p>
                        <em>{view.t("widget_p3r_next_rank")}</em>{" "}
                        <b>{title(stat.name, stat.rank + 1)}</b>
                        <u>+{Math.max(0, ceiling - stat.points)}</u>
                      </p>
                    </>
                  )}
                </Tip>
              )}
            </div>
          );
        })}
      </div>
      {!wide && (
        <svg className="vtri" width="352" height="352">
          <polygon points={triangle} />
        </svg>
      )}
      {stats.map((stat, index) => {
        const [gx, gy, gw, right] = SOCIAL_LABELS[stat.name];
        const [x, y] = places[stat.name];
        const spot = wide
          ? { left: (x - 78) / 0.86, top: (y - 30) / 0.86, width: 190 }
          : { left: gx, top: gy, width: gw };
        const rank = !aigis && (
          <span className="vnum">
            <Sp id={`sn:${stat.rank}`} h={48} />
          </span>
        );
        const word = (
          <span className="vst">
            {stat.rank >= 6 && (
              <i className="vmx">
                <Sp id="sx:max" h={9} />
              </i>
            )}
            <Sp id={`sx:${stat.name}`} h={30} />
          </span>
        );
        const rankFirst = wide || !right;
        return (
          <div
            key={stat.name}
            className={`vg g-${stat.name}${right && !wide ? " rt" : ""}`}
            style={{ ...spot, "--i": index } as CSSProperties}
          >
            <Fit as="div" className="vl" max={wide ? 186 : gw}>
              {rankFirst ? rank : word}
              {rankFirst ? word : rank}
            </Fit>
            <div className="vr">
              <Sp id={`sb:${stat.name}`} h={22} />
              <b className="fit">{caption(stat.name, stat.rank)}</b>
            </div>
          </div>
        );
      })}
    </Tile>
  );
}
