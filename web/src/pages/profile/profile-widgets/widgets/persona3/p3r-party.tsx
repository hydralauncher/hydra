import type { CSSProperties } from "react";
import cn from "classnames";
import { mapRecords, readNum } from "../slot-game/raw-read";
import {
  arcanaIndex,
  arcanaName,
  heroName,
  memberId,
  memberName,
  readText,
} from "./p3r-data";
import { readPersona, type Persona } from "./p3r-fighters";
import { Dg, Fit, gameName, Shards, Sp, Tip, useP3R } from "./p3r-kit";
import { Affinities, StatRow, Weaknesses } from "./p3r-persona-parts";
import { Portrait } from "./portrait";
import { Tile } from "./p3r-tile";
import type { P3RCardProps } from "./p3r-widget";

const COLORS = [
  "#1b6fd0",
  "#c22fb4",
  "#2a36d6",
  "#7f8aa2",
  "#d01436",
  "#0f9a6c",
  "#c79a00",
  "#8f8a6a",
  "#ef7412",
  "#a5142f",
  "#6b5a78",
  "#c9ae1f",
];
const ROLES = new Set(["leader", "party", "navi", "reserve"]);
const SHOWN = 5;

interface Fighter {
  id: number;
  member: string;
  name: string;
  role: string;
  level: number;
  hp: number | null;
  sp: number;
  persona: Persona | null;
  weapon: string;
}

function Vitals({ fighter, h }: { fighter: Fighter; h: number }) {
  if (fighter.hp === null) return null;
  return (
    <>
      <span className="q-hp">
        <Sp id="lb:hp" h={h * 0.55} />
        <Dg value={fighter.hp} set="wn" h={h} />
        <u />
      </span>
      <span className="q-sp">
        <Sp id="lb:sp" h={h * 0.55} />
        <Dg value={fighter.sp} set="wn" h={h} />
        <u />
      </span>
    </>
  );
}

function MemberTip({ fighter, solo }: { fighter: Fighter; solo?: boolean }) {
  const view = useP3R();
  const persona = fighter.persona;
  if (!persona) return null;
  const marks = view.text.personas.affinities[persona.name];
  const weaponIcon = fighter.id === 12 ? 7 : fighter.id;
  return (
    <Tip bare>
      <div
        className="mt5"
        style={{ "--c": COLORS[fighter.id - 1] } as CSSProperties}
      >
        <Shards count={6} seed={fighter.id} />
        <div className="mth">
          <span className="mtq">
            <span className="mta">{arcanaName(view, persona.arcana)}</span>
            <b className="mtn">{gameName(view, persona.name)}</b>
          </span>
          <span className="mtl">
            <em>{view.t("widget_p3r_level_short")}</em>
            <Dg value={persona.level} set="pn" h={17} />
          </span>
        </div>
        <div className="mto">
          <i />
          <b>{fighter.name}</b>
        </div>
        {!solo && marks && <Affinities marks={marks} h={24} />}
        <div className="mtg">
          <div className="mts">
            {persona.skills.map((skill) => {
              const icon = view.text.personas.skillIcons[skill.name];
              return (
                <span key={skill.id}>
                  {icon && <Sp id={`sk:${icon}`} h={13} />}
                  <b>{gameName(view, skill.name)}</b>
                </span>
              );
            })}
          </div>
          <div className="mtr">
            <StatRow stats={persona.stats} h={12} />
            <span className="k4c">
              <Sp id={`tc:${arcanaIndex(view, persona.arcana)}`} h={92} />
            </span>
          </div>
        </div>
        {fighter.weapon && fighter.role !== "navi" && (
          <div className="mtw">
            <Sp id={`wi:${weaponIcon}`} h={16} />
            <b>{gameName(view, fighter.weapon)}</b>
          </div>
        )}
      </div>
    </Tip>
  );
}

function Solo({
  fighter,
  wide,
}: Readonly<{ fighter: Fighter; wide: boolean }>) {
  const view = useP3R();
  const persona = fighter.persona;
  const marks = persona
    ? view.text.personas.affinities[persona.name]
    : undefined;
  return (
    <>
      <Shards count={6} seed={3} />
      <i className="pgs" />
      <div className="spt">
        <Portrait
          member={fighter.id}
          x={wide ? 372 : 232}
          eyeY={104}
          height={170}
          ghost={52}
          order={0}
        />
      </div>
      <span className="stg">
        <Sp id="tg:leader" h={26} />
      </span>
      <div className="ssl">
        <i />
        <div className="s1">
          <Fit as="b" max={120}>
            {fighter.name}
          </Fit>
          <span className="slv">
            <em>{view.t("widget_p3r_level_short")}</em>
            <Dg value={fighter.level} set="wn" h={20} />
          </span>
          <Vitals fighter={fighter} h={18} />
        </div>
        <div className="s2">
          {persona ? (
            <>
              <Fit as="b" max={150}>
                {arcanaName(view, persona.arcana)}
              </Fit>
              <Fit max={150}>{gameName(view, persona.name)}</Fit>
              <span className="s2l">
                <em>{view.t("widget_p3r_level_short")}</em>
                <Dg value={persona.level} set="pn" h={17} />
              </span>
            </>
          ) : (
            <Fit max={310}>{view.t("widget_p3r_empty_stock")}</Fit>
          )}
        </div>
        {marks && (
          <div className="saf">
            <Affinities marks={marks} h={28} />
          </div>
        )}
      </div>
    </>
  );
}

