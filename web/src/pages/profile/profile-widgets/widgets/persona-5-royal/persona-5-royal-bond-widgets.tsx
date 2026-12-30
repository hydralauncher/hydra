import { useState } from "react";
import cn from "classnames";
import {
  mapRecords,
  readFlag,
  readNum,
  readOptionalNum,
} from "../slot-game/raw-read";
import {
  capital,
  MAX_RANK,
  MAX_SOCIAL_RANK,
  readPersona,
  readText,
  SOCIAL_STATS,
  type PersonaInfo,
} from "./persona-5-royal-data";
import { GameCard, useGame } from "./persona-5-royal-game";
import { cardWidth } from "./persona-5-royal-layout";
import {
  Banner,
  CardLabel,
  Digits,
  Figures,
  FitText,
  Sprite,
  vars,
} from "./persona-5-royal-parts";
import { StarWall, STAR_PATH } from "./persona-5-royal-stars";
import {
  PersonaSheet,
  PersonaTitle,
  RankStars,
  Tip,
  TipHost,
} from "./persona-5-royal-tips";
import { persona5RoyalWidget } from "./persona-5-royal-widget";

const ICON_TILTS = [-4, 6, -5, 5, -6];
const RANKS = Array.from({ length: MAX_SOCIAL_RANK }, (_, index) => index + 1);
const STAT_ART = { h: 28, max: 110, stretch: 2.1, translated: 1.6 };
const PENTAGONS = {
  row: {
    w: 224,
    h: 168,
    x: 112,
    y: 74,
    r: 42,
    orbit: 27,
    reach: 16,
    icon: [40, 26],
    art: [28, 18],
    line: 2,
  },
  tall: {
    w: 348,
    h: 210,
    x: 174,
    y: 104,
    r: 58,
    orbit: 33,
    reach: 21,
    icon: [54, 35],
    art: [38, 25],
    line: 2.5,
  },
} as const;
const TALL_FROM_PX = 250;
const SOCIAL_WALLS = {
  row: { h: 168, x: 20, y: -40, coverH: 168 },
  tall: { h: 250, y: -20 },
};

interface SocialStat {
  stat: string;
  points: number;
  rank: number;
  next: number | null;
}

function SocialTip({ stat, points, next }: Readonly<SocialStat>) {
  const { say } = useGame();
  return (
    <Tip tone="light" kind="social">
      <span className="p5r-tip__head">
        <Sprite
          id={`sbig:${stat}`}
          fit={[54, 38]}
          className="p5r-sprite--inverted"
        />
        <span className="p5r-tip__figure">
          {points}
          {next !== null && <small>{` / ${next}`}</small>}
        </span>
      </span>
      {next === null ? (
        <p>{say("points")}</p>
      ) : (
        <>
          <span className="p5r-tip__progress">
            <i style={{ width: `${(100 * points) / Math.max(next, 1)}%` }} />
          </span>
          <p>{say("points_to_go", { count: Math.max(next - points, 0) })}</p>
        </>
      )}
    </Tip>
  );
}

function StatName({ stat }: Readonly<{ stat: string }>) {
  const { sprite, isTranslated, say } = useGame();
  const rect = sprite(`soc:${stat}`);
  const { h, max, stretch, translated } = STAT_ART;
  const isShort = isTranslated && /Know|Charm|Guts/.test(stat);
  const widen = isShort ? translated : stretch;
  const w = rect ? Math.min(max, (rect[3] / rect[4]) * h * widen) : max;
  return (
    <span className="p5r-social__stat">
      <Sprite
        id={`soc:${stat}`}
        w={w}
        h={h}
        text={say(`stat_${stat.toLowerCase()}`)}
      />
    </span>
  );
}

