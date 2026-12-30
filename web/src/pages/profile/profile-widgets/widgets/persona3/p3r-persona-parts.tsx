import { type CSSProperties } from "react";
import { arcanaKey } from "./p3r-data";
import type { Persona } from "./p3r-fighters";
import { Dg, Fit, gameName, pick, Sp, Tip, TipHead, useP3R } from "./p3r-kit";

const AFFINITY_MARKS: Readonly<Record<string, string>> = {
  w: "w",
  r: "r",
  n: "n",
  p: "p",
  d: "d",
  "-": "o",
};

export function Affinities({ marks, h }: { marks: string; h: number }) {
  return (
    <div className="afr">
      {Array.from(marks, (mark, index) => {
        let size = h * 0.72;
        if (mark === "-") size = 5;
        else if (mark === "w") size = h * 0.9;
        return (
          <span
            key={index}
            className={`af-${mark === "-" ? "o" : mark}${index === 3 ? " gp" : ""}`}
          >
            <Sp id={`el:${index}`} h={h} />
            <em>
              <Sp id={`am:${AFFINITY_MARKS[mark] ?? "o"}`} h={size} />
            </em>
          </span>
        );
      })}
    </div>
  );
}

export function Weaknesses({ marks, h }: { marks: string; h: number }) {
  const weak = Array.from(marks).flatMap((mark, index) =>
    mark === "w" ? [index] : []
  );
  if (!weak.length) return null;
  return (
    <span className="wki">
      <Sp id="aw:w" h={h * 0.62} />
      {weak.map((index) => (
        <Sp key={index} id={`el:${index}`} h={h} />
      ))}
    </span>
  );
}

export function StatRow({ stats, h }: { stats: number[]; h: number }) {
  return (
    <div className="str">
      {stats.map((value, index) => (
        <span key={index}>
          <Sp id={`ps:${index}`} h={h} className="sn" />
          <Dg value={value} set="pn" h={h} />
          <u style={{ "--v": value } as CSSProperties} />
        </span>
      ))}
    </div>
  );
}

export function LoreTip({ persona }: Readonly<{ persona: Persona }>) {
  const view = useP3R();
  const lore = pick(view, view.text.personas.lore[persona.name]);
  if (!lore) return null;
  return (
    <Tip className="kp4">
      <span className="k4c">
        <Sp
          id={`tc:${view.text.arcana.indexOf(arcanaKey(persona.arcana))}`}
          h={132}
        />
      </span>
      <TipHead title={gameName(view, persona.name)} />
      <p>{lore}</p>
    </Tip>
  );
}

const SKILL_CELLS = 8;

export function PersonaSheet({
  persona,
}: Readonly<{ persona: Persona | null }>) {
  const view = useP3R();
  const marks = persona ? view.text.personas.affinities[persona.name] : null;
  const skills = persona?.skills ?? [];
  return (
    <>
      {marks && (
        <div className="p4f">
          <Affinities marks={marks} h={27} />
        </div>
      )}
      <div className="p4k">
        {Array.from({ length: SKILL_CELLS }, (_, index) => {
          const skill = skills[index];
          if (!skill) {
            return (
              <span key={index}>
                <u />
                <Sp id="no:none" h={9} />
                <u />
              </span>
            );
          }
          const icon = view.text.personas.skillIcons[skill.name];
          const help = pick(view, view.text.personas.skills[skill.name]);
          return (
            <span key={index} className="on p3r-host" tabIndex={0}>
              {icon && <Sp id={`sk:${icon}`} h={14} />}
              <Fit as="b" max={103}>
                {gameName(view, skill.name)}
              </Fit>
              {help && (
                <Tip className="ks4" shards={3}>
                  <TipHead
                    title={
                      <>
                        {icon && <Sp id={`sk:${icon}`} h={17} />}
                        {gameName(view, skill.name)}
                      </>
                    }
                  />
                  <p>{help}</p>
                </Tip>
              )}
            </span>
          );
        })}
      </div>
      {persona && (
        <div className="p4s">
          {persona.stats.map((value, index) => (
            <div
              key={index}
              style={{ "--v": value, "--i": index } as CSSProperties}
            >
              <Sp id={`ps:${index}`} h={13} />
              <Dg value={value} set="pn" h={14} />
              <u />
            </div>
          ))}
        </div>
      )}
    </>
  );
}
