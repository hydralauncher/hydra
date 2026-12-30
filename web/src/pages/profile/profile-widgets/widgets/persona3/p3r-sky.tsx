import type { CSSProperties } from "react";
import cn from "classnames";
import {
  calendarYear,
  daysToFullMoon,
  moonIndex,
  readDate,
  readMoonAge,
  shortDate,
  WEEK_KEYS,
  weekdayName,
  type GameDate,
} from "./p3r-data";
import { eventsOn, EventList } from "./p3r-events";
import { Dg, Fit, Sp, Tip, TipHead, useP3R } from "./p3r-kit";
import { Tile } from "./p3r-tile";
import type { P3RCardProps } from "./p3r-widget";

const WAVE_DEPTH = 240;
const wave = (start: number, swing: number, bottom: number) =>
  `M0 ${start}${Array.from(
    { length: 12 },
    (_, index) => ` q43.5 ${index % 2 ? swing : -swing} 87 0`
  ).join("")} V${bottom} H0 Z`;

function Wave({
  className,
  path,
}: Readonly<{ className: string; path: string }>) {
  return (
    <svg
      className={className}
      viewBox={`0 0 1044 ${WAVE_DEPTH}`}
      preserveAspectRatio="none"
    >
      <path d={path} />
    </svg>
  );
}

const dayKind = (
  holiday: boolean,
  date: GameDate
): "holiday" | "weekend" | "weekday" => {
  if (holiday) return "holiday";
  return date.weekday === 0 || date.weekday === 6 ? "weekend" : "weekday";
};

export function TodayCard({ data, size, aigis }: Readonly<P3RCardProps>) {
  const view = useP3R();
  const date = readDate(data.date);
  if (!date) {
    return (
      <Tile size={size} name="date4" summary={view.t("widget_p3r_empty_date")}>
        <div className="epl">
          <b>{view.t("widget_p3r_empty_date")}</b>
        </div>
      </Tile>
    );
  }
  const info = aigis ? undefined : view.text.days[`${date.month}-${date.day}`];
  const age = readMoonAge(data.moonAge) ?? info?.[0] ?? null;
  const moon = age === null ? null : moonIndex(age);
  const next = age === null ? null : daysToFullMoon(age);
  const events = aigis ? [] : eventsOn(view, date.month, date.day);
  const darkHour = date.timeKey === "dh";
  const night = date.timeKey === "ev" || date.timeKey === "ln";
  const kind = darkHour ? "darkhour" : dayKind(Boolean(info?.[2]), date);
  const month = <Sp id={`ms:${date.month}`} h={50} />;
  const day = <Dg value={date.day} set="ld" h={50} />;
  const hasTip = age !== null || events.length > 0;

  return (
    <Tile
      size={size}
      name="date4"
      fit="stretch"
      className={cn(darkHour ? "dh" : night && "nt", aigis && "ax4")}
      summary={shortDate(view, date.month, date.day)}
      tabIndex={0}
      tip={
        hasTip && (
          <Tip className="kd4">
            {moon !== null && (
              <span className="k4o">
                <Sp id={`mg:${moon}`} h={92} />
              </span>
            )}
            <TipHead
              title={view.t("widget_p3r_moon_age")}
              side={age === null ? null : `${age} / 29`}
            />
            {next !== null && (
              <p>
                {next === 0
                  ? view.t("widget_p3r_full_tonight")
                  : view.t("widget_p3r_full_in", { count: next })}
              </p>
            )}
            <EventList events={events} />
          </Tip>
        )
      }
    >
      <span className="dw4">
        <Sp id={`dw:${kind}`} w={332} />
      </span>
      <Wave className="w4a" path={wave(52, 22, WAVE_DEPTH)} />
      <Wave className="w4b" path={wave(72, -20, 118)} />
      <i className="d4f" />
      <div className="d4d">
        <Fit as="div" className="d4m" max={date.weekday === null ? 160 : 118}>
          {view.pt ? day : month}
          {view.pt ? month : day}
        </Fit>
        {date.weekday !== null && (
          <div className={cn("d4w", info?.[1] && "rd")}>
            <i />
            <Sp id={`fw:${WEEK_KEYS[date.weekday]}`} h={52} />
          </div>
        )}
      </div>
      {date.timeKey && (
        <div className="d4t">
          <Fit max={166}>
            <Sp id={`tz:${date.timeKey}`} h={22} />
          </Fit>
        </div>
      )}
      {next !== null && (
        <>
          <span className="d4l">
            <Sp id="lim" h={14} />
          </span>
          <span className="d4n">
            {next === 0 ? (
              <Sp id="mw:full" h={22} />
            ) : (
              <Dg value={next} set="ld" h={34} />
            )}
          </span>
        </>
      )}
      {moon !== null && (
        <span className="d4o">
          <Sp id={`mg:${moon}`} h={133} />
        </span>
      )}
    </Tile>
  );
}