function SocialCard({ stats }: Readonly<{ stats: readonly SocialStat[] }>) {
  const { box, names, name, say } = useGame();
  const [lit, setLit] = useState<string | null>(null);
  const isTall = box.h >= TALL_FROM_PX;
  const isNarrow = !isTall && cardWidth(box.w) === "narrow";
  const shape = PENTAGONS[isTall ? "tall" : "row"];
  const corner = (index: number, radius: number) => {
    const angle = -Math.PI / 2 + (index * 2 * Math.PI) / stats.length;
    return [
      shape.x + Math.cos(angle) * radius,
      shape.y + Math.sin(angle) * radius,
    ] as const;
  };
  const outline = (radius: (stat: SocialStat) => number) =>
    stats.map((stat, index) => corner(index, radius(stat)).join()).join(" ");
  const light = (stat: string) => ({
    onPointerEnter: () => setLit(stat),
    onPointerLeave: () => setLit(null),
  });
  return (
    <div
      className={cn("p5r-social", {
        "p5r-social--tall": isTall,
        "p5r-social--narrow": isNarrow,
        "is-lit": lit,
      })}
    >
      {!isNarrow && (
        <>
          <StarWall
            w={Math.ceil(box.w)}
            {...(isTall
              ? { ...SOCIAL_WALLS.tall, coverH: box.h }
              : SOCIAL_WALLS.row)}
            className="p5r-social__stars"
          />
          <CardLabel>{say("social")}</CardLabel>
          <div
            className="p5r-social__chart"
            style={{ width: shape.w, height: shape.h }}
          >
            <svg
              className="p5r-social__pentagon"
              viewBox={`0 0 ${shape.w} ${shape.h}`}
              aria-hidden="true"
            >
              <circle
                className="p5r-social__orbit"
                cx={shape.x}
                cy={shape.y}
                r={shape.r + shape.orbit}
              />
              {RANKS.toReversed().map((rank) => (
                <polygon
                  key={rank}
                  points={outline(() => (shape.r * rank) / MAX_SOCIAL_RANK)}
                  className="p5r-social__ring"
                />
              ))}
              <polygon
                className="p5r-social__value"
                points={outline(
                  ({ rank }) => (shape.r * rank) / MAX_SOCIAL_RANK
                )}
                strokeWidth={shape.line}
              />
              {stats.map(({ stat }, index) => {
                const [x, y] = corner(index, shape.r);
                return (
                  <line
                    key={stat}
                    className={cn("p5r-social__ray", {
                      "is-lit": lit === stat,
                    })}
                    x1={shape.x}
                    y1={shape.y}
                    x2={x}
                    y2={y}
                  />
                );
              })}
            </svg>
            {stats.map((stat, index) => {
              const [x, y] = corner(index, shape.r + shape.reach);
              const [w, h] = shape.icon;
              return (
                <TipHost
                  as="span"
                  key={stat.stat}
                  className={cn("p5r-social__icon", {
                    "is-lit": lit === stat.stat,
                  })}
                  style={{
                    left: x - w / 2,
                    top: y - h / 2,
                    ...vars({ "--k": index, "--r": `${ICON_TILTS[index]}deg` }),
                  }}
                  {...light(stat.stat)}
                >
                  <Sprite
                    id={`sbig:${stat.stat}`}
                    fit={shape.art}
                    className="p5r-sprite--inverted"
                  />
                  <SocialTip {...stat} />
                </TipHost>
              );
            })}
          </div>
        </>
      )}
      <div className="p5r-social__rows">
        {stats.map((stat) => (
          <TipHost
            key={stat.stat}
            className="p5r-social__row"
            {...light(stat.stat)}
          >
            <StatName stat={stat.stat} />
            <FitText className="p5r-social__title">
              {name(names.titles[stat.stat]?.[stat.rank - 1] ?? "")}
            </FitText>
            <span className="p5r-social__pips">
              {RANKS.map((rank) => (
                <i
                  key={rank}
                  className={cn({
                    "is-on": rank <= stat.rank,
                    "is-max": stat.rank === MAX_SOCIAL_RANK,
                  })}
                />
              ))}
            </span>
            <SocialTip {...stat} />
          </TipHost>
        ))}
      </div>
    </div>
  );
}

