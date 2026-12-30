import type { CSSProperties } from "react";
import cn from "classnames";
import { mapRecords } from "../slot-game/raw-read";
import {
  amount,
  MEMBERS,
  readGear,
  readStats,
  readText,
  STAT_KEYS,
  STAT_SHORT,
} from "./metaphor-data";
import {
  Boil,
  Digits,
  EmptyPlate,
  Grain,
  hostProps,
  HoverBrush,
  Sprite,
  Word,
} from "./metaphor-parts";
import { Meter, TipCard } from "./metaphor-tips";
import { gearIcon } from "./metaphor-party-widget";
import { gameName, pick, share, type MetaphorView } from "./metaphor-view";
import { WIDE_WIDTH, PAIR_WIDTH } from "./metaphor-view";
import { metaphorWidget } from "./metaphor-widget";

const CATEGORY_ICONS: Record<string, string> = {
  consumable: "medicine",
  material: "material",
  ingredient: "spice",
  food: "food",
  treasure: "jewel",
  key_item: "scenario",
  weapon: "ssword",
  armor: "clothes",
  sub_armor: "glove",
  accessory: "ring",
  other: "tool",
};
const CATEGORIES = Object.keys(CATEGORY_ICONS);

const readBag = (data: Record<string, unknown>) =>
  mapRecords(data.categories, (item) => {
    const category = readText(item, "category");
    const total = amount(item, "total");
    if (!CATEGORY_ICONS[category] || !total) return null;
    return {
      category,
      total,
      distinct: amount(item, "distinct"),
      items: mapRecords(item.items, (stack) => ({
        name: readText(stack, "name"),
        count: amount(stack, "count"),
      })),
    };
  }).sort(
    (a, b) => CATEGORIES.indexOf(a.category) - CATEGORIES.indexOf(b.category)
  );

type Bag = ReturnType<typeof readBag>;

const categoryName = (view: MetaphorView, category: string) =>
  view.t(`widget_metaphor_category_${category}`);

const small = (_size: unknown, width: number) =>
  width >= PAIR_WIDTH
    ? { name: "v21", w: 348, h: 168 }
    : { name: "v11", w: 168, h: 168 };

function BagTip({
  view,
  entry,
}: Readonly<{ view: MetaphorView; entry: Bag[number] }>) {
  const icon = CATEGORY_ICONS[entry.category];
  const more = entry.distinct - entry.items.length;
  return (
    <TipCard
      view={view}
      kind="mf-kb"
      title={categoryName(view, entry.category)}
      value={<Digits view={view} value={entry.total} set="rn" h={20} />}
      art={<Sprite view={view} id={`i:${icon}`} h={120} />}
    >
      <span className="mf-k6i">
        {entry.items.map((item) => (
          <span key={item.name} className="mf-k6row">
            <Sprite view={view} id={`i:${icon}`} h={15} />
            <span>
              <b>{gameName(view, item.name)}</b>
              <small>{pick(view, view.data.itemHelp[item.name])}</small>
            </span>
            <em>×{item.count}</em>
          </span>
        ))}
        {more > 0 && (
          <span className="mf-k6row mf-mr">
            <em>+{more}</em>
          </span>
        )}
      </span>
    </TipCard>
  );
}

function bagCard(bag: Bag, view: MetaphorView) {
  const wide = view.variant === "v21";
  const total = bag.reduce((sum, entry) => sum + entry.total, 0);
  const className = cn("mf-tl mf-bag mf-bgd", { "mf-v21": wide });
  const word = (
    <>
      <Grain />
      <span className="mf-bw">
        <Word view={view} word="item" h={30} />
      </span>
    </>
  );
  if (!total) {
    return (
      <div className={cn(className, "mf-e0")}>
        {word}
        <div className="mf-eic">
          {["medicine", "material", "info", "water"].map((icon) => (
            <span key={icon}>
              <Sprite view={view} id={`i:${icon}`} h={28} />
            </span>
          ))}
        </div>
        <EmptyPlate
          view={view}
          text={view.t("widget_metaphor_bag_empty")}
          width={140}
        />
      </div>
    );
  }
  const shown = bag.slice(0, wide ? 8 : 4);
  return (
    <div className={className}>
      {word}
      <div
        className="mf-bl"
        style={{ "--mf-r": Math.ceil(shown.length / 2) } as CSSProperties}
      >
        {shown.map((entry) => (
          <div
            key={entry.category}
            className="mf-br mf-host"
            {...hostProps(view, categoryName(view, entry.category))}
          >
            <HoverBrush view={view} />
            <Sprite
              view={view}
              id={`i:${CATEGORY_ICONS[entry.category]}`}
              h={20}
            />
            <span data-fw>{categoryName(view, entry.category)}</span>
            <b>{entry.total}</b>
            <BagTip view={view} entry={entry} />
          </div>
        ))}
      </div>
      <div className="mf-bt">
        {view.t("widget_metaphor_carried", { total: view.number(total) })}
      </div>
    </div>
  );
}

