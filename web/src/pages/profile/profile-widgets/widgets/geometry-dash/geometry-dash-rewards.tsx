import { useState } from "react";
import {
  geometryDashWidget,
  type GeometryDashView,
} from "./geometry-dash-widget";
import { count, records, textOf } from "./geometry-dash-data";
import {
  Backdrop,
  Bar,
  Button,
  Sprite,
  Stage,
  Text,
  round,
  spriteSize,
} from "./geometry-dash-parts";

const GROUPS = [
  ["daily_small", "c1"],
  ["daily_large", "c2"],
  ["treasure_room", "c3"],
  ["weekly", "c4"],
  ["event", "c5"],
  ["other", "c9"],
] as const;
const PAID = [
  ["orbs", "atlas", "orb", 11],
  ["diamonds", "atlas", "diamond", 10],
  ["demonKeys", "rewards_sheet", "dkey", 9],
  ["goldKeys", "rewards_sheet", "gkey", 9],
  ["shards", "rewards_sheet", "shard", 12],
] as const;
const KIND_SPRITE: Record<string, string> = {
  orbs: "orb",
  coins: "coin",
  stars: "star",
};
const QUEST_SLOTS = [1, 2, 3];

interface Chest {
  group: string;
  sprite: string;
  opened: number;
  paid: number[];
}

interface Quest {
  kind: string;
  goal: number;
  progress: number;
  reward: number;
  position: number;
}

interface Rewards {
  chests: Chest[];
  active: Quest[];
  upcoming: Quest[];
  claimed: number;
  claimedDiamonds: number;
  demonKeys: number;
  goldKeys: number;
}

const readQuests = (value: unknown): Quest[] =>
  records(value).map((quest) => ({
    kind: textOf(quest.kind),
    goal: count(quest.goal),
    progress: count(quest.progress),
    reward: count(quest.reward),
    position: count(quest.position),
  }));

function Chests({
  chests,
  view,
}: Readonly<{ chests: Chest[]; view: GeometryDashView }>) {
  const { t, number } = view.text;
  return (
    <div className="gd-chests">
      {chests.map((chest) => {
        const name = t(`widget_geometry_dash_chest_${chest.group}`);
        const size = spriteSize(view, "rewards_sheet", chest.sprite, 40);
        const paid = PAID.map(
          (pay, index) => [pay, chest.paid[index]] as const
        ).filter(([, value]) => value > 0);
        return (
          <div
            key={chest.group}
            className="gd-chest"
            role="img"
            aria-label={[
              `${name}: ${t("widget_geometry_dash_opened", { count: chest.opened })}`,
              ...paid.map(
                ([[key], value]) =>
                  `${t(`widget_geometry_dash_${key}`)} ${number(value)}`
              ),
            ].join(", ")}
          >
            <Sprite
              view={view}
              sheet="rewards_sheet"
              name="shadow"
              height={8}
              style={{ position: "absolute", left: 5, top: 33, opacity: 0.5 }}
            />
            <Sprite
              view={view}
              sheet="rewards_sheet"
              name={chest.sprite}
              height={40}
              style={{
                position: "absolute",
                left: round(29 - size.width / 2),
                top: 4,
                opacity: chest.opened ? 1 : 0.4,
              }}
            />
            <div className="gd-chest__name">
              <Text view={view} px={11} font="gold_font" max={88}>
                {name}
              </Text>
            </div>
            <div className="gd-chest__count">
              <Text view={view} px={16} max={88}>
                {`x${number(chest.opened)}`}
              </Text>
            </div>
            <div className="gd-chest__paid">
              {paid.length ? (
                paid.map(([[key, sheet, sprite, height], value]) => (
                  <div key={key}>
                    <Text view={view} px={9}>
                      {number(value)}
                    </Text>
                    <Sprite
                      view={view}
                      sheet={sheet}
                      name={sprite}
                      height={height}
                    />
                  </div>
                ))
              ) : (
                <Text view={view} px={9} max={150}>
                  {t(
                    chest.opened
                      ? "widget_geometry_dash_nothing_paid"
                      : "widget_geometry_dash_none_opened"
                  )}
                </Text>
              )}
            </div>
          </div>
        );
      })}
    </div>
  );
}