export const Persona5RoyalSocialWidget = persona5RoyalWidget({
  type: "g_persona_5_royal_social",
  needsNames: true,
  hasControls: true,
  read: (data): SocialStat[] => {
    const known = mapRecords(data.stats, (item): SocialStat => ({
      stat: capital(readText(item, "stat")),
      points: readNum(item, "points"),
      rank: Math.min(MAX_SOCIAL_RANK, Math.max(1, readNum(item, "rank", 1))),
      next: readOptionalNum(item, "nextRankAt"),
    }));
    return SOCIAL_STATS.map(
      (stat) =>
        known.find((item) => item.stat === stat) ?? {
          stat,
          points: 0,
          rank: 1,
          next: null,
        }
    );
  },
  summary: (stats, { t }) =>
    t("widget_persona_5_royal_social_summary", {
      stats: stats
        .map(({ stat, rank }) => {
          const label = t(`widget_persona_5_royal_stat_${stat.toLowerCase()}`);
          return `${label} ${rank}/${MAX_SOCIAL_RANK}`;
        })
        .join(", "),
    }),
  render: (stats, view) => (
    <GameCard view={view} className="p5r--social">
      <SocialCard stats={stats} />
    </GameCard>
  ),
});

const DECKS = {
  narrow: { logo: 112, h: 236, rows: 5, max: 80, gap: 9, space: 8, side: 30 },
  medium: { logo: 126, h: 244, rows: 4, max: 80, gap: 12, space: 8, side: 38 },
  wide: { logo: 150, h: 232, rows: 3, max: 104, gap: 14, space: 12, side: 36 },
};
const CARD_SHAPE = 2;
const MIN_CARD_STEP = 0.5;
const DECK_GAIN = 1.02;
const LOOSE_DECK_GAIN = 1.2;
const RANK_ART = { rank: [0.5, 0.5], max: [0.75, 0.45] } as const;
const CARD_TILTS = [-2.4, -1.2, 0, 1.2, 2.4];
const FAITH_ABILITIES = 36;
const FAITH_IDS = new Set([33, 34]);
const SUMIRE = "Sumire";
const ARCANA_ROOM = { w: 176, size: 22 };
const ABILITY_ROOM = { w: 400, size: 23 };
const EMPTY_FAN = [0, 1, 2, 3, 4];

interface Confidant {
  id: number;
  arcana: string;
  rank: number;
  points: number;
  isRomance: boolean;
  isSumire: boolean;
}

function ConfidantAbility({ confidant }: Readonly<{ confidant: Confidant }>) {
  const { names, table, say, number } = useGame();
  const { id, rank, points } = confidant;
  const isMax = rank >= MAX_RANK;
  const abilities =
    names.abilities[FAITH_IDS.has(id) ? FAITH_ABILITIES : id] ?? [];
  const ability = isMax
    ? (abilities.findLast(([at]) => at === MAX_RANK) ?? abilities.at(-1))
    : abilities.find(([at]) => at > rank);
  const words = ability && table.abilities[ability[1]];
  if (!words) return null;
  return (
    <span className="p5r-tip__ability">
      <span className="p5r-tip__ability-head">
        <i>{say(isMax ? "final_ability" : "next_ability")}</i>
        {!isMax && (
          <span>
            <em>{say("rank_mark")}</em>
            <Sprite
              id={`rk:${ability[0]}`}
              fit={[30, 28]}
              text={`${ability[0]}`}
            />
          </span>
        )}
      </span>
      <b
        style={{
          fontSize: Math.min(
            ABILITY_ROOM.size,
            ABILITY_ROOM.w / words[0].length
          ),
        }}
      >
        {words[0]}
      </b>
      <p>{words[1]}</p>
      {points > 0 && !isMax && (
        <u>
          {say("affinity")}
          <em>{number(points)}</em>
        </u>
      )}
    </span>
  );
}

