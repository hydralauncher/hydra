import cn from "classnames";
import {
  mapRecords,
  readNum,
  readOptionalNum,
  readRecords,
} from "../slot-game/raw-read";
import {
  readPersona,
  readText,
  type PersonaInfo,
} from "./persona-5-royal-data";
import { GameCard, useGame } from "./persona-5-royal-game";
import { cardWidth } from "./persona-5-royal-layout";
import {
  Banner,
  CardLabel,
  Digits,
  FitText,
  Sprite,
  useArtUrl,
  vars,
} from "./persona-5-royal-parts";
import {
  PersonaTip,
  SkillIcon,
  SkillTip,
  Tip,
  TipHost,
  TipLines,
  TipTitle,
} from "./persona-5-royal-tips";
import { persona5RoyalWidget } from "./persona-5-royal-widget";

const TALL_FROM_PX = 250;
const STOCK_FROM_PX = 480;
const STOCK_SIZE = 12;
const PERSONA_ART = { w: 230, h: 196 };
const STATS = ["st", "ma", "en", "ag", "lu"];
const NAME_SIZES = [
  { above: 18, size: 13 },
  { above: 12, size: 15 },
  { above: 0, size: 18 },
];

function PersonaArt({ id }: Readonly<{ id: number }>) {
  const { names, sprite } = useGame();
  const rect = names.personas[id];
  const sheet = useArtUrl(`pz${rect?.[0] ?? ""}`);
  const { w: maxW, h: maxH } = PERSONA_ART;
  if (sprite(`pz:${id}`)) {
    return (
      <div className="p5r-persona__art">
        <Sprite
          id={`pz:${id}`}
          fit={[maxW, maxH]}
          className="p5r-persona__shadow"
        />
        <Sprite
          id={`pz:${id}`}
          fit={[maxW, maxH]}
          className="p5r-persona__image"
        />
      </div>
    );
  }
  if (!rect || !sheet) return null;
  const [, x, y, w, h, sheetW, sheetH] = rect;
  const share = Math.min(maxW / w, maxH / h);
  const style = {
    width: w * share,
    height: h * share,
    backgroundImage: sheet,
    backgroundPosition: `${-x * share}px ${-y * share}px`,
    backgroundSize: `${sheetW * share}px ${sheetH * share}px`,
  };
  return (
    <div className="p5r-persona__art">
      <i className="p5r-sprite p5r-persona__shadow" style={style} />
      <i className="p5r-sprite p5r-persona__image" style={style} />
    </div>
  );
}

function NoPersona({ className }: Readonly<{ className: string }>) {
  const { say } = useGame();
  return (
    <div className={cn("p5r-persona p5r-persona--empty", className)}>
      <Sprite
        id="pose:skill"
        fit={[220, 176]}
        className="p5r-persona__pose p5r-pose"
      />
      <CardLabel>{say("persona")}</CardLabel>
      <div className="p5r-persona__mask">
        <Sprite id="jmask" fit={[150, 72]} />
      </div>
      <Banner>{say("no_personas")}</Banner>
    </div>
  );
}

