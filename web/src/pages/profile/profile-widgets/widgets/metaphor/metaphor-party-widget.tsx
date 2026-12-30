import type { CSSProperties } from "react";
import cn from "classnames";
import { mapRecords } from "../slot-game/raw-read";
import {
  MEMBERS,
  readArchetype,
  readGear,
  readStats,
  readText,
  readVitals,
  STAT_SHORT,
} from "./metaphor-data";
import {
  Boil,
  Digits,
  EmptyPlate,
  FitSprite,
  Grain,
  hostProps,
  Sprite,
  spriteSize,
} from "./metaphor-parts";
import { RankValue, TipCard } from "./metaphor-tips";
import { gameName, pick, share, type MetaphorView } from "./metaphor-view";
import { WIDE_WIDTH, MID_WIDTH } from "./metaphor-view";
import { metaphorWidget } from "./metaphor-widget";

const readParty = (data: Record<string, unknown>) => ({
  name: readText(data, "name"),
  navigator: data.navigator === true,
  members: mapRecords(data.members, (item) => {
    const member = MEMBERS[readText(item, "member")];
    return member
      ? {
          ...member,
          ...readVitals(item),
          stats: readStats(item.stats),
          archetype: readArchetype(item.archetype),
          gear: readGear(item.equipment),
        }
      : null;
  }).slice(0, 4),
});

type Party = ReturnType<typeof readParty>;
type Member = Party["members"][number];

export const gearIcon = (view: MetaphorView, name: string, slot: number) => {
  if (slot) return ["", "clothes", "glove", "ring"][slot];
  const type = view.data.weapons[name];
  return type && view.data.sprites[`i:${type}`] ? type : "ssword";
};

const FIGURES: Record<number, [top: number, left: number]> = {
  1: [106, 0],
  2: [55, 44],
  3: [20, 18],
  4: [-132.6, 7],
  5: [72, 0],
  6: [84, 2],
  8: [20, 1],
};
const FIGURE_SPOTS: Record<string, number[][]> = {
  v42: [[400], [312, 448], [286, 365, 466], [288, 371, 455, 521]],
  v32: [[470], [418, 540], [378, 458, 548], [362, 432, 498, 548]],
};
const TAG_SPOTS = [[420], [336, 470], [312, 406, 506], [300, 392, 484, 592]];
const SHRINK = 0.92;

function Figures({
  view,
  members,
}: Readonly<{ view: MetaphorView; members: Member[] }>) {
  const small = view.variant === "v32";
  const scale = small ? SHRINK : 1;
  const count = members.length;
  const spots = FIGURE_SPOTS[small ? "v32" : "v42"][count - 1] ?? [];
  let tags = TAG_SPOTS[count - 1] ?? [];
  if (small) {
    tags = count === 4 ? [362, 434, 506, 588] : spots.map((x) => x + 20);
  }
  return (
    <div className="mf-fs0">
      <div className="mf-fi0">
        {members.map((member, i) => {
          const place = FIGURES[member.id];
          const size = spriteSize(view, `pc:${member.id}`);
          if (!place || !size) return null;
          const top = small ? 348 - (348 - place[0]) * scale : place[0];
          return (
            <span
              key={member.id}
              className={cn("mf-f0", `mf-q${i}`, `mf-c${member.id}`)}
              style={
                {
                  "--mf-i": i,
                  left: spots[i] - place[1] * scale,
                  top,
                } as CSSProperties
              }
            >
              <Sprite
                view={view}
                id={`pc:${member.id}`}
                h={(size.h / 2) * scale}
              />
            </span>
          );
        })}
      </div>
      <span className="mf-sh0" />
      <span className="mf-fl0">
        {[0, 1, 2].map((i) => (
          <FitSprite key={i} view={view} id="pl:fl" w={440} h={1000} />
        ))}
      </span>
      <div className="mf-fi0">
        {members.map((member, i) => (
          <span
            key={member.id}
            className="mf-t0"
            style={{ "--mf-i": i, left: tags[i] } as CSSProperties}
          >
            <u />
            <Sprite view={view} id="pl:fp" h={40} className="mf-fp0" />
            <FitSprite
              view={view}
              id={i > 2 ? "w:back" : "w:front"}
              w={54}
              h={13}
            />
          </span>
        ))}
      </div>
      <span className="mf-mb0">
        <Sprite view={view} id="w:member" h={23} />
      </span>
    </div>
  );
}

const memberName = (view: MetaphorView, party: Party, member: Member) =>
  member.id === 1 && party.name ? party.name : gameName(view, member.name);

const plateRole = (index: number) => (index ? "w:pty" : "w:leader");

function PlateBase({
  view,
  role,
}: Readonly<{ view: MetaphorView; role: string }>) {
  return (
    <>
      <span className="mf-bg0">
        <Sprite view={view} id="pl:bg" h={43} />
      </span>
      <span className="mf-br0">
        <Boil view={view} keys={["cu:1", "cu:2", "cu:3", "cu:4"]} h={64} />
      </span>
      <Sprite view={view} id="pl:fg" h={43} className="mf-fg0" />
      <span className="mf-ro0">
        <FitSprite view={view} id={role} w={42} h={12} />
      </span>
    </>
  );
}