function ConfidantTip({ confidant }: Readonly<{ confidant: Confidant }>) {
  const { names, name, say } = useGame();
  const { arcana, rank, isRomance, isSumire } = confidant;
  const who = isSumire ? SUMIRE : arcana;
  const arcanaName = name(arcana);
  const isMax = rank >= MAX_RANK;
  return (
    <span className="p5r-tip p5r-tip--confidant">
      <span className="p5r-tip__panel" />
      <svg
        className="p5r-tip__burst"
        viewBox="-1.1 -1.1 2.2 2.2"
        aria-hidden="true"
      >
        <path d={STAR_PATH} fill="#fff" />
        <path d={STAR_PATH} fill="#0a0a0a" transform="scale(.84)" />
        <path d={STAR_PATH} fill="#e5191c" transform="scale(.68)" />
      </svg>
      <span className="p5r-tip__portrait">
        <Sprite id={`cpt:${who}`} fit={[158, 178]} />
      </span>
      <span className="p5r-tip__name">
        <b>
          {name(isSumire ? "Sumire Yoshizawa" : (names.who[arcana] ?? arcana))}
        </b>
      </span>
      <span className="p5r-tip__arcana">
        <span>
          <i className="p5r-tip__arcana-label">{say("arcana")}</i>
          <i
            className="p5r-tip__arcana-name"
            style={{
              fontSize: Math.min(
                ARCANA_ROOM.size,
                ARCANA_ROOM.w / arcanaName.length
              ),
            }}
          >
            {arcanaName}
          </i>
          <RankStars rank={rank} isRomance={isRomance} />
        </span>
      </span>
      <span className="p5r-tip__card">
        <Sprite id={`card:${arcana}`} fit={[54, 108]} />
      </span>
      <span className="p5r-tip__rank">
        {isMax ? (
          <Sprite id="max" fit={[78, 44]} text={say("max_mark")} />
        ) : (
          <>
            <i>{say("rank_mark")}</i>
            <Sprite id={`rk:${rank}`} fit={[46, 46]} text={`${rank}`} />
          </>
        )}
      </span>
      <ConfidantAbility confidant={confidant} />
      <span className="p5r-tip__logo">
        <Sprite id={`logo:${who}`} fit={[170, 52]} />
      </span>
    </span>
  );
}

interface Deck {
  card: number;
  perRow: number;
  step: number;
}

function dealDeck(
  count: number,
  width: number,
  { h, rows, max, gap, space }: (typeof DECKS)["wide"]
): Deck {
  let best: Deck & { area: number } = { card: 0, perRow: 1, step: 0, area: 0 };
  for (let row = 1; row <= rows; row += 1) {
    const perRow = Math.ceil(count / row);
    const card = Math.min(
      max,
      (h - (row - 1) * gap) / row / CARD_SHAPE,
      width / (1 + MIN_CARD_STEP * Math.max(0, perRow - 1))
    );
    const step =
      perRow > 1 ? Math.min(card + space, (width - card) / (perRow - 1)) : card;
    const area =
      Math.min(step, card) * card * (step >= card ? LOOSE_DECK_GAIN : 1);
    if (area > best.area * DECK_GAIN) best = { card, perRow, step, area };
  }
  return { ...best, card: Math.floor(best.card) };
}

function NoConfidants({ size }: Readonly<{ size: keyof typeof DECKS }>) {
  const { box, say } = useGame();
  return (
    <div
      className={cn(
        "p5r-confidants p5r-confidants--empty",
        `p5r-confidants--${size}`
      )}
    >
      <StarWall
        w={Math.ceil(box.w)}
        h={Math.ceil(box.h)}
        className="p5r-confidants__backdrop"
      />
      <i className="p5r-confidants__slash" />
      <div className="p5r-confidants__logo">
        <Sprite id="confw" w={DECKS[size].logo} text={say("confidants")} />
      </div>
      <div className="p5r-confidants__fan">
        {EMPTY_FAN.map((index) => (
          <span key={index} style={vars({ "--i": index, "--odd": index % 2 })}>
            <i>?</i>
          </span>
        ))}
      </div>
      <Sprite
        id="pose:mission"
        fit={[250, 250]}
        className="p5r-confidants__pose p5r-pose"
      />
      <Banner>{say("no_confidants")}</Banner>
    </div>
  );
}