function rowMetrics(count: number, wide: boolean) {
  const top = wide ? 50 : 30;
  const row = (348 - top) / count;
  let zoom = 1;
  if (count < 3) zoom = wide ? 1.3 : 1.24;
  else if (count === 3) zoom = wide ? 1.12 : 1.08;
  const factor = [1.06, 1.06, 1.06, 1.24, 1.34, 1.42][count] ?? 1.42;
  let width = count === 2 ? 240 : 214;
  let centre = count > 2 ? 92 : 104;
  if (wide) {
    width = count > 3 ? 330 : 316;
    centre = count > 2 ? 132 : 140;
  }
  return { top, row, zoom, width, centre, height: row * factor };
}

export function PartyCard({ data, size, aigis }: Readonly<P3RCardProps>) {
  const view = useP3R();
  const hero = heroName(view, data.name, aigis);
  const wide = size.w === 3;
  const members = mapRecords<Fighter>(data.members, (item) => {
    const member = readText(item, "member");
    const id = memberId(member);
    const role = readText(item, "role");
    if (!id) return null;
    return {
      id,
      member,
      name: memberName(view, member, hero),
      role: ROLES.has(role) ? role : "party",
      level: readNum(item, "level"),
      hp: typeof item.hp === "number" ? item.hp : null,
      sp: readNum(item, "sp"),
      persona: readPersona(item.persona),
      weapon: readText(item, "weapon"),
    };
  }).slice(0, SHOWN);
  const count = members.length;
  const bg = (
    <>
      <i className="pbg" />
      <i className="wtr" />
    </>
  );
  const summary = members
    .map((fighter) => `${fighter.name} ${fighter.level}`)
    .join(", ");

  if (count === 0) {
    return (
      <Tile
        size={size}
        name="party"
        className="party3"
        summary={view.t("widget_p3r_empty_party")}
        bg={bg}
      >
        <div className="epl">
          <Fit as="b" max={300}>
            {view.t("widget_p3r_empty_party")}
          </Fit>
        </div>
      </Tile>
    );
  }

  if (count === 1) {
    const [fighter] = members;
    return (
      <Tile
        size={size}
        name="party"
        className="party3 solo"
        style={{ "--c": COLORS[fighter.id - 1] } as CSSProperties}
        summary={summary}
        tabIndex={0}
        tip={fighter.persona ? <MemberTip fighter={fighter} solo /> : undefined}
        bg={bg}
      >
        <Solo fighter={fighter} wide={wide} />
      </Tile>
    );
  }

  const metrics = rowMetrics(count, wide);
  return (
    <Tile
      size={size}
      name="party"
      className={cn("party3", `n${count}`)}
      summary={summary}
      interactive
      bg={bg}
    >
      <Shards count={wide ? 8 : 5} seed={3} />
      {members.map((fighter, index) => {
        const persona = fighter.persona;
        const marks = persona
          ? view.text.personas.affinities[persona.name]
          : undefined;
        const ppn = persona && (
          <Fit className="ppn" max={wide ? 108 : 96}>
            {gameName(view, persona.name)}
          </Fit>
        );
        return (
          <div
            key={fighter.member}
            className={cn("pr3 p3r-host", `r-${fighter.role}`)}
            tabIndex={0}
            style={
              {
                top: metrics.top + index * metrics.row,
                height: metrics.row,
                zIndex: index + 1,
                "--i": index,
                "--w": `${metrics.width}px`,
                "--c": COLORS[fighter.id - 1],
              } as CSSProperties
            }
          >
            <i className="pbk3" />
            <div className="pwi">
              <div>
                <Portrait
                  member={fighter.id}
                  x={metrics.centre}
                  eyeY={(metrics.row - 3) * 0.46 - metrics.centre * 0.0875}
                  height={metrics.height}
                  ghost={count > 3 ? 34 : 46}
                  order={index}
                />
              </div>
            </div>
            <i className="ppl" />
            <div
              className="pin"
              style={{ "--z": metrics.zoom } as CSSProperties}
            >
              <div className="l1">
                <Fit as="b" max={wide ? 118 : 108} tight>
                  {fighter.name}
                </Fit>
                <i />
                <span className="plv">
                  <Sp id="lb:lv" h={9} />
                  <Dg value={fighter.level} set="wn" h={17} />
                </span>
                {wide && ppn}
              </div>
              <div className="l2">
                <Sp id={`tg:${fighter.role}`} h={15} />
                {fighter.hp === null && !wide ? (
                  ppn
                ) : (
                  <Vitals fighter={fighter} h={16} />
                )}
                {wide && marks && <Weaknesses marks={marks} h={17} />}
              </div>
              {!wide && count < 5 && persona && (
                <div className="l3">
                  {fighter.hp !== null && ppn}
                  {marks && <Weaknesses marks={marks} h={17} />}
                </div>
              )}
              {count < 4 && persona && (
                <div className="l4">
                  <StatRow stats={persona.stats} h={wide ? 10 : 9} />
                </div>
              )}
            </div>
            <MemberTip fighter={fighter} />
          </div>
        );
      })}
    </Tile>
  );
}
