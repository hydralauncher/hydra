import type { CSSProperties } from "react";
import cn from "classnames";
import { mapRecords, type Raw } from "../slot-game/raw-read";
import { amount, readRecord, readText } from "./metaphor-data";
import {
  Boil,
  digitsAspect,
  Digits,
  EmptyPlate,
  FitSprite,
  Grain,
  hostProps,
  Sprite,
  spriteSize,
} from "./metaphor-parts";
import { TipCard } from "./metaphor-tips";
import { gameName, type MetaphorView } from "./metaphor-view";
import { PAIR_WIDTH } from "./metaphor-view";
import { metaphorWidget } from "./metaphor-widget";

const ROCKS = ["q:kf1", "q:kf2", "q:kf3", "q:kf4"];
const FEATS = [
  ["debatesWon", "debates"],
  ["gauntletDuelsWon", "duels"],
  ["coliseumRanks", "coliseum"],
  ["relicsFound", "relics"],
] as const;

const readProgress = (data: Raw, key: string) => {
  const progress = readRecord(data, key);
  return progress
    ? { done: amount(progress, "done"), total: amount(progress, "total") }
    : null;
};

const readRanking = (data: Raw) => ({
  rank: amount(data, "rank"),
  previous: amount(data, "previousRank"),
  feats: FEATS.flatMap(([key, label]) => {
    const progress = readProgress(data, key);
    return progress ? [{ label, ...progress }] : [];
  }),
});

type Ranking = ReturnType<typeof readRanking>;

function fitDigits(
  view: MetaphorView,
  value: number,
  width: number,
  height: number
) {
  return Math.min(
    height,
    Math.floor(width / (digitsAspect(view, String(value), "rn") || 1))
  );
}

function rankingLabel(view: MetaphorView, ranking: Ranking) {
  const title = view.t("widget_metaphor_popularity");
  if (!ranking.rank) return `${title}: ${view.t("widget_metaphor_unranked")}`;
  const climbed = ranking.previous > ranking.rank;
  const before = climbed
    ? `, ${view.t("widget_metaphor_previous_rank", { rank: view.number(ranking.previous) })}`
    : "";
  return `${title} ${view.number(ranking.rank)}${before}`;
}

function rankingCard(ranking: Ranking, view: MetaphorView) {
  const square = view.variant === "v11";
  const { rank, previous } = ranking;
  const label = view.t("widget_metaphor_popularity");
  const noSize = spriteSize(view, "l:no");
  let width = rank > 999 ? 152 : 120;
  if (square && noSize) width = Math.floor(142 - (14.4 * noSize.w) / noSize.h);
  return (
    <div
      className={cn("mf-tl mf-rnk mf-bgp mf-host", {
        "mf-v11": square,
        "mf-e0": !rank,
      })}
      {...(rank ? hostProps(view, rankingLabel(view, ranking)) : {})}
    >
      <Grain />
      <span className="mf-kc9">
        <Sprite view={view} id="q:kc" h={180} />
      </span>
      <span className="mf-kc9 mf-b">
        <Sprite view={view} id="q:kc" h={250} />
      </span>
      <span className="mf-kf9">
        <Boil view={view} keys={ROCKS} h={171} seconds={0.16} />
      </span>
      <span className="mf-kl9">
        <Sprite view={view} id="q:brush" h={22} />
        <b data-mw={168}>{label}</b>
      </span>
      {rank ? (
        <>
          <div className="mf-kn9">
            <span className="mf-nr9">
              <Sprite view={view} id="l:no" h={18} />
            </span>
            <Digits
              view={view}
              value={rank}
              set="rn"
              h={fitDigits(view, rank, width, square ? 36 : 58)}
            />
          </div>
          {previous > rank && (
            <div className="mf-kp9">
              <i />
              <Digits view={view} value={previous} set="rn" h={18} />
            </div>
          )}
          <TipCard
            view={view}
            kind="mf-kr9"
            title={label}
            art={<Boil view={view} keys={ROCKS} h={96} seconds={0.16} />}
          >
            <span className="mf-k6i">
              {ranking.feats.map((feat) => (
                <span key={feat.label} className="mf-k6row mf-r8">
                  <span>
                    <b>{view.t(`widget_metaphor_${feat.label}`)}</b>
                  </span>
                  <em>
                    {feat.done}
                    <small>/{feat.total}</small>
                  </em>
                </span>
              ))}
            </span>
          </TipCard>
        </>
      ) : (
        <EmptyPlate
          view={view}
          text={view.t("widget_metaphor_unranked")}
          width={150}
        />
      )}
    </div>
  );
}

export const MetaphorRankingWidget = metaphorWidget({
  type: "g_metaphor_ranking",
  variant: (_size, width) =>
    width >= PAIR_WIDTH
      ? { name: "v21", w: 348, h: 168 }
      : { name: "v11", w: 168, h: 168 },
  read: readRanking,
  summary: (ranking, view) => rankingLabel(view, ranking),
  render: rankingCard,
  hasControls: true,
});

const HEADLINES = [
  "enemiesDefeated",
  "weaknessesExploited",
  "oneTurnKills",
  "ailmentsInflicted",
];
const DETAILS = [
  "enemyTypes",
  "bountiesDefeated",
  "synthesisSkillsUsed",
  "knockoutsSuffered",
];

const readBattle = (data: Raw) => ({
  headlines: HEADLINES.map((key) => amount(data, key)),
  details: DETAILS.map((key) => ({ key, value: amount(data, key) })),
  enemies: mapRecords(data.enemies, (item) => ({
    name: readText(item, "name"),
    count: amount(item, "count"),
  })).slice(0, 5),
});