function ConfidantsCard({
  confidants,
}: Readonly<{ confidants: readonly Confidant[] }>) {
  const { box, say, name } = useGame();
  const size = cardWidth(box.w);
  if (!confidants.length) return <NoConfidants size={size} />;
  const layout = DECKS[size];
  const { card, perRow, step } = dealDeck(
    confidants.length,
    box.w - layout.side,
    layout
  );
  const rows = Array.from(
    { length: Math.ceil(confidants.length / perRow) },
    (_, row) => confidants.slice(row * perRow, (row + 1) * perRow)
  );
  const maxed = confidants.filter(({ rank }) => rank >= MAX_RANK).length;
  const loved = confidants.filter(({ isRomance }) => isRomance).length;
  return (
    <div className={cn("p5r-confidants", `p5r-confidants--${size}`)}>
      <div className="p5r-confidants__logo">
        <Sprite id="confw" w={layout.logo} text={say("confidants")} />
      </div>
      <div
        className={cn("p5r-confidants__grid", {
          "is-overlapping": step < card,
        })}
      >
        {rows.map((row, rowIndex) => (
          <div key={rowIndex} className="p5r-confidants__row">
            {row.map((confidant, index) => {
              const { id, arcana, rank, isRomance } = confidant;
              const order = rowIndex * perRow + index;
              const isMax = rank >= MAX_RANK;
              const [w, h] = RANK_ART[isMax ? "max" : "rank"];
              return (
                <TipHost
                  key={id}
                  className="p5r-confidants__card"
                  style={{
                    marginLeft: index ? Math.round(step - card) : 0,
                    ...vars({
                      "--d": order,
                      "--card": `${card}px`,
                      "--rot": `${CARD_TILTS[(order * 7) % CARD_TILTS.length]}deg`,
                    }),
                  }}
                >
                  <Sprite
                    id={`card:${arcana}`}
                    fit={[card, card * CARD_SHAPE]}
                    className="p5r-confidants__face"
                    text={name(arcana)}
                  />
                  <span className="p5r-confidants__rank">
                    <Sprite
                      id={isMax ? "max" : `rk:${rank}`}
                      fit={[card * w, card * h]}
                      text={isMax ? say("max_mark") : `${rank}`}
                    />
                  </span>
                  {isRomance && (
                    <span className="p5r-confidants__heart">♥</span>
                  )}
                  <ConfidantTip confidant={confidant} />
                </TipHost>
              );
            })}
          </div>
        ))}
      </div>
      <div className="p5r-confidants__footer">
        <span>{say("bonds", { count: confidants.length })}</span>
        <span>
          {`${maxed} ${say("max_mark")}`}
          {loved > 0 && ` · ${loved} ♥`}
        </span>
      </div>
    </div>
  );
}

export const Persona5RoyalConfidantsWidget = persona5RoyalWidget({
  type: "g_persona_5_royal_confidants",
  needsNames: true,
  hasControls: true,
  read: (data) =>
    mapRecords(data.confidants, (item): Confidant => ({
      id: readNum(item, "id"),
      arcana: readText(item, "arcana"),
      rank: Math.min(MAX_RANK, readNum(item, "rank")),
      points: readNum(item, "points"),
      isRomance: readFlag(item, "romance"),
      isSumire: readText(item, "name").includes(SUMIRE),
    })).sort((a, b) => b.rank - a.rank || b.points - a.points),
  summary: (confidants, { t }) =>
    confidants.length
      ? t("widget_persona_5_royal_confidants_summary", {
          count: confidants.length,
          max: confidants.filter(({ rank }) => rank >= MAX_RANK).length,
          romances: confidants.filter(({ isRomance }) => isRomance).length,
        })
      : t("widget_persona_5_royal_no_confidants"),
  render: (confidants, view) => (
    <GameCard view={view} className="p5r--confidants">
      <ConfidantsCard confidants={confidants} />
    </GameCard>
  ),
});

