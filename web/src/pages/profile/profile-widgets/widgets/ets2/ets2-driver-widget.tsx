import { useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { readId, readNum, readOptionalNum } from "../slot-game/raw-read";
import { isRecord } from "../slot-game/slot-section";
import type { Ets2Names, Localized } from "./ets2-names";
import { ets2Widget, type Ets2View } from "./ets2-widget";

const LAYOUT_WIDE = 540;
const LAYOUT_NARROW = 420;
const NARROW_BOX = 460;
const MAX_SCALE = 1.2;
const MAX_POINTS = 36;
const MAX_RANK = 6;
const RING = 2 * Math.PI * 17;
const ENTER_MS = 420;
const ENTER_STAGGER_MS = 40;

interface Driver {
  face: number | null;
  logo: string;
  level: number;
  experience: number;
  into: number;
  next: number;
  skills: Record<string, number>;
  adr: number;
  spent: number;
}

const readDriver = (data: Record<string, unknown>): Driver => {
  const skills = isRecord(data.skills) ? data.skills : {};
  return {
    face: readOptionalNum(data, "face"),
    logo: readId(data, "logo"),
    level: readNum(data, "level"),
    experience: readNum(data, "experience"),
    into: readNum(data, "levelProgressXp"),
    next: Math.max(1, readNum(data, "nextLevelXp", 1)),
    skills: Object.fromEntries(
      Object.keys(skills).map((key) => [key, readNum(skills, key)])
    ),
    adr: readNum(skills, "adr"),
    spent: readNum(skills, "pointsSpent"),
  };
};

const rankOf = (names: Ets2Names, level: number) =>
  Math.max(0, names.ranks.filter(([from]) => level >= from).length - 1);

const adrCount = (names: Ets2Names, bits: number) =>
  names.adr.filter((_, index) => (bits >> index) & 1).length;

function useLanguage() {
  const { i18n } = useTranslation("user_profile");
  const language: keyof Localized = i18n.language.startsWith("pt")
    ? "pt"
    : "en";
  return language;
}

function DriverCard({
  driver,
  view,
}: Readonly<{ driver: Driver; view: Ets2View }>) {
  const { box, scale, art, names, text } = view;
  const language = useLanguage();
  const layerRef = useRef<HTMLDivElement>(null);
  const [height, setHeight] = useState(0);
  const [shown, setShown] = useState(false);
  const narrow = box.w < NARROW_BOX;
  const width = narrow ? LAYOUT_NARROW : LAYOUT_WIDE;
  const fit = height
    ? Math.min(box.w / width, box.h / height, MAX_SCALE / scale)
    : 1;

  useLayoutEffect(() => {
    const layer = layerRef.current;
    if (!layer) return;
    const measure = () => setHeight(layer.offsetHeight);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(layer);
    return () => observer.disconnect();
  }, []);

  useLayoutEffect(() => {
    const layer = layerRef.current;
    if (!layer || shown) return;
    const observer = new IntersectionObserver((entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) return;
      observer.disconnect();
      setShown(true);
      Array.from(layer.children).forEach((child, index) =>
        child.animate(
          [
            { opacity: 0, translate: "0 8px" },
            { opacity: 1, translate: "0 0" },
          ],
          {
            duration: ENTER_MS,
            delay: index * ENTER_STAGGER_MS,
            easing: "cubic-bezier(.2, .7, .3, 1)",
            fill: "backwards",
          }
        )
      );
    });
    observer.observe(layer);
    return () => observer.disconnect();
  }, [shown]);

  const rank = rankOf(names, driver.level);
  const next = names.ranks[rank + 1];
  const earned = Math.min(driver.level, MAX_POINTS);
  const free = Math.max(0, earned - driver.spent);
  const classes = adrCount(names, driver.adr);
  const percent = Math.min(1, driver.into / driver.next);
  const face =
    driver.face === null ? undefined : art.src(`face_${driver.face}`);
  const logo = driver.logo ? art.src(driver.logo) : undefined;

  let points = text.t("widget_ets2_points_assigned", {
    spent: driver.spent,
    earned,
  });
  if (driver.spent >= MAX_POINTS) points = text.t("widget_ets2_points_all");
  else if (free) points = text.t("widget_ets2_points_free", { count: free });

  return (
    <div
      ref={layerRef}
      className={narrow ? "ets2-driver ets2-driver--narrow" : "ets2-driver"}
      style={{
        width,
        opacity: shown ? undefined : 0,
        transform: `translate(-50%, -50%) scale(${fit})`,
      }}
    >
      <div className="ets2-driver__main">
        <div className="ets2-driver__head">
          <div className="ets2-driver__portrait">
            <div className="ets2-driver__face">
              {face ? (
                <img src={face} alt="" draggable={false} />
              ) : (
                <svg viewBox="0 0 78 78" aria-hidden="true">
                  <circle cx="39" cy="30" r="15" />
                  <path d="M12 78c0-17 12-27 27-27s27 10 27 27z" />
                </svg>
              )}
            </div>
            <svg
              className="ets2-driver__ring"
              width="44"
              height="44"
              viewBox="0 0 44 44"
              aria-hidden="true"
            >
              <circle cx="22" cy="22" r="20" fill="#1c1c1e" />
              <circle cx="22" cy="22" r="17" fill="#111214" />
              <circle
                cx="22"
                cy="22"
                r="17"
                fill="none"
                stroke="#33363b"
                strokeWidth="3.5"
              />
              <circle
                cx="22"
                cy="22"
                r="17"
                transform="rotate(-90 22 22)"
                fill="none"
                stroke="#ffc64c"
                strokeWidth="3.5"
                strokeLinecap={driver.into > 0 ? "round" : "butt"}
                strokeDasharray={`${percent * RING} ${RING}`}
              />
              <text
                x="22"
                y="22"
                textAnchor="middle"
                dominantBaseline="central"
                fontSize={driver.level >= 100 ? 12 : 15}
              >
                {driver.level}
              </text>
            </svg>
          </div>
          <div className="ets2-driver__title">
            <div className="ets2-driver__rank-line">
              <span>
                {text.t("widget_ets2_rank", {
                  rank: rank + 1,
                  total: names.ranks.length,
                })}
              </span>
              {logo && <img src={logo} alt="" draggable={false} />}
            </div>
            <strong>{names.ranks[rank]?.[1][language]}</strong>
            <span className="ets2-driver__next">
              {next
                ? text.t("widget_ets2_rank_next", {
                    title: next[1][language],
                    level: next[0],
                  })
                : text.t("widget_ets2_rank_max")}
            </span>
          </div>
        </div>
        <div className="ets2-driver__progress">
          <div className="ets2-driver__ladder">
            {names.ranks.map(([level, title], index) => (
              <span
                key={level}
                title={text.t("widget_ets2_rank_at", {
                  title: title[language],
                  level,
                })}
                style={{
                  height: index === rank ? 8 : 4,
                  background: index <= rank ? "#ffc64c" : "#33363b",
                }}
              />
            ))}
          </div>
          <div className="ets2-driver__xp">
            <span>
              {text.t("widget_ets2_xp_to", {
                into: text.number(driver.into),
                next: text.number(driver.next),
                level: driver.level + 1,
              })}
            </span>
            <span>
              {text.t("widget_ets2_xp_total", {
                total: text.number(driver.experience),
              })}
            </span>
          </div>
        </div>
        <div className="ets2-driver__adr" title={names.adrInfo[language]}>
          <div className="ets2-driver__adr-head">
            <img
              src={art.src("adr")}
              alt=""
              draggable={false}
              style={{ opacity: classes ? 1 : 0.45 }}
            />
            <span style={{ opacity: classes ? 1 : 0.55 }}>
              {text.t("widget_ets2_hazardous")}
            </span>
            <span>{text.t("widget_ets2_classes", { count: classes })}</span>
          </div>
          <div className="ets2-driver__adr-grid">
            {names.adr.map(([adrClass, name], index) => {
              const unlocked = Boolean((driver.adr >> index) & 1);
              const label = text.t(
                unlocked
                  ? "widget_ets2_adr_unlocked"
                  : "widget_ets2_adr_locked",
                { number: adrClass, name: name[language] }
              );
              return (
                <img
                  key={adrClass}
                  src={art.src(`adr_${adrClass}${unlocked ? "" : "_grey"}`)}
                  alt={label}
                  title={label}
                  draggable={false}
                />
              );
            })}
          </div>
        </div>
      </div>
      <div className="ets2-driver__side">
        <div className="ets2-driver__skills-head">
          <span>{text.t("widget_ets2_skills")}</span>
          <span style={{ color: free ? "#ffc64c" : undefined }}>{points}</span>
        </div>
        <div className="ets2-driver__skills">
          {names.skills.map(([key, icon, name, info]) => {
            const level = driver.skills[key] ?? 0;
            return (
              <div
                key={key}
                className="ets2-driver__skill"
                title={info[language]}
              >
                <img
                  src={art.src(icon)}
                  alt=""
                  draggable={false}
                  style={{ opacity: level ? 1 : 0.45 }}
                />
                <span style={{ opacity: level ? 1 : 0.55 }}>
                  {name[language]}
                </span>
                <div aria-hidden="true">
                  {Array.from({ length: MAX_RANK }, (_, index) => (
                    <i
                      key={index}
                      style={{
                        background: index < level ? "#ffc64c" : "#33363b",
                      }}
                    />
                  ))}
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}

export const Ets2DriverWidget = ets2Widget({
  type: "g_ets2_driver",
  needsNames: true,
  read: (data) => readDriver(data),
  summary: (driver, { t, number }) =>
    t("widget_ets2_driver_summary", {
      level: driver.level,
      into: number(driver.into),
      next: number(driver.next),
    }),
  render: (driver, view) => <DriverCard driver={driver} view={view} />,
});