function Quests({
  rewards,
  view,
}: Readonly<{ rewards: Rewards; view: GeometryDashView }>) {
  const { t, number } = view.text;
  const upcoming = [...rewards.upcoming].sort(
    (a, b) => a.position - b.position
  );
  return (
    <div className="gd-quests">
      {QUEST_SLOTS.map((position) => {
        const quest = rewards.active.find((q) => q.position === position);
        if (!quest) {
          return (
            <div key={position} className="gd-quest">
              <Sprite
                view={view}
                sheet="rewards_sheet"
                name="time"
                height={24}
                style={{
                  position: "absolute",
                  left: 10,
                  top: 15,
                  opacity: 0.6,
                }}
              />
              <div className="gd-quest__title" style={{ top: 19 }}>
                <Text view={view} px={12} font="gold_font" max={180}>
                  {t("widget_geometry_dash_no_quest")}
                </Text>
              </div>
            </div>
          );
        }
        const sprite = KIND_SPRITE[quest.kind] ?? "star";
        const size = spriteSize(view, "atlas", sprite, 24);
        const done = Math.min(quest.progress, quest.goal);
        const fraction = quest.goal ? done / quest.goal : 0;
        const title = t(
          `widget_geometry_dash_collect_${KIND_SPRITE[quest.kind] ? quest.kind : "stars"}`,
          { value: number(quest.goal) }
        );
        return (
          <div key={position} className="gd-quest">
            <Sprite
              view={view}
              name={sprite}
              height={24}
              style={{
                position: "absolute",
                left: round(22 - size.width / 2),
                top: 15,
              }}
            />
            <div className="gd-quest__title" style={{ top: 8 }}>
              <Text view={view} px={12} font="gold_font" max={186}>
                {title}
              </Text>
            </div>
            <div className="gd-quest__bar">
              <Bar
                view={view}
                width={186}
                fraction={fraction}
                color={fraction >= 1 ? "#00ff00" : "#00c8ff"}
                text={`${number(done)}/${number(quest.goal)}`}
                px={10}
                label={title}
              />
            </div>
            <div
              className="gd-quest__reward"
              role="img"
              aria-label={`${t("widget_geometry_dash_diamonds")} ${number(quest.reward)}`}
            >
              <Text view={view} px={15}>
                {number(quest.reward)}
              </Text>
              <Sprite
                view={view}
                sheet="rewards_sheet"
                name="bigDiamond"
                height={22}
              />
            </div>
          </div>
        );
      })}
      <div className="gd-quests__foot">
        <div>
          <Text view={view} px={10} font="gold_font">
            {t("widget_geometry_dash_up_next")}
          </Text>
          <div>
            {upcoming.length ? (
              upcoming.map((quest) => (
                <div key={quest.position} className="gd-quests__next">
                  <Text view={view} px={9}>
                    {number(quest.goal)}
                  </Text>
                  <Sprite
                    view={view}
                    name={KIND_SPRITE[quest.kind] ?? "star"}
                    height={11}
                  />
                  <span style={{ width: 4 }} />
                  <Text view={view} px={9}>
                    {number(quest.reward)}
                  </Text>
                  <Sprite view={view} name="diamond" height={9} />
                </div>
              ))
            ) : (
              <Text view={view} px={9} max={140}>
                {t("widget_geometry_dash_nothing_queued")}
              </Text>
            )}
          </div>
        </div>
        <div>
          <Text view={view} px={10} font="gold_font" max={140}>
            {t("widget_geometry_dash_claimed", { count: rewards.claimed })}
          </Text>
          <div>
            <Text view={view} px={12}>
              {number(rewards.claimedDiamonds)}
            </Text>
            <Sprite view={view} name="diamond" height={12} />
          </div>
        </div>
      </div>
    </div>
  );
}

function Card({
  rewards,
  view,
}: Readonly<{ rewards: Rewards; view: GeometryDashView }>) {
  const [tab, setTab] = useState<"chests" | "quests">("chests");
  const { t } = view.text;
  return (
    <Stage
      view={view}
      width={378}
      height={316}
      background={<Backdrop view={view} image="bg" color="rgb(0, 73, 184)" />}
    >
      <div
        className="gd-rewards"
        style={{ backgroundImage: `url(${view.art.src("rewards_panel")})` }}
      >
        <div className="gd-rewards__tabs">
          {(["chests", "quests"] as const).map((key) => (
            <Button
              key={key}
              label={t(`widget_geometry_dash_${key}`)}
              pressed={tab === key}
              onClick={() => setTab(key)}
              style={{
                borderImage: `url(${view.art.src(tab === key ? "rewards_btn01" : "rewards_btn04")}) 20 fill / 9px stretch`,
              }}
            >
              <Text view={view} px={14} max={84}>
                {t(`widget_geometry_dash_${key}`)}
              </Text>
            </Button>
          ))}
        </div>
        {tab === "chests" ? (
          <Chests chests={rewards.chests} view={view} />
        ) : (
          <Quests rewards={rewards} view={view} />
        )}
      </div>
    </Stage>
  );
}

export const GeometryDashRewardsWidget = geometryDashWidget<Rewards>({
  type: "g_gd_rewards",
  needsNames: true,
  hasControls: true,
  read: (data) => {
    const saved = records(data.chests);
    const chests = GROUPS.map(([group, sprite]) => {
      const own = saved.filter((chest) => {
        const name = textOf(chest.group);
        return group === "other"
          ? !GROUPS.some(([known]) => known === name)
          : name === group;
      });
      const sum = (key: string) =>
        own.reduce((total, chest) => total + count(chest[key]), 0);
      return {
        group,
        sprite,
        opened: sum("opened"),
        paid: PAID.map(([key]) => sum(key)),
      };
    });
    return {
      chests,
      active: readQuests(data.active),
      upcoming: readQuests(data.upcoming),
      claimed: count(data.claimed),
      claimedDiamonds: count(data.claimedDiamonds),
      demonKeys: count(data.demonKeys),
      goldKeys: count(data.goldKeys),
    };
  },
  summary: (rewards, { t, number }) =>
    t("widget_geometry_dash_rewards_summary", {
      chests: number(
        rewards.chests.reduce((sum, chest) => sum + chest.opened, 0)
      ),
      quests: number(rewards.claimed),
      demonKeys: number(rewards.demonKeys),
      goldKeys: number(rewards.goldKeys),
    }),
  render: (rewards, view) => <Card rewards={rewards} view={view} />,
});