const TEAM_SIZE = 10;
const HP_COLOR = "#62f8d8";
const SP_COLOR = "#fa62e4";
const TEAM_BOTTOM_PX = 6;
const TEAM_TILTS = [0, 5, -3, 3];
const SMALL_TILT_SHARE = 0.6;
const HEAD_SHARE = 0.64;
const COLUMN_GAP_PX = 9;
const COLUMN_EDGE_PX = 2;
const TWO_COLUMNS_ABOVE = 5;
const CROWD_ABOVE = 6;
const LARGE_ROW_PX = 44;
const VITAL_LABEL_SHARE = 0.78;
const SOLO_DIGIT_PX = { long: 17, short: 22 };
const MIN_WIDE_ROWS = 3;
const HUGE_HEAD_PX = 104;
const MAX_HEAD_PX = 82;
const SMALL_TEXT = { nameShare: 0.4, vitalShare: 0.33 };
const CROWD_TEXT = { nameShare: 0.32, vitalShare: 0.28 };
const MAX_SMALL_NAME_PX = 12;
const SMALL_LEVEL_SHARE = 0.56;
const TEAMS = {
  wide: {
    ...SMALL_TEXT,
    top: 34,
    maxPitch: Infinity,
    headShare: 1.32,
    rowShare: 0.88,
  },
  narrow: {
    ...SMALL_TEXT,
    top: 34,
    maxPitch: 76,
    headShare: 1.3,
    rowShare: 0.86,
  },
  crowd: {
    ...CROWD_TEXT,
    top: 27,
    maxPitch: 76,
    headShare: 1.3,
    rowShare: 0.94,
  },
};
const TEAM_TEXT = {
  huge: { nameSize: 25, vitalSize: 19, levelSize: 26 },
  large: { nameSize: 16, vitalSize: 13, levelSize: 17 },
};
const LONG_DIGITS_ABOVE = 99;
const MISSING_THIEVES = [
  "Ryuji",
  "Morgana",
  "Ann",
  "Yusuke",
  "Makoto",
  "Haru",
  "Futaba",
];
const STRIPS = [
  "0 30%,24% 14%,27% 24%,72% 8%,74% 0,100% 6%,95% 46%,99% 60%,93% 100%,30% 92%,28% 100%,4% 88%",
  "2% 22%,30% 16%,33% 4%,68% 12%,71% 2%,97% 8%,100% 40%,94% 52%,98% 94%,62% 90%,60% 100%,0 92%",
  "0 26%,28% 10%,30% 20%,70% 6%,72% 14%,100% 0,96% 50%,100% 64%,95% 96%,34% 100%,31% 90%,3% 96%",
  "3% 18%,26% 22%,29% 8%,66% 14%,69% 4%,98% 10%,94% 42%,100% 56%,96% 100%,58% 92%,55% 98%,0 86%",
];

interface Thief {
  member: string;
  level: number;
  hp: number;
  sp: number;
  persona: PersonaInfo | null;
}

interface ThiefRow {
  head: number;
  isLarge: boolean;
  isHuge: boolean;
  nameSize: number;
  vitalSize: number;
  levelSize: number;
  styleOf: (index: number) => React.CSSProperties;
}

function lineUp(count: number, width: number, height: number): ThiefRow {
  const isWide = cardWidth(width) !== "narrow";
  const hasColumns = isWide && count > TWO_COLUMNS_ABOVE;
  const perColumn = hasColumns ? Math.ceil(count / 2) : count;
  const rows =
    isWide && !hasColumns ? Math.max(MIN_WIDE_ROWS, count) : perColumn;
  const isCrowd = !isWide && count > CROWD_ABOVE;
  let team = isWide ? TEAMS.wide : TEAMS.narrow;
  if (isCrowd) team = TEAMS.crowd;
  const { top } = team;
  const pitch = Math.min(team.maxPitch, (height - top - TEAM_BOTTOM_PX) / rows);
  const isHuge = isWide && !hasColumns;
  const isLarge = isWide || pitch > LARGE_ROW_PX;
  const head = Math.round(
    Math.min(pitch * team.headShare, isHuge ? HUGE_HEAD_PX : MAX_HEAD_PX)
  );
  const rowHeight = pitch * team.rowShare;
  let text = {
    nameSize: Math.min(MAX_SMALL_NAME_PX, pitch * team.nameShare),
    vitalSize: pitch * team.vitalShare,
    levelSize: Math.round(pitch * SMALL_LEVEL_SHARE),
  };
  if (isHuge) text = TEAM_TEXT.huge;
  else if (isLarge) text = TEAM_TEXT.large;
  const columnW = (width - COLUMN_EDGE_PX * 2 - COLUMN_GAP_PX) / 2;
  return {
    head,
    isLarge,
    isHuge,
    ...text,
    styleOf: (index) => {
      const column = hasColumns ? Math.floor(index / perColumn) : 0;
      const row = hasColumns ? index % perColumn : index;
      const tilt = TEAM_TILTS[(row + column) % TEAM_TILTS.length];
      return {
        top: top + row * pitch,
        height: rowHeight,
        ...(hasColumns && {
          left: COLUMN_EDGE_PX + column * (columnW + COLUMN_GAP_PX),
          width: columnW,
          right: "auto",
        }),
        ...vars({
          "--x": `${tilt * (isLarge ? 1 : SMALL_TILT_SHARE)}px`,
          "--hs": `${head}px`,
          "--x0": `${Math.round(head * HEAD_SHARE)}px`,
          "--d": index,
        }),
      };
    },
  };
}