type Battle = ReturnType<typeof readBattle>;

function BigNumber({
  view,
  value,
  height,
  max,
}: Readonly<{
  view: MetaphorView;
  value: number;
  height: number;
  max: number;
}>) {
  const digits = Array.from(String(value));
  const width = digits.reduce((sum, digit, i) => {
    const size = spriteSize(view, `nr:${digit}`);
    if (!size) return sum;
    return sum + (size.w / size.h) * (i ? 0.7 : 1) * height - (i ? 3 : 0);
  }, 0);
  const fitted = Math.min(1, max / (width || 1)) * height;
  return (
    <span className="mf-nm0">
      {digits.map((digit, i) => (
        <Sprite
          key={i}
          view={view}
          id={`nr:${digit}`}
          h={+(fitted * (i ? 0.7 : 1)).toFixed(1)}
        />
      ))}
    </span>
  );
}

const statLabel = (view: MetaphorView, key: string) =>
  view.t(`widget_metaphor_${key}`);

function DetailRows({
  view,
  battle,
}: Readonly<{ view: MetaphorView; battle: Battle }>) {
  return (
    <>
      <span className="mf-k6i">
        {battle.enemies.slice(1).map((enemy) => (
          <span key={enemy.name} className="mf-k6row mf-r8">
            <span>
              <b>{gameName(view, enemy.name)}</b>
            </span>
            <em>×{enemy.count}</em>
          </span>
        ))}
      </span>
      <span className="mf-k6i mf-x0">
        {battle.details.map(({ key, value }) => (
          <span key={key} className="mf-k6row mf-r8">
            <span>
              <b>{statLabel(view, key)}</b>
            </span>
            <em>{view.number(value)}</em>
          </span>
        ))}
      </span>
    </>
  );
}

function battleSummary(battle: Battle, view: MetaphorView) {
  const [top] = battle.enemies;
  if (!battle.headlines[0] && !top) return view.t("widget_metaphor_no_battles");
  const rows = HEADLINES.map(
    (key, i) => `${statLabel(view, key)} ${view.number(battle.headlines[i])}`
  );
  if (top) {
    rows.push(
      `${view.t("widget_metaphor_most_defeated")} ${gameName(view, top.name)} ${top.count}`
    );
  }
  return rows.join(", ");
}

function battleCard(battle: Battle, view: MetaphorView) {
  const tall = view.variant === "v22";
  const [top] = battle.enemies;
  const empty = !battle.headlines[0] && !top;
  const header = (
    <>
      <span className="mf-sw0">
        <Sprite view={view} id="rs:sw" h={186} />
      </span>
      <span className="mf-ik0">
        <Sprite view={view} id="rs:ink" h={160} />
      </span>
      <span className="mf-rs0">
        <FitSprite view={view} id="w:result" w={150} h={38} />
      </span>
      {battle.headlines.map((value, i) => (
        <div
          key={HEADLINES[i]}
          className={cn("mf-st0", `mf-p${i}`)}
          style={{ "--mf-i": i } as CSSProperties}
        >
          <Sprite view={view} id="rs:ac" h={74} className="mf-ac0" />
          <BigNumber
            view={view}
            value={value}
            height={32}
            max={i % 2 ? 104 : 112}
          />
          <b data-mw={i % 2 ? 112 : 116}>{statLabel(view, HEADLINES[i])}</b>
        </div>
      ))}
      {empty && (
        <EmptyPlate
          view={view}
          text={view.t("widget_metaphor_no_battles")}
          width={170}
        />
      )}
      {!empty && top && (
        <div className="mf-sp0">
          <i data-mw={118}>{view.t("widget_metaphor_most_defeated")}</i>
          <span>
            <b data-mw={176}>{gameName(view, top.name)}</b>
            <em>×</em>
            <Digits view={view} value={top.count} set="rn" h={13} />
          </span>
        </div>
      )}
    </>
  );
  return (
    <div
      className={cn("mf-tl mf-bat mf-bgp", {
        "mf-v22": tall,
        "mf-e0": empty,
        "mf-host": !tall,
      })}
      {...(tall || empty
        ? {}
        : hostProps(view, view.t("widget_metaphor_most_defeated")))}
    >
      <Grain />
      {tall ? <div className="mf-zb0">{header}</div> : header}
      {tall && !empty && (
        <div className="mf-zb1">
          {battle.enemies.map((enemy) => (
            <div key={enemy.name}>
              <b data-mw={236}>{gameName(view, enemy.name)}</b>
              <em>×</em>
              <Digits view={view} value={enemy.count} set="rn" h={13} />
            </div>
          ))}
        </div>
      )}
      {tall && (
        <div className="mf-zb2">
          {battle.details.map(({ key, value }) => (
            <div key={key}>
              <b data-mh={29}>{statLabel(view, key)}</b>
              <Digits
                view={view}
                value={value}
                set="rn"
                h={fitDigits(view, value, 50, 15)}
              />
            </div>
          ))}
        </div>
      )}
      {!tall && !empty && (
        <TipCard
          view={view}
          kind="mf-kb0"
          title={view.t("widget_metaphor_most_defeated")}
        >
          <DetailRows view={view} battle={battle} />
        </TipCard>
      )}
    </div>
  );
}

export const MetaphorBattleWidget = metaphorWidget({
  type: "g_metaphor_battle",
  variant: (size) =>
    size.h >= 2
      ? { name: "v22", w: 348, h: 348 }
      : { name: "v21", w: 348, h: 168 },
  read: readBattle,
  summary: battleSummary,
  render: battleCard,
  hasControls: true,
});