export const MetaphorItemsWidget = metaphorWidget({
  type: "g_metaphor_items",
  variant: small,
  read: readBag,
  summary: (bag, view) =>
    bag.length
      ? bag
          .map((e) => `${categoryName(view, e.category)} ${e.total}`)
          .join(", ")
      : view.t("widget_metaphor_bag_empty"),
  render: bagCard,
  hasControls: true,
});

const GEAR_LABELS = ["weapon", "armour", "gear", "accessory"];

function gearCard(gear: string[], view: MetaphorView) {
  const wide = view.variant === "v21";
  const className = cn("mf-tl mf-gear mf-bgp", { "mf-v21": wide });
  const word = (
    <>
      <Grain />
      <span className="mf-gw">
        <Word view={view} word="equip" h={17} />
      </span>
    </>
  );
  if (!gear.some(Boolean)) {
    return (
      <div className={cn(className, "mf-e0")}>
        {word}
        <div className="mf-eic">
          {["ssword", "clothes", "glove", "ring"].map((icon) => (
            <span key={icon}>
              <Sprite view={view} id={`i:${icon}`} h={26} />
            </span>
          ))}
        </div>
        <EmptyPlate
          view={view}
          text={view.t("widget_metaphor_no_gear")}
          width={140}
        />
      </div>
    );
  }
  return (
    <div className={className}>
      {word}
      <div className="mf-gl">
        {gear.map((item, slot) => {
          const label = view.t(`widget_metaphor_${GEAR_LABELS[slot]}`);
          const icon = gearIcon(view, item, slot);
          const name = item ? gameName(view, item) : "—";
          const help = pick(view, view.data.gearHelp[item]);
          const trait = pick(view, view.data.itemHelp[item]);
          return (
            <div
              key={GEAR_LABELS[slot]}
              className={cn("mf-gi", { "mf-host": item })}
              {...(item ? hostProps(view, `${label}: ${name}`) : {})}
            >
              <HoverBrush view={view} />
              <Sprite view={view} id={`i:${icon}`} h={22} />
              {wide ? (
                <span>
                  <i>{label}</i>
                  <b>{name}</b>
                </span>
              ) : (
                <span>{name}</span>
              )}
              {item && (
                <TipCard
                  view={view}
                  kind="mf-kg"
                  title={name}
                  art={<Sprite view={view} id={`i:${icon}`} h={110} />}
                >
                  <i className="mf-k6g">{label}</i>
                  {trait && trait !== help && (
                    <em>{trait.replace(/[[\]]/g, "")}</em>
                  )}
                  {help && <span className="mf-p">{help}</span>}
                </TipCard>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

export const MetaphorEquipmentWidget = metaphorWidget({
  type: "g_metaphor_equipment",
  variant: small,
  read: readGear,
  summary: (gear, view) =>
    gear.filter(Boolean).join(", ") || view.t("widget_metaphor_no_gear"),
  render: gearCard,
  hasControls: true,
});

const readParameters = (data: Record<string, unknown>) => {
  const members = mapRecords(data.members, (item) => {
    const member = MEMBERS[readText(item, "member")];
    const stats = readStats(item.stats);
    return member && stats ? { ...member, stats } : null;
  });
  return {
    name: readText(data, "name"),
    members,
    hero: members.find((m) => m.id === 1)?.stats ?? STAT_KEYS.map(() => 0),
  };
};

type Parameters = ReturnType<typeof readParameters>;

function statsCard(value: Parameters, view: MetaphorView) {
  const max = Math.max(20, ...value.hero);
  const heroName = (member: Parameters["members"][number]) =>
    member.id === 1 && value.name ? value.name : gameName(view, member.name);
  return (
    <div className="mf-tl mf-stat mf-bgd">
      <Grain />
      <span className="mf-lb2">{view.t("widget_metaphor_parameters")}</span>
      <div className="mf-sl">
        {value.hero.map((stat, i) => {
          const label = view.t(`widget_metaphor_${STAT_KEYS[i]}`);
          const best = Math.max(...value.members.map((m) => m.stats[i]), 1);
          const ranked = [...value.members].sort(
            (a, b) => b.stats[i] - a.stats[i]
          );
          return (
            <div
              key={STAT_KEYS[i]}
              className="mf-si mf-host"
              {...hostProps(view, `${label} ${stat}`)}
            >
              <HoverBrush view={view} />
              <i>{STAT_SHORT[i]}</i>
              <b>{stat}</b>
              <span className="mf-sb">
                <i style={{ width: share(stat, max) }} />
              </span>
              <TipCard
                view={view}
                kind="mf-ks"
                title={label}
                value={<Digits view={view} value={stat} set="rn" h={20} />}
              >
                {ranked.length > 1 && (
                  <span className="mf-k6u">
                    {ranked.map((member) => (
                      <span
                        key={member.id}
                        className={cn("mf-k6row", {
                          "mf-on": member.id === 1,
                        })}
                      >
                        <b>{heroName(member)}</b>
                        <Meter value={member.stats[i]} to={best} />
                        <em>{member.stats[i]}</em>
                      </span>
                    ))}
                  </span>
                )}
              </TipCard>
            </div>
          );
        })}
      </div>
    </div>
  );
}

export const MetaphorParametersWidget = metaphorWidget({
  type: "g_metaphor_parameters",
  variant: () => ({ name: "v11", w: 168, h: 168 }),
  read: readParameters,
  summary: (value, view) =>
    value.hero
      .map((stat, i) => `${view.t(`widget_metaphor_${STAT_KEYS[i]}`)} ${stat}`)
      .join(", "),
  render: statsCard,
  hasControls: true,
});

const ROYAL = new Set([12, 18, 33, 49, 53, 57]);
const MASTERED_RANK = 20;

const readArchetypes = (data: Record<string, unknown>) => ({
  equipped: amount(data, "equipped"),
  owned: new Map(
    mapRecords(data.archetypes, (item) => ({
      id: amount(item, "id"),
      rank: amount(item, "rank"),
      experience: amount(item, "experience"),
    })).map((archetype) => [archetype.id, archetype])
  ),
});

type Archetypes = ReturnType<typeof readArchetypes>;

function archetypeCard(value: Archetypes, view: MetaphorView) {
  const ids = Object.keys(view.data.archetypes)
    .map(Number)
    .filter((id) => !ROYAL.has(id))
    .sort((a, b) => a - b);
  const owned = ids.filter((id) => value.owned.has(id)).length;
  const mastered = ids.filter(
    (id) => (value.owned.get(id)?.rank ?? 0) >= MASTERED_RANK
  ).length;
  const nameOf = (id: number) => pick(view, view.data.archetypes[id]);
  const columns = { v41: 20, v22: 8, narrow: 14 }[view.variant] ?? 20;
  return (
    <div
      className={cn("mf-tl mf-arch mf-bgp", `mf-${view.variant}`, {
        "mf-e0": !owned,
      })}
    >
      <Grain />
      <div className="mf-ah">
        <b>{owned}</b>
        <i>/ {ids.length}</i>
        <span>{view.t("widget_metaphor_awakened")}</span>
        {mastered > 0 && (
          <em>{view.t("widget_metaphor_mastered", { total: mastered })}</em>
        )}
        {value.equipped > 0 && (
          <em>
            {view.t("widget_metaphor_equipped", {
              name: nameOf(value.equipped),
            })}
          </em>
        )}
      </div>
      <div
        className="mf-ag"
        style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}
      >
        {ids.map((id) => {
          const own = value.owned.get(id);
          const current = id === value.equipped;
          const max = Boolean(own && own.rank >= MASTERED_RANK);
          const icon = view.variant === "narrow" ? 16 : 30;
          return (
            <span
              key={id}
              className={cn("mf-ai mf-host", {
                "mf-lk": !own,
                "mf-cur": current,
                "mf-mx": max,
              })}
              {...hostProps(view, nameOf(id))}
            >
              {current && (
                <Boil
                  view={view}
                  keys={["br:d3"]}
                  h={icon + 10}
                  className="mf-abr"
                />
              )}
              <Sprite
                view={view}
                id={own ? `a:${id}` : "unk"}
                h={own ? icon : icon * 0.73}
              />
              <b>{own ? (max ? "MAX" : own.rank) : "\u00a0"}</b>
              <TipCard
                view={view}
                kind={own ? "mf-ka" : "mf-ka mf-lk"}
                title={
                  own ? nameOf(id) : view.t("widget_metaphor_not_awakened")
                }
                value={
                  own && <Digits view={view} value={own.rank} set="rn" h={20} />
                }
                art={
                  <Sprite
                    view={view}
                    id={own ? `a:${id}` : "unk"}
                    h={own ? 150 : 110}
                  />
                }
              >
                {own && (
                  <>
                    <Meter value={own.rank} to={MASTERED_RANK} />
                    <span className="mf-k6e">
                      <i>EXP</i>
                      <b>{view.number(own.experience)}</b>
                    </span>
                  </>
                )}
                <span className="mf-p">
                  {pick(view, view.data.archetypeHelp[id])}
                </span>
              </TipCard>
            </span>
          );
        })}
      </div>
      {!owned && (
        <EmptyPlate
          view={view}
          text={view.t("widget_metaphor_no_archetypes")}
          width={view.variant === "v41" ? 330 : 250}
        />
      )}
    </div>
  );
}

export const MetaphorArchetypesWidget = metaphorWidget({
  type: "g_metaphor_archetypes",
  variant: (size, width) => {
    if (size.h >= 2) return { name: "v22", w: 348, h: 348 };
    return width >= WIDE_WIDTH
      ? { name: "v41", w: 708, h: 168 }
      : { name: "narrow", w: 348, h: 168 };
  },
  read: readArchetypes,
  summary: (value, view) =>
    `${view.t("widget_metaphor_awakened")}: ${value.owned.size}`,
  render: archetypeCard,
  hasControls: true,
});
