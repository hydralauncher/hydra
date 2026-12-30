import { useState, type CSSProperties } from "react";
import cn from "classnames";
import { readDay, type SaveDay } from "./metaphor-data";
import { Boil, Digits, Grain, hostProps, Sprite } from "./metaphor-parts";
import { TipCard } from "./metaphor-tips";
import {
  dayIndexOf,
  monthDay,
  pick,
  saveWords,
  two,
  WEEKDAYS,
  type MetaphorView,
} from "./metaphor-view";
import { metaphorWidget } from "./metaphor-widget";

const MONTHS = [6, 7, 8, 9, 10, 11, 12];
const IDLE_COLUMN = 4;

const weekdayName = (view: MetaphorView, index: number) =>
  saveWords(view).wd[index] ?? "";

function eventsOfDay(view: MetaphorView, month: number, day: number) {
  const { days, events, ranges } = view.data;
  const index = (m: number, d: number) => dayIndexOf(days, m, d);
  const today = index(month, day);
  const own = events
    .filter(([m, d]) => m === month && d === day)
    .map(([, , en, pt]) => ({ en, name: pick(view, [en, pt]) }));
  const spans = ranges
    .filter(
      ([m, d, endMonth, endDay]) =>
        today >= index(m, d) && today <= index(endMonth, endDay)
    )
    .map(([m, d, endMonth, endDay, en, pt]) => ({
      en,
      name: pick(view, [en, pt]),
      from: index(m, d),
      to: index(endMonth, endDay),
      dates: `${monthDay(view, m, d)}–${monthDay(view, endMonth, endDay)}`,
    }));
  return { index: today, own, spans };
}

function Day({
  view,
  date,
  month,
  day,
  cell,
}: Readonly<{
  view: MetaphorView;
  date: SaveDay;
  month: number;
  day: number;
  cell: number;
}>) {
  const { index, own, spans } = eventsOfDay(view, month, day);
  const weekday = index % 5;
  const today = month === date.month && day === date.day;
  const past = index < date.dayIndex;
  const [span] = spans;
  let edge = "middle";
  if (span && index === span.from) edge = "start";
  else if (span && index === span.to) edge = "end";
  const marked = own.length > 0 || spans.length > 0;
  const title = monthDay(view, month, day);
  return (
    <span
      className={cn("mf-cc", {
        "mf-id": weekday === IDLE_COLUMN,
        "mf-ps": past,
        "mf-td": today,
        "mf-ev": own.length > 0,
        "mf-host": marked,
      })}
      style={{ "--mf-k": cell } as CSSProperties}
      {...(marked ? hostProps(view, title) : {})}
    >
      {span && (
        <span
          className={cn("mf-cbar", {
            "mf-s": edge === "start",
            "mf-z": edge === "end",
          })}
        >
          <Sprite view={view} id={`cs:${edge}`} h={9} />
        </span>
      )}
      {own.length > 0 && (
        <Sprite view={view} id="ce:event" h={13} className="mf-cei" />
      )}
      {today && (
        <>
          <Boil view={view} h={40} className="mf-cfl" />
          <Sprite view={view} id="l:today" h={9} className="mf-tdl" />
        </>
      )}
      <b>{day}</b>
      {marked && (
        <TipCard
          view={view}
          kind="mf-kc"
          title={title}
          value={weekdayName(view, weekday)}
        >
          {own.map((event) => (
            <span key={event.en} className="mf-cev">
              <Sprite view={view} id="ce:event" h={14} />
              <span>{event.name}</span>
            </span>
          ))}
          {spans
            .filter((item) => !own.some((event) => event.en === item.en))
            .map((item) => (
              <span key={item.en} className="mf-cev mf-rg">
                <Sprite view={view} id="cs:middle" h={6} />
                <span>
                  {item.name} <small>{item.dates}</small>
                </span>
              </span>
            ))}
        </TipCard>
      )}
    </span>
  );
}

function Calendar({
  view,
  date,
}: Readonly<{ view: MetaphorView; date: SaveDay }>) {
  let home = MONTHS.includes(date.month) ? date.month : MONTHS[0];
  if (!date.month && date.dayIndex) home = MONTHS[MONTHS.length - 1];
  const [turn, setTurn] = useState({ month: home, direction: 0 });
  const { month, direction } = turn;
  const length = view.data.days[month - 1] ?? 30;
  const start = dayIndexOf(view.data.days, month, 1);
  const offset = ((start % 5) + 5) % 5;
  const marked = view.data.events.filter(([m]) => m === month);
  const next =
    (month === date.month
      ? marked.find(([, d]) => d >= date.day)
      : undefined) ?? marked[0];
  const step = (by: number) => {
    const to = MONTHS[MONTHS.indexOf(month) + by];
    if (to) setTurn({ month: to, direction: by });
  };
  return (
    <div
      className={cn("mf-tl mf-cal mf-bgd", { "mf-cin": direction })}
      style={{ "--mf-dx": direction } as CSSProperties}
    >
      <Grain />
      {direction !== 0 && (
        <span key={`brush-${month}`} className="mf-cbr">
          <Sprite view={view} id="br:m2" h={120} />
        </span>
      )}
      <span className="mf-ct">
        <Sprite view={view} id="l:calt" h={58} />
      </span>
      <div className="mf-cm">
        {view.t("widget_metaphor_month")}:
        <Digits key={month} view={view} value={two(month)} set="rn" h={30} />
        <span className="mf-cmv">
          {[-1, 1].map((by) => {
            const to = MONTHS[MONTHS.indexOf(month) + by];
            return (
              <button
                key={by}
                type="button"
                className={by < 0 ? "mf-p" : "mf-n"}
                aria-label={view.t(
                  by < 0 ? "widget_metaphor_previous" : "widget_metaphor_next"
                )}
                style={{ visibility: to ? "visible" : "hidden" }}
                onClick={() => step(by)}
              >
                <i />
              </button>
            );
          })}
        </span>
      </div>
      {next && (
        <div key={`next-${month}`} className="mf-cnx">
          <span className="mf-cnd">
            <Sprite view={view} id="ce:event" h={13} />
            <b>{monthDay(view, next[0], next[1])}</b>
          </span>
          <span className="mf-cnn" data-mh={30}>
            {pick(view, [next[2], next[3]])}
          </span>
        </div>
      )}
      <div className="mf-ch">
        {WEEKDAYS.map((day, i) => (
          <span key={day} className={cn({ "mf-id": i === IDLE_COLUMN })}>
            <em data-mw={58}>{weekdayName(view, i)}</em>
          </span>
        ))}
      </div>
      <div key={`days-${month}`} className="mf-cg">
        {Array.from({ length: offset }, (_, i) => (
          <span key={`blank-${i}`} className="mf-cc mf-e" />
        ))}
        {Array.from({ length }, (_, i) => (
          <Day
            key={i}
            view={view}
            date={date}
            month={month}
            day={i + 1}
            cell={offset + i}
          />
        ))}
      </div>
    </div>
  );
}

export const MetaphorCalendarWidget = metaphorWidget({
  type: "g_metaphor_calendar",
  variant: () => ({ name: "v22", w: 348, h: 348 }),
  read: readDay,
  summary: (date, view) =>
    view.t("widget_metaphor_date_summary", {
      date: date.month ? monthDay(view, date.month, date.day) : "",
      day: date.dayIndex + 1,
    }),
  render: (date, view) => <Calendar view={view} date={date} />,
  hasControls: true,
});