export function MoonCard({ data, size }: Readonly<P3RCardProps>) {
  const view = useP3R();
  const date = readDate(data.date);
  const age =
    readMoonAge(data.moonAge) ??
    (date ? (view.text.days[`${date.month}-${date.day}`]?.[0] ?? null) : null);
  const wide = size.w === 2;

  if (age === null) {
    return (
      <Tile
        size={size}
        name="full"
        className="full2 e0"
        summary={view.t("widget_p3r_empty_moon")}
        bg={<i className="fbg" />}
      >
        <span className="fmn">
          <Sp id={`mn:${moonIndex(0)}`} h={96} />
        </span>
        <Fit as="div" className="fet" max={148}>
          {view.t("widget_p3r_empty_moon")}
        </Fit>
      </Tile>
    );
  }

  const next = daysToFullMoon(age);
  const after = (days: number) => {
    const month = date?.month ?? 1;
    return new Date(calendarYear(month), month - 1, (date?.day ?? 1) + days);
  };
  const label = (days: number) => {
    const day = after(days);
    return shortDate(view, day.getMonth() + 1, day.getDate());
  };
  const steps =
    next > 6
      ? [0, 0.25, 0.5, 0.75, 1].map((part) => Math.round(next * part))
      : Array.from({ length: next + 1 }, (_, index) => index);
  const count = wide && next > 1 ? Math.min(6, next + 1) : 0;
  const phases: number[] = Array.from({ length: count }, (_, index) =>
    Math.round((index * next) / (count - 1))
  );

  return (
    <Tile
      size={size}
      name="full"
      className="full2"
      summary={`${view.t("widget_p3r_next_full_moon")}: ${next}`}
      tabIndex={0}
      bg={<i className="fbg" />}
      tip={
        <Tip className="km4">
          {date && (
            <TipHead
              title={weekdayName(view, after(next).getDay())}
              side={label(next)}
            />
          )}
          <div className="k4m">
            {steps.map((step) => (
              <span key={step} className={cn(step === next && "on")}>
                <Sp
                  id={`mg:${moonIndex((age + step) % 30)}`}
                  h={step === next ? 54 : 34}
                />
                {date && (
                  <em>
                    {step === 0 ? view.t("widget_p3r_today") : label(step)}
                  </em>
                )}
              </span>
            ))}
          </div>
          <div className="row">
            <span>{view.t("widget_p3r_moon_age")}</span>
            <b>{age} / 29</b>
          </div>
        </Tip>
      }
    >
      <b className="ft4">
        <Fit max={150}>{view.t("widget_p3r_next_full_moon")}</Fit>
      </b>
      <span className="fmn">
        <Sp id={`mg:${moonIndex(15)}`} h={110} />
      </span>
      <div className="fl4">
        {next === 0 ? (
          <Fit as="b" max={140}>
            {view.t("widget_p3r_tonight")}
          </Fit>
        ) : (
          <>
            <Dg value={next} set="ly" h={58} />
            <em>{view.t("widget_p3r_days", { count: next })}</em>
          </>
        )}
      </div>
      {phases.length > 0 && (
        <div className="zm4">
          {phases.map((step, index) => (
            <span
              key={step}
              style={{ "--k": index } as CSSProperties}
              className={cn(index === phases.length - 1 && "on")}
            >
              <Sp id={`mg:${moonIndex((age + step) % 30)}`} h={24} />
            </span>
          ))}
        </div>
      )}
    </Tile>
  );
}