const stripOf = (index: number) => ({
  clipPath: `polygon(${STRIPS[index % STRIPS.length]})`,
});

const Vital = ({
  kind,
  value,
  size,
}: Readonly<{ kind: "hp" | "sp"; value: number; size: number }>) => {
  const color = kind === "hp" ? HP_COLOR : SP_COLOR;
  return (
    <span className="p5r-thieves__vital" style={vars({ "--c": color })}>
      <Sprite
        id={`pl:${kind}`}
        h={Math.round(size * VITAL_LABEL_SHARE)}
        tint={color}
      />
      <Figures value={value} h={size} tint={color} />
    </span>
  );
};

function ThiefTip({
  member,
  persona,
}: Readonly<{ member: string; persona: PersonaInfo }>) {
  const { sprite } = useGame();
  const mask = `mask:${member}`;
  return (
    <Tip tone="dark" kind="thief">
      <span className="p5r-tip__thief">
        <svg viewBox="-1.1 -1.1 2.2 2.2" aria-hidden="true">
          <path d={STAR_PATH} fill="#fff" />
          <path d={STAR_PATH} fill="#e5191c" transform="scale(.88)" />
          <path d={STAR_PATH} fill="#0a0a0a" transform="scale(.62)" />
          <path d={STAR_PATH} fill="#e5191c" transform="scale(.44)" />
        </svg>
        <Sprite id={sprite(mask) ? mask : `head:${member}`} fit={[84, 92]} />
        <span>
          <Sprite id="lab:persona" fit={[112, 28]} />
          <PersonaTitle persona={persona} />
        </span>
      </span>
      <PersonaSheet persona={persona} />
    </Tip>
  );
}

function SoloThief({ thief }: Readonly<{ thief: Thief }>) {
  const { box, names, name, say } = useGame();
  const { member, level, hp, sp, persona } = thief;
  const isWide = cardWidth(box.w) !== "narrow";
  const isLong = Math.min(hp, sp) > LONG_DIGITS_ABOVE;
  return (
    <TipHost
      className={cn("p5r-thieves p5r-thieves--solo", {
        "p5r-thieves--wide": isWide,
      })}
      isActive={Boolean(persona)}
    >
      <i className="p5r-thieves__lines" />
      <i className="p5r-thieves__slash" />
      <Sprite id="wanted" fit={[250, 168]} className="p5r-thieves__joker" />
      <div className="p5r-thieves__name">
        <b>{name(names.codenames[member] ?? member)}</b>
        <em>{say("level_short", { level })}</em>
      </div>
      <div className="p5r-thieves__gauges">
        {(
          [
            ["hp", hp, HP_COLOR],
            ["sp", sp, SP_COLOR],
          ] as const
        ).map(([kind, value, color]) => (
          <div key={kind}>
            <Sprite id={`hl:${kind}`} fit={[18, 12]} />
            <Digits
              value={value}
              set="bd"
              h={SOLO_DIGIT_PX[isLong ? "long" : "short"]}
            />
            <u style={vars({ "--c": color })} />
          </div>
        ))}
      </div>
      <div className="p5r-thieves__missing">
        {MISSING_THIEVES.slice(0, isWide ? undefined : 5).map((missing) => (
          <span key={missing}>
            <Sprite id={`head:${missing}`} fit={[34, 34]} />
          </span>
        ))}
      </div>
      <Banner>{say("no_thieves")}</Banner>
      {persona && <ThiefTip member={member} persona={persona} />}
    </TipHost>
  );
}