function Gauge({
  view,
  label,
  value,
  max,
  set,
  tone,
}: Readonly<{
  view: MetaphorView;
  label: string;
  value: number;
  max: number;
  set: string;
  tone: string;
}>) {
  return (
    <span
      className={cn("mf-h0", tone)}
      role="img"
      aria-label={`${label} ${value}/${max}`}
    >
      <Digits view={view} value={value} set={set} h={10} />
      <u>
        <i style={{ width: share(value, max) }} />
      </u>
    </span>
  );
}

function MemberTip({
  view,
  member,
  name,
}: Readonly<{ view: MetaphorView; member: Member; name: string }>) {
  const { archetype } = member;
  return (
    <TipCard
      view={view}
      kind="mf-km"
      title={name}
      value={
        <>
          <Sprite view={view} id="l:lv" h={11} />
          <Digits view={view} value={member.level} set="rn" h={20} />
        </>
      }
      art={archetype && <Sprite view={view} id={`a:${archetype.id}`} h={150} />}
    >
      {archetype && (
        <>
          <span className="mf-k6n">
            <Sprite view={view} id={`a:${archetype.id}`} h={24} />
            <b>{pick(view, view.data.archetypes[archetype.id])}</b>
            <RankValue view={view} rank={archetype.rank} />
          </span>
          <span className="mf-p">
            {pick(view, view.data.archetypeHelp[archetype.id])}
          </span>
        </>
      )}
      {member.stats && (
        <span className="mf-k6t">
          {member.stats.map((value, i) => (
            <span key={STAT_SHORT[i]}>
              <i>{STAT_SHORT[i]}</i>
              <b>{value}</b>
            </span>
          ))}
        </span>
      )}
      <span className="mf-k6l">
        {member.gear.map(
          (item, slot) =>
            item && (
              <span key={slot}>
                <Sprite
                  view={view}
                  id={`i:${gearIcon(view, item, slot)}`}
                  h={17}
                />
                <b>{gameName(view, item)}</b>
              </span>
            )
        )}
      </span>
    </TipCard>
  );
}

function partyCard(party: Party, view: MetaphorView) {
  const { members } = party;
  const lone = members.length < 2;
  const width = { v42: 708, v32: 528, v22: 348 }[view.variant] ?? 708;
  return (
    <div
      className={cn("mf-tl mf-party mf-bgp", `mf-${view.variant}`, {
        "mf-e0 mf-lone": lone,
      })}
    >
      <Grain />
      <div
        className="mf-stage"
        style={
          {
            left: (view.box.w - width) / 2,
            width,
            "--mf-over": `${Math.max(0, (view.box.w - width) / 2)}px`,
          } as CSSProperties
        }
      >
        <span className="mf-pw">
          <FitSprite view={view} id="w:party" w={560} h={62} />
        </span>
        <i className="mf-ln0" />
        <Figures view={view} members={members} />
        <div className="mf-ls0">
          {members.map((member, i) => {
            const name = memberName(view, party, member);
            return (
              <div
                key={member.id}
                className={cn("mf-r0 mf-host", `mf-q${i}`, {
                  "mf-d": !i,
                  "mf-bk": i > 2,
                })}
                style={{ "--mf-i": i } as CSSProperties}
                {...hostProps(view, name)}
              >
                <Sprite view={view} id="pl:tri" h={38} className="mf-tr0" />
                <PlateBase view={view} role={plateRole(i)} />
                <b className="mf-n0" data-mw={member.level > 99 ? 130 : 150}>
                  {name}
                </b>
                <Gauge
                  view={view}
                  label="HP"
                  value={member.hp}
                  max={member.maxHp}
                  set="gh"
                  tone="mf-hp"
                />
                <Gauge
                  view={view}
                  label="MP"
                  value={member.mp}
                  max={member.maxMp}
                  set="gm"
                  tone="mf-mp"
                />
                <span
                  className="mf-lv0"
                  role="img"
                  aria-label={`Lv ${member.level}`}
                >
                  <Sprite view={view} id="l:lv" h={7.5} />
                  <Digits
                    view={view}
                    value={String(member.level).padStart(2, "0")}
                    set="rn"
                    h={14}
                  />
                </span>
                {member.archetype && (
                  <span className="mf-em0">
                    <Sprite
                      view={view}
                      id={`a:${member.archetype.id}`}
                      h={36}
                    />
                  </span>
                )}
                <MemberTip view={view} member={member} name={name} />
              </div>
            );
          })}
          {party.navigator && (
            <div
              className="mf-r0 mf-nv"
              style={{ "--mf-i": members.length } as CSSProperties}
            >
              <PlateBase view={view} role="w:guide" />
              <b className="mf-n0" data-mw={205}>
                {gameName(view, "Gallica")}
              </b>
            </div>
          )}
        </div>
        {lone && (
          <EmptyPlate
            view={view}
            text={view.t("widget_metaphor_no_party")}
            width={190}
          />
        )}
      </div>
    </div>
  );
}

export const MetaphorPartyWidget = metaphorWidget({
  type: "g_metaphor_party",
  variant: (size, width) => {
    if (size.w === 4 && width >= WIDE_WIDTH)
      return { name: "v42", w: 708, h: 348 };
    if (width >= MID_WIDTH) return { name: "v32", w: 528, h: 348 };
    return { name: "v22", w: 348, h: 348 };
  },
  read: readParty,
  summary: (party, view) =>
    party.members
      .map((member) => `${memberName(view, party, member)} Lv ${member.level}`)
      .join(", "),
  render: partyCard,
  hasControls: true,
});
