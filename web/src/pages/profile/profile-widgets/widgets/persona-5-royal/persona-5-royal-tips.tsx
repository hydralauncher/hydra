import type { ComponentPropsWithoutRef, ReactNode } from "react";
import cn from "classnames";
import { MAX_RANK, type PersonaInfo } from "./persona-5-royal-data";
import { useGame } from "./persona-5-royal-game";
import { Ransom, ransomSize, Sprite, vars } from "./persona-5-royal-parts";
import { STAR_PATH } from "./persona-5-royal-stars";

const PANEL = { w: 240, h: 130 };
const PANEL_JITTER = { dark: 3, light: 11, red: 7 };
const PANEL_RINGS = [1, 0.8, 0.62, 0.45, 0.28];
const TITLE = { w: 200, size: 19 };
const STAT_KEYS = ["st", "ma", "en", "ag", "lu"];
const MAX_STAT = 99;
const ELEMENT_ICON = { w: 36, h: 12 };
const HASH_STEP = 7919;
const RANDOM = { step: 1103515245, shift: 12345, size: 2147483648 };
const DAY_NUMBER = { widthShare: 1.5, monthShare: 0.8 };
const FOCUSABLE = { tabIndex: 0 };

export type TipTone = keyof typeof PANEL_JITTER;

function jaggedPoints(seed: number): string {
  let state = seed * HASH_STEP;
  const next = () => {
    state = (state * RANDOM.step + RANDOM.shift) % RANDOM.size;
    return state / RANDOM.size;
  };
  const { w, h } = PANEL;
  const points = [
    [-7 - next() * 5, -4 - next() * 5],
    [w * (0.24 + next() * 0.12), 3 + next() * 3],
    [w * (0.3 + next() * 0.1), -5 - next() * 4],
    [w * (0.7 + next() * 0.1), 1 + next() * 2],
    [w + 7 + next() * 6, -7 - next() * 4],
    [w - 1 - next() * 3, h * (0.34 + next() * 0.14)],
    [w + 5 + next() * 3, h * (0.52 + next() * 0.1)],
    [w + 2 + next() * 5, h + 6 + next() * 4],
    [w * (0.68 + next() * 0.1), h - 1 - next() * 2],
    [w * (0.6 + next() * 0.06), h + 6 + next() * 3],
    [-4 - next() * 6, h + 2 + next() * 5],
    [1 + next() * 3, h * (0.56 + next() * 0.12)],
    [-6 - next() * 3, h * (0.4 + next() * 0.08)],
  ];
  return points.map((point) => point.map((v) => v.toFixed(1)).join()).join(" ");
}

const PANEL_POINTS = Object.fromEntries(
  Object.entries(PANEL_JITTER).map(([tone, seed]) => [tone, jaggedPoints(seed)])
);

export function Tip({
  tone,
  kind,
  children,
}: Readonly<{ tone: TipTone; kind: string; children: ReactNode }>) {
  const points = PANEL_POINTS[tone];
  return (
    <span className={cn("p5r-tip", `p5r-tip--${tone}`, `p5r-tip--${kind}`)}>
      <svg
        className="p5r-tip__sheet"
        viewBox={`0 0 ${PANEL.w} ${PANEL.h}`}
        preserveAspectRatio="none"
        aria-hidden="true"
      >
        <polygon className="p5r-tip__cast" points={points} />
        <polygon className="p5r-tip__face" points={points} />
      </svg>
      <span className="p5r-tip__corner">
        <svg viewBox="-1 -1 2 2" aria-hidden="true">
          {PANEL_RINGS.map((ring) => (
            <path key={ring} d={STAR_PATH} transform={`scale(${ring})`} />
          ))}
        </svg>
      </span>
      {children}
    </span>
  );
}

export function TipHost({
  as: Tag = "div",
  isActive = true,
  className,
  ...rest
}: Readonly<
  ComponentPropsWithoutRef<"div"> & { as?: "div" | "span"; isActive?: boolean }
>) {
  return (
    <Tag
      {...(isActive && FOCUSABLE)}
      className={cn(className, { "p5r-tip-host": isActive })}
      {...rest}
    />
  );
}

