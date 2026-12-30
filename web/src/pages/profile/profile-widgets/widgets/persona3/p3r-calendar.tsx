import { useState, type CSSProperties } from "react";
import cn from "classnames";
import {
  calendarYear,
  dayOrder,
  moonIndex,
  readDate,
  shortDate,
  weekdayName,
} from "./p3r-data";
import { eventDates, EventList, eventName, eventsOn } from "./p3r-events";
import { Sp, Tip, TipHead, useP3R } from "./p3r-kit";
import { Tile } from "./p3r-tile";
import type { P3RCardProps } from "./p3r-widget";

const MOON_PHASES: Readonly<Record<number, string>> = {
  15: "full",
  0: "new",
  7: "fq",
  22: "lq",
};
const LEFT = 10;
const CELL_WIDTH = (348 - 20) / 7;
const GRID_TOP = 104;

const monthPlace = (month: number) => (month >= 4 ? month - 4 : month + 8);

export function CalendarCard({ data, size }: Readonly<P3RCardProps>) {
  const view = useP3R();
  const date = readDate(data.date);
  const [turned, setTurned] = useState<{ month: number; step: number } | null>(
    null
  );

  if (!date) {
    return (
      <Tile
        size={size}
        name="cal"
        className="cal2 bl"
        summary={view.t("widget_p3r_empty_date")}
        bg={<i className="spl" />}
      >
        <div className="epl">
          <b>{view.t("widget_p3r_empty_date")}</b>
        </div>
      </Tile>
    );
  }

  const month = turned?.month ?? date.month;
  const year = calendarYear(month);
  const length = new Date(year, month, 0).getDate();
  const offset = new Date(year, month - 1, 1).getDay();
  const now = dayOrder(date.month, date.day);
  const current = month === date.month;
  const rows = Math.ceil((offset + length) / 7);
  const rowHeight = Math.min(34, (348 - GRID_TOP - 48) / rows);
  const place = (day: number) => {
    const cell = offset + day - 1;
    return {
      x: LEFT + (cell % 7) * CELL_WIDTH,
      y: GRID_TOP + Math.floor(cell / 7) * rowHeight,
    };
  };
  const monthName = (value: number) =>
    new Intl.DateTimeFormat(view.locale, {
      month: "long",
      year: "numeric",
    }).format(new Date(calendarYear(value), value - 1, 1));
  const narrowDay = (day: number) =>
    new Intl.DateTimeFormat(view.locale, { weekday: "short" })
      .format(new Date(2024, 0, 7 + day))
      .replace(".", "")
      .toUpperCase();

  const ranges = view.text.events
    .filter(([m1, d1, m2, d2]) => m1 !== m2 || d1 !== d2)
    .flatMap(([m1, d1, m2, d2]) => {
      let from = 0;
      if (m1 === month) from = d1;
      else if (dayOrder(m1, d1) < dayOrder(month, 1)) from = 1;
      let to = 0;
      if (m2 === month) to = d2;
      else if (dayOrder(m2, d2) > dayOrder(month, length)) to = length;
      if (!from || !to || from > to) return [];
      const parts: {
        key: string;
        past: boolean;
        left: number;
        width: number;
        top: number;
      }[] = [];
      for (let day = from; day <= to;) {
        const cell = offset + day - 1;
        const end = Math.min(to, day + (6 - (cell % 7)));
        const start = place(day);
        parts.push({
          key: `${m1}-${d1}-${day}`,
          past: dayOrder(month, end) < now,
          left: start.x + CELL_WIDTH * 0.5,
          width: place(end).x - start.x,
          top: start.y + rowHeight - 5,
        });
        day = end + 1;
      }
      return parts;
    });

  const first = dayOrder(month, 1);
  const last = dayOrder(month, length);
  const since = current ? now : first;
  const upcoming = view.text.events
    .filter(
      ([m1, d1, m2, d2]) =>
        dayOrder(m2, d2) >= since && dayOrder(m1, d1) <= last
    )
    .sort(
      (a, b) =>
        Math.max(dayOrder(a[0], a[1]), since) -
          Math.max(dayOrder(b[0], b[1]), since) ||
        dayOrder(a[0], a[1]) - dayOrder(b[0], b[1])
    )[0];
  const before = month === 1 ? 12 : month - 1;
  const after = month === 12 ? 1 : month + 1;
  const turn = (step: number) =>
    setTurned({ month: step < 0 ? before : after, step });

  return (
    <Tile
      key={month}
      size={size}
      name="cal"
      className={cn("cal2 bl", !current && "oth", turned && "cin")}
      style={
        turned
          ? ({
              "--dx": turned.step > 0 ? "22px" : "-22px",
            } as CSSProperties)
          : undefined
      }
      summary={monthName(month)}
      interactive
      bg={<i className="spl" />}
    >
      <span className="cbig">{month}</span>
      {monthPlace(month) > 0 && (
        <button
          type="button"
          className="cpm"
          aria-label={monthName(before)}
          onClick={() => turn(-1)}
        >
          {before}
          <i>‹</i>
        </button>
      )}
      {monthPlace(month) < 11 && (
        <button
          type="button"
          className="cnm"
          aria-label={monthName(after)}
          onClick={() => turn(1)}
        >
          <i>›</i>
          {after}
        </button>
      )}
      <span className="ct">
        <Sp id="c:title" h={30} />
        <em>{year}</em>
      </span>
      <div className="ch2">
        {[0, 1, 2, 3, 4, 5, 6].map((day) => (
          <span key={day} className={cn(day === 0 && "su", day === 6 && "sa")}>
            {narrowDay(day)}
          </span>
        ))}
      </div>
      {ranges.map((range) => (
        <i
          key={range.key}
          className={cn("crg", range.past && "ps")}
          style={{ left: range.left, width: range.width, top: range.top }}
        />
      ))}
      {Array.from({ length }, (_, index) => {
        const day = index + 1;
        const { x, y } = place(day);
        const weekday = (offset + index) % 7;
        const info = view.text.days[`${month}-${day}`];
        const events = eventsOn(view, month, day);
        const phase = info ? MOON_PHASES[info[0]] : undefined;
        const today = current && day === date.day;
        const red = weekday === 0 || Boolean(info?.[2]) || Boolean(info?.[3]);
        const single = events.some(
          ([m1, d1, m2, d2]) => m1 === m2 && d1 === d2
        );
        const hint = Boolean(phase) || events.length > 0;
        return (
          <span
            key={day}
            className={cn(
              "cc2",
              red ? "rd" : weekday === 6 && "sa",
              dayOrder(month, day) < now && "ps",
              today && "td",
              phase && `m-${phase}`,
              hint && "p3r-host"
            )}
            tabIndex={hint ? 0 : undefined}
            style={
              {
                "--r": Math.floor((offset + index) / 7),
                left: x,
                top: y,
                width: CELL_WIDTH,
                height: rowHeight,
              } as CSSProperties
            }
          >
            {phase && <i className="cmk" />}
            {today && (
              <>
                <i className="ctri" />
                <em className="ctdl">{view.t("widget_p3r_today")}</em>
              </>
            )}
            <b>{day}</b>
            {single && <i className="cdot" />}
            {hint && (
              <Tip className="kc4" shards={3}>
                {info && (
                  <span className="k4o">
                    <Sp id={`mg:${moonIndex(info[0])}`} h={74} />
                  </span>
                )}
                <TipHead
                  title={shortDate(view, month, day)}
                  side={weekdayName(view, weekday)}
                />
                {phase && <p>{view.t(`widget_p3r_moon_${phase}`)}</p>}
                <EventList events={events} />
              </Tip>
            )}
          </span>
        );
      })}
      {upcoming && (
        <div className="cnx">
          <span>{eventDates(view, upcoming)}</span>
          <b className="fit">{eventName(view, upcoming)}</b>
        </div>
      )}
    </Tile>
  );
}
