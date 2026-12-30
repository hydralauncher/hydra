import type { CSSProperties } from "react";
import cn from "classnames";
import { mapRecords } from "../slot-game/raw-read";
import { amount, readText } from "./metaphor-data";
import {
  Boil,
  EmptyPlate,
  FitSprite,
  Grain,
  hostProps,
  HoverBrush,
  Sprite,
  Word,
} from "./metaphor-parts";
import { RankValue, TipCard } from "./metaphor-tips";
import { gameName, pick, type MetaphorView } from "./metaphor-view";
import { WIDE_WIDTH, MID_WIDTH } from "./metaphor-view";
import { metaphorWidget } from "./metaphor-widget";

const MAX_RANK = 8;
const FOLLOWERS = 14;

const readFollowers = (data: Record<string, unknown>) =>
  mapRecords(data.followers, (item) => {
    const name = readText(item, "name");
    const rank = Math.min(MAX_RANK, amount(item, "rank"));
    return name && rank
      ? { name, rank, archetype: readText(item, "archetype") }
      : null;
  });

type Saved = ReturnType<typeof readFollowers>;

interface Follower {
  id: number;
  name: string;
  bust: string;
  arch: number;
  archName: string;
  rank: number;
}

function bondsOf(view: MetaphorView, saved: Saved): Follower[] {
  const met = new Map(saved.map((follower) => [follower.name, follower]));
  return view.data.followers
    .flatMap((follower) => {
      const own = met.get(follower.name);
      if (!own) return [];
      const archName = own.archetype || follower.archName;
      const arch = Object.entries(view.data.archetypes).find(
        ([, name]) => name[0] === archName
      );
      return [
        {
          ...follower,
          rank: own.rank,
          archName,
          arch: arch ? Number(arch[0]) : follower.arch,
        },
      ];
    })
    .sort((a, b) => b.rank - a.rank || a.id - b.id);
}

function Octagon({
  view,
  rank,
  size,
}: Readonly<{ view: MetaphorView; rank: number; size: number }>) {
  const center = size / 2;
  const radius = center * 0.92;
  const point = (turn: number) => {
    const angle = ((-112.5 + turn * 45) * Math.PI) / 180;
    return `${(center + Math.cos(angle) * radius).toFixed(1)},${(center + Math.sin(angle) * radius).toFixed(1)}`;
  };
  return (
    <span className="mf-oc" style={{ width: size, height: size }}>
      <Sprite view={view} id="octb" h={size * 0.94} className="mf-ob" />
      <svg
        width={size}
        height={size}
        viewBox={`0 0 ${size} ${size}`}
        aria-hidden="true"
      >
        {Array.from({ length: rank }, (_, i) => (
          <polygon
            key={i}
            points={`${center},${center} ${point(i)} ${point(i + 1)}`}
          />
        ))}
      </svg>
      <Sprite view={view} id="oct" h={size} />
    </span>
  );
}

const archetypeName = (view: MetaphorView, follower: Follower) =>
  pick(view, view.data.archetypes[follower.arch]) || follower.archName;

function FollowerTip({
  view,
  follower,
  hero,
}: Readonly<{ view: MetaphorView; follower: Follower; hero: string }>) {
  const bonds = view.data.bonds[follower.id] ?? [];
  const next = bonds.find(([rank]) => rank > follower.rank);
  const shown = next ?? bonds[bonds.length - 1];
  const ability = view.t(
    next ? "widget_metaphor_next_ability" : "widget_metaphor_final_ability"
  );
  const rankNote = next
    ? ` · ${view.t("widget_metaphor_rank")} ${shown[0]}`
    : "";
  return (
    <TipCard
      view={view}
      kind="mf-kf"
      title={gameName(view, follower.name)}
      value={<RankValue view={view} rank={follower.rank} />}
      art={<Sprite view={view} id={`b:${follower.bust}`} h={176} />}
    >
      <span className="mf-k6f">
        <span className="mf-k6n">
          <Sprite view={view} id={`a:${follower.arch}`} h={24} />
          <b>{archetypeName(view, follower)}</b>
        </span>
        <span className="mf-p">
          {pick(view, view.data.followerHelp[follower.id]).replace("{h}", hero)}
        </span>
      </span>
      {shown && (
        <span className="mf-k6x">
          <Octagon view={view} rank={shown[0]} size={38} />
          <span>
            <i>
              {ability}
              {rankNote}
            </i>
            <b>{pick(view, shown[1])}</b>
            <span className="mf-p">{pick(view, shown[2])}</span>
          </span>
        </span>
      )}
    </TipCard>
  );
}

const Backdrop = ({ view, h }: Readonly<{ view: MetaphorView; h: number }>) => (
  <>
    <Grain />
    <i className="mf-fdiag" />
    <i className="mf-fline" />
    <span className="mf-fw">
      <Word view={view} word="follower" h={h} />
    </span>
  </>
);