export const TipTitle = ({ children }: Readonly<{ children: string }>) => (
  <span className="p5r-tip__title">
    <Ransom size={ransomSize(children, TITLE.w, TITLE.size)}>{children}</Ransom>
  </span>
);

type Line = readonly [label: string, value: string] | null | false;

export const TipLines = ({ lines }: Readonly<{ lines: readonly Line[] }>) => (
  <span className="p5r-tip__lines">
    {lines
      .filter((line) => line !== null && line !== false)
      .map(([label, value], index) => (
        <span
          key={label}
          className="p5r-tip__line"
          style={vars({ "--i": index, "--odd": index % 2 })}
        >
          <span>{label}</span>
          <b>{value}</b>
        </span>
      ))}
  </span>
);

export const TipDay = ({
  month,
  day,
  h,
  children,
}: Readonly<{
  month: number;
  day: number;
  h: number;
  children?: ReactNode;
}>) => (
  <span className="p5r-tip__day">
    <span className="p5r-tip__numbers">
      <Sprite
        id={`day:${month}`}
        fit={[h * DAY_NUMBER.widthShare, h * DAY_NUMBER.monthShare]}
        text={`${month}`}
      />
      <i />
      <Sprite
        id={`day:${day}`}
        fit={[h * DAY_NUMBER.widthShare, h]}
        text={`${day}`}
      />
    </span>
    {children}
  </span>
);

export function SkillIcon({ skill }: Readonly<{ skill: string }>) {
  const { names } = useGame();
  const element = names.elements[skill];
  const { w, h } = ELEMENT_ICON;
  if (!element) {
    return <i className="p5r-no-element" style={{ width: w, height: h }} />;
  }
  return <Sprite id={`ic:${element}`} fit={[w, h]} />;
}

export function PersonaTitle({ persona }: Readonly<{ persona: PersonaInfo }>) {
  const { name, say } = useGame();
  return (
    <>
      <span className="p5r-tip__persona">
        <b>{name(persona.name)}</b>
        <em>{say("level_short", { level: persona.level })}</em>
      </span>
      {persona.trait && (
        <span className="p5r-tip__trait">
          <i>{say("trait")}</i>
          {name(persona.trait)}
        </span>
      )}
    </>
  );
}

export function PersonaSheet({ persona }: Readonly<{ persona: PersonaInfo }>) {
  const { name, say } = useGame();
  return (
    <>
      <span className="p5r-tip__stats">
        {persona.stats.map((value, index) => (
          <span
            key={STAT_KEYS[index]}
            style={vars({
              "--i": index,
              "--v": (100 * Math.min(MAX_STAT, value)) / MAX_STAT,
            })}
          >
            <b>{say(`stat_${STAT_KEYS[index]}`)}</b>
            <em>{value}</em>
            <i />
          </span>
        ))}
      </span>
      <span className="p5r-tip__skills">
        {persona.skills.map((skill, index) => (
          <span key={skill} style={vars({ "--i": index })}>
            <SkillIcon skill={skill} />
            <span>{name(skill)}</span>
          </span>
        ))}
      </span>
    </>
  );
}

export const PersonaTip = ({ persona }: Readonly<{ persona: PersonaInfo }>) => (
  <Tip tone="dark" kind="persona">
    <PersonaTitle persona={persona} />
    <PersonaSheet persona={persona} />
  </Tip>
);

export function SkillTip({ skill }: Readonly<{ skill: string }>) {
  const { table, names, name } = useGame();
  const element = names.elements[skill];
  return (
    <Tip tone="dark" kind="skill">
      {element ? (
        <span className="p5r-tip__element">
          <Sprite id={`ic:${element}`} fit={[72, 24]} />
          <b>{table.elements[element]}</b>
        </span>
      ) : (
        <TipTitle>{name(skill)}</TipTitle>
      )}
      {table.help[skill] && <p>{table.help[skill]}</p>}
    </Tip>
  );
}

export const RankStars = ({
  rank,
  isRomance,
}: Readonly<{ rank: number; isRomance: boolean }>) => (
  <span className={cn("p5r-tip__stars-row", { "is-romance": isRomance })}>
    {Array.from({ length: MAX_RANK }, (_, index) => (
      <i
        key={index}
        className={index < rank ? "is-on" : undefined}
        style={vars({ "--k": index })}
      />
    ))}
  </span>
);