function PersonaCard({ stock }: Readonly<{ stock: readonly PersonaInfo[] }>) {
  const { box, table, name, say, number } = useGame();
  const isTall = box.h >= TALL_FROM_PX;
  const hasStock = isTall || box.w >= STOCK_FROM_PX;
  const className = cn(`p5r-persona--${isTall ? "tall" : cardWidth(box.w)}`, {
    "p5r-persona--slim": !hasStock,
  });
  const [persona, ...others] = stock;
  if (!persona) return <NoPersona className={className} />;
  const { trait, experience } = persona;
  const title = name(persona.name);
  const traitHelp = table.help[`T:${trait}`];
  return (
    <div className={cn("p5r-persona", className)}>
      <PersonaArt id={persona.id} />
      <CardLabel>{say("persona")}</CardLabel>
      <TipHost className="p5r-persona__title">
        <div className="p5r-persona__level">
          <i>{say("level_mark")}</i>
          <b>{persona.level}</b>
          {trait && <span>{name(trait)}</span>}
        </div>
        <div
          className="p5r-persona__name"
          style={{
            fontSize: NAME_SIZES.find(({ above }) => title.length > above)
              ?.size,
          }}
        >
          {title}
        </div>
        <Tip tone="dark" kind="skill">
          {trait && <TipTitle>{say("trait")}</TipTitle>}
          {traitHelp && <p>{traitHelp}</p>}
          <TipLines lines={[[say("experience"), number(experience)]]} />
        </Tip>
      </TipHost>
      <div className="p5r-persona__stats">
        {persona.stats.map((value, index) => (
          <div key={STATS[index]} className="p5r-persona__stat">
            <b>{say(`stat_${STATS[index]}`)}</b>
            <em>{value}</em>
            <span>
              <i
                style={{
                  width: `${Math.min(100, value)}%`,
                  ...vars({ "--d": index }),
                }}
              />
            </span>
          </div>
        ))}
      </div>
      <div className="p5r-persona__skills">
        {persona.skills.map((skill) => (
          <TipHost key={skill} className="p5r-persona__skill">
            <SkillIcon skill={skill} />
            <FitText>{name(skill)}</FitText>
            <SkillTip skill={skill} />
          </TipHost>
        ))}
      </div>
      {hasStock && (
        <div className="p5r-persona__stock">
          <div className="p5r-persona__stock-head">
            <span className="p5r-persona__stock-label">{say("stock")}</span>
            <Digits value={stock.length} set="hd" h={14} />
            <em>{`/${STOCK_SIZE}`}</em>
          </div>
          <div className="p5r-persona__stock-list">
            {others.map((other, index) => (
              <TipHost
                key={`${other.id}:${index}`}
                className="p5r-persona__stock-item"
                style={vars({ "--k": index, "--odd": index % 2 })}
              >
                <FitText>{name(other.name)}</FitText>
                <b>{say("level_short", { level: other.level })}</b>
                <PersonaTip persona={other} />
              </TipHost>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

export const Persona5RoyalPersonaWidget = persona5RoyalWidget({
  type: "g_persona_5_royal_persona",
  needsNames: true,
  hasControls: true,
  read: (data) => mapRecords(data.personas, readPersona),
  summary: ([persona, ...others], { t }) =>
    persona
      ? t("widget_persona_5_royal_persona_summary", {
          name: persona.name,
          level: persona.level,
          stats: persona.stats
            .map((value, index) => {
              const label = t(`widget_persona_5_royal_stat_${STATS[index]}`);
              return `${label} ${value}`;
            })
            .join(", "),
          skills: persona.skills.join(", ") || "–",
          stock: others.length + 1,
          all: STOCK_SIZE,
        })
      : t("widget_persona_5_royal_no_personas"),
  render: (stock, view) => (
    <GameCard view={view} className="p5r--persona">
      <PersonaCard stock={stock} />
    </GameCard>
  ),
});

const BUTTERFLIES = [
  { left: 0.67, top: 52, wait: 0 },
  { left: 0.8, top: 78, wait: 0.4 },
  { left: 0.5, top: 112, wait: 0.9 },
];
const LAVENZA_PX = { small: 104, wide: 150 };
const VELVET_LIGHT =
  "linear-gradient(200deg, rgba(40, 90, 220, 0.34), rgba(4, 8, 30, 0.62) 75%)";
const WHITE = "#fff";
const PALE_BLUE = "#5fd2ff";

function VelvetCard({ registered }: Readonly<{ registered: number }>) {
  const { box, names, say } = useGame();
  const wall = useArtUrl("deg");
  const bars = useArtUrl("inset");
  const total = names.compendium;
  const share = Math.min(registered / total, 1);
  const isWide = cardWidth(box.w) !== "narrow";
  const lavenza = isWide ? LAVENZA_PX.wide : LAVENZA_PX.small;
  return (
    <div
      className={cn("p5r-velvet", { "p5r-velvet--wide": isWide })}
      style={vars({ "--p": share })}
    >
      <i
        className="p5r-velvet__wall"
        style={{
          backgroundImage: [VELVET_LIGHT, wall].filter(Boolean).join(", "),
        }}
      />
      <Sprite
        id="port:Lavenza"
        fit={[lavenza, lavenza]}
        className="p5r-velvet__lavenza"
      />
      <i className="p5r-velvet__bars" style={{ backgroundImage: bars }} />
      {BUTTERFLIES.map(({ left, top, wait }) => (
        <i
          key={wait}
          className="p5r-velvet__butterfly"
          style={{ left: `${left * 100}%`, top, animationDelay: `${wait}s` }}
        />
      ))}
      <div className="p5r-velvet__sign">
        <Sprite id="velvet" fit={[134, 36]} text={say("velvet")} />
      </div>
      <div className="p5r-velvet__percent">
        <span className="p5r-velvet__number">
          {Array.from(String(Math.floor(share * 100))).map((digit, index) => (
            <Sprite
              key={index}
              id={`v${digit}`}
              h={40}
              tint={WHITE}
              text={digit}
            />
          ))}
          <Sprite id="v%" h={24} tint={PALE_BLUE} text="%" />
        </span>
        <Sprite id="vC" h={25} tint={WHITE} />
      </div>
      <div className="p5r-velvet__progress">
        <i />
        <b>
          {registered}
          <small>{`/${total}`}</small>
        </b>
      </div>
    </div>
  );
}

export const Persona5RoyalVelvetWidget = persona5RoyalWidget({
  type: "g_persona_5_royal_velvet",
  needsNames: true,
  read: (data, { compendium }) => {
    const registered = readOptionalNum(data, "registered");
    if (registered === null) return null;
    return { registered: Math.min(registered, compendium), all: compendium };
  },
  summary: ({ registered, all }, { t }) =>
    t("widget_persona_5_royal_velvet_summary", {
      total: registered,
      all,
      percent: Math.floor((100 * registered) / Math.max(1, all)),
    }),
  render: ({ registered }, view) => (
    <GameCard view={view} className="p5r--velvet">
      <VelvetCard registered={registered} />
    </GameCard>
  ),
});

const CATEGORIES = [
  { id: "consumable", icon: "consumable" },
  { id: "skill_card", icon: "skillcard" },
  { id: "treasure", icon: "treasure" },
  { id: "key_item", icon: "key" },
  { id: "outfit", icon: "outfit" },
  { id: "accessory", icon: "accessory" },
];

interface ItemCategory {
  id: string;
  icon: string;
  distinct: number;
  total: number;
  top: { name: string; count: number }[];
}

function ItemsCard({
  categories,
}: Readonly<{ categories: readonly ItemCategory[] }>) {
  const { box, name, say, number } = useGame();
  const className = cn("p5r-items", {
    "p5r-items--wide": cardWidth(box.w) !== "narrow",
  });
  if (categories.every(({ total }) => total === 0)) {
    return (
      <div className={cn(className, "p5r-items--empty")}>
        <Sprite
          id="pose:item"
          fit={[160, 146]}
          className="p5r-items__pose p5r-pose"
        />
        <CardLabel>{say("items")}</CardLabel>
        <Banner>{say("no_items")}</Banner>
      </div>
    );
  }
  return (
    <div className={className}>
      <CardLabel>{say("items")}</CardLabel>
      <div className="p5r-items__list">
        {categories.map(({ id, icon, distinct, total, top }) => (
          <TipHost key={id} className="p5r-items__item" isActive={total > 0}>
            <Sprite id={`ic:${icon}`} fit={[36, 12]} />
            <FitText>{say(`items_${id}`)}</FitText>
            <b>{number(total)}</b>
            {total > 0 && (
              <Tip tone="red" kind="items">
                <span className="p5r-tip__category">
                  <Sprite id={`ic:${icon}`} fit={[66, 22]} />
                  <b>{number(distinct)}</b>
                  <span>{say("different", { count: distinct })}</span>
                </span>
                <TipLines
                  lines={top.map((item) => [
                    name(item.name),
                    `×${number(item.count)}`,
                  ])}
                />
              </Tip>
            )}
          </TipHost>
        ))}
      </div>
    </div>
  );
}

export const Persona5RoyalItemsWidget = persona5RoyalWidget({
  type: "g_persona_5_royal_items",
  needsNames: true,
  hasControls: true,
  read: (data) => {
    const known = readRecords(data.categories);
    return CATEGORIES.map(({ id, icon }): ItemCategory => {
      const category = known.find((item) => readText(item, "category") === id);
      return {
        id,
        icon,
        distinct: category ? readNum(category, "distinct") : 0,
        total: category ? readNum(category, "total") : 0,
        top: mapRecords(category?.top, (item) => {
          const label = readText(item, "name");
          return label ? { name: label, count: readNum(item, "count") } : null;
        }),
      };
    });
  },
  summary: (categories, { t, number }) =>
    t("widget_persona_5_royal_items_summary", {
      items: categories
        .map(({ id, total }) => {
          const label = t(`widget_persona_5_royal_items_${id}`);
          return `${label} ${number(total)}`;
        })
        .join(", "),
    }),
  render: (categories, view) => (
    <GameCard view={view} className="p5r--items">
      <ItemsCard categories={categories} />
    </GameCard>
  ),
});