function emptyCard(view: MetaphorView, width: number) {
  return (
    <div className={cn("mf-tl mf-fol mf-bgd mf-e0", `mf-${view.variant}`)}>
      <Backdrop view={view} h={62} />
      <div
        className="mf-stage"
        style={{ left: (view.box.w - width) / 2, width }}
      >
        {[0, 1, 2, 3, 4, 5].map((i) => (
          <div
            key={i}
            className="mf-fr"
            style={
              {
                left: 206 + (5 - i) * 10,
                top: 10 + i * 29,
                width: 262,
                height: 25,
                "--mf-i": i,
              } as CSSProperties
            }
          >
            <span className="mf-fb" />
            <span className="mf-fn">
              <b className="mf-edash" />
            </span>
            <Octagon view={view} rank={0} size={24} />
          </div>
        ))}
        <div className="mf-eoc">
          <Octagon view={view} rank={0} size={104} />
          <span>
            <Sprite view={view} id="unk" h={40} />
          </span>
        </div>
        <EmptyPlate
          view={view}
          text={view.t("widget_metaphor_no_followers")}
          width={view.variant === "v22" ? 192 : 250}
        />
      </div>
    </div>
  );
}

function layoutOf(variant: string, count: number) {
  const lanes = count > 6 ? 2 : 1;
  const per = Math.ceil(count / lanes) || 1;
  if (variant === "v32") {
    return {
      per,
      lanes,
      height: Math.min(36, 176 / per),
      slant: lanes === 2 ? 5 : 10,
      width: lanes === 2 ? 138 : 262,
      x: 206,
      step: 150,
    };
  }
  const wide = variant === "v42";
  let width = lanes > 1 ? 152 : 270;
  if (wide) width = lanes > 1 ? 186 : 336;
  let tall = 176;
  if (wide) tall = lanes > 1 ? 232 : 220;
  let slant = wide ? 12 : 8;
  if (lanes > 1) slant = 2;
  return {
    per,
    lanes,
    height: Math.min(36, tall / per),
    slant,
    width,
    x: wide ? 302 : 8,
    step: wide ? 202 : 166,
  };
}

function followersCard(saved: Saved, view: MetaphorView) {
  const width = { v22: 348, v32: 528, v42: 708 }[view.variant] ?? 528;
  const met = bondsOf(view, saved);
  if (!met.length) return emptyCard(view, width);
  const [top, ...rest] = met;
  const sum = met.reduce((total, follower) => total + follower.rank, 0);
  const layout = layoutOf(view.variant, rest.length);
  const hero = view.t("widget_metaphor_hero");
  return (
    <div
      className={cn("mf-tl mf-fol mf-bgd", `mf-${view.variant}`, {
        "mf-two": layout.lanes === 2 && view.variant !== "v42",
      })}
    >
      <Backdrop
        view={view}
        h={view.variant === "v22" ? 42 : view.variant === "v42" ? 52 : 62}
      />
      <div
        className="mf-stage"
        style={{ left: (view.box.w - width) / 2, width }}
      >
        {rest.map((follower, i) => {
          const lane = layout.lanes === 2 ? Math.floor(i / layout.per) : 0;
          const row = i - lane * layout.per;
          const height = +(layout.height - 4).toFixed(0);
          return (
            <div
              key={follower.id}
              className="mf-fr mf-host"
              style={
                {
                  left:
                    layout.x +
                    lane * layout.step +
                    (layout.per - 1 - row) * layout.slant,
                  top: 10 + row * layout.height,
                  width: layout.width,
                  height,
                  "--mf-i": i,
                } as CSSProperties
              }
              {...hostProps(view, gameName(view, follower.name))}
            >
              <HoverBrush view={view} />
              <span className="mf-fb">
                <Sprite
                  view={view}
                  id={`b:${follower.bust}`}
                  h={Math.round(layout.height * 2.2)}
                />
              </span>
              <span className="mf-fn">
                <b data-fw>{gameName(view, follower.name)}</b>
                <i>{archetypeName(view, follower)}</i>
              </span>
              <Octagon
                view={view}
                rank={follower.rank}
                size={Math.round(Math.min(32, layout.height - 6))}
              />
              <FollowerTip view={view} follower={follower} hero={hero} />
            </div>
          );
        })}
        <div
          className="mf-fsel mf-host"
          {...hostProps(view, gameName(view, top.name))}
        >
          <Boil view={view} h={120} className="mf-fsm" />
          <span className="mf-fsb">
            <Sprite view={view} id={`b:${top.bust}`} h={150} />
          </span>
          <span className="mf-fsn">
            <b data-fw>{gameName(view, top.name)}</b>
            <i>{archetypeName(view, top)}</i>
          </span>
          <span className="mf-fso">
            <Octagon view={view} rank={top.rank} size={70} />
            <span className="mf-fsr">
              <u>
                <FitSprite view={view} id="l:rank" w={36} h={8} />
              </u>
              <Sprite view={view} id={`gr:${top.rank}`} h={26} />
            </span>
          </span>
          <FollowerTip view={view} follower={top} hero={hero} />
        </div>
      </div>
      <span className="mf-lb">
        {met.length}/{FOLLOWERS} · {view.t("widget_metaphor_bonds")} {sum}/
        {FOLLOWERS * MAX_RANK}
      </span>
    </div>
  );
}

export const MetaphorFollowersWidget = metaphorWidget({
  type: "g_metaphor_followers",
  variant: (size, width) => {
    if (size.w === 4 && width >= WIDE_WIDTH)
      return { name: "v42", w: 708, h: 348 };
    if (size.w >= 3 && width >= MID_WIDTH)
      return { name: "v32", w: 528, h: 348 };
    return { name: "v22", w: 348, h: 348 };
  },
  read: readFollowers,
  summary: (saved, view) =>
    saved.length
      ? saved
          .map(
            (follower) => `${gameName(view, follower.name)} ${follower.rank}`
          )
          .join(", ")
      : view.t("widget_metaphor_no_followers"),
  render: followersCard,
  hasControls: true,
});