function ThievesCard({ thieves }: Readonly<{ thieves: readonly Thief[] }>) {
  const { box, names, name, sprite, say } = useGame();
  if (thieves.length === 1) return <SoloThief thief={thieves[0]} />;
  const line = lineUp(thieves.length, box.w, box.h);
  const { head, isLarge, isHuge, nameSize, vitalSize, levelSize } = line;
  return (
    <div className="p5r-thieves">
      <StarWall
        w={Math.ceil(box.w)}
        h={Math.ceil(box.h)}
        zoom={1.15}
        className="p5r-thieves__stars"
      />
      <div className="p5r-thieves__strips">
        {thieves.map(({ member }, index) => (
          <div
            key={member}
            className="p5r-thieves__strip"
            style={line.styleOf(index)}
          >
            <i style={stripOf(index)} />
            <Sprite id={`head:${member}`} fit={[head, head]} />
          </div>
        ))}
      </div>
      {thieves.map(({ member, level, hp, sp, persona }, index) => {
        const mask = `mask:${member}`;
        return (
          <TipHost
            key={member}
            className={cn("p5r-thieves__member", {
              "is-large": isLarge,
              "is-huge": isHuge,
            })}
            isActive={Boolean(persona)}
            style={{
              ...line.styleOf(index),
              ...vars({ "--zn": `${nameSize}px` }),
            }}
          >
            <div className="p5r-thieves__masked">
              <u />
              <i style={stripOf(index)} />
              <Sprite
                id={sprite(mask) ? mask : `head:${member}`}
                fit={[head, head]}
              />
            </div>
            {!isLarge && (
              <span className="p5r-thieves__figure">
                <Figures value={level} h={levelSize} tint="#fff" />
              </span>
            )}
            <span className="p5r-thieves__text">
              <span className="p5r-thieves__line">
                {isLarge && (
                  <span className="p5r-thieves__level">
                    <Sprite id="pl:lv" h={levelSize / 2} tint="#fff" />
                    <Figures value={level} h={levelSize} tint="#fff" />
                  </span>
                )}
                <b>{name(names.codenames[member] ?? member)}</b>
              </span>
              <span className="p5r-thieves__vitals">
                <Vital kind="hp" value={hp} size={vitalSize} />
                <Vital kind="sp" value={sp} size={vitalSize} />
              </span>
            </span>
            {persona && <ThiefTip member={member} persona={persona} />}
          </TipHost>
        );
      })}
      <CardLabel>
        {`${thieves.length}/${TEAM_SIZE} ${say("thieves")}`}
      </CardLabel>
    </div>
  );
}

export const Persona5RoyalThievesWidget = persona5RoyalWidget({
  type: "g_persona_5_royal_thieves",
  needsNames: true,
  hasControls: true,
  read: (data, names) => {
    const thieves = mapRecords(data.thieves, (item): Thief | null => {
      const member = capital(readText(item, "member"));
      if (!(member in names.codenames)) return null;
      return {
        member,
        level: readNum(item, "level"),
        hp: readNum(item, "hp"),
        sp: readNum(item, "sp"),
        persona: readPersona(item.persona),
      };
    });
    return thieves.length ? thieves : null;
  },
  summary: (thieves, { t }) =>
    t("widget_persona_5_royal_thieves_summary", {
      total: thieves.length,
      all: TEAM_SIZE,
      members: thieves
        .map(({ member, level, hp, sp }) =>
          t("widget_persona_5_royal_thief_summary", { member, level, hp, sp })
        )
        .join("; "),
    }),
  render: (thieves, view) => (
    <GameCard view={view} className="p5r--thieves">
      <ThievesCard thieves={thieves} />
    </GameCard>
  ),
});
