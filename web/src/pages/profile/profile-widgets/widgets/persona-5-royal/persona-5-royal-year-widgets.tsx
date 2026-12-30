import { useState } from "react";
import cn from "classnames";
import {
  dayRow,
  hoursAndMinutes,
  isDayOff,
  isFinal,
  playedDay,
  readDate,
  readSlots,
  readText,
  rulerOf,
  SCHOOL_MONTHS,
  targetOf,
  weatherAt,
  WEEKDAYS,
  yearDay,
  YEAR_DAYS,
  yearOf,
  type GameDate,
  type SaveSlot,
} from "./persona-5-royal-data";
import {
  GameCard,
  monthDay,
  monthName,
  palaceEnd,
  palaceStart,
  playtimeText,
  timeName,
  useGame,
} from "./persona-5-royal-game";
import {
  Banner,
  FitText,
  Ransom,
  ransomSize,
  Sprite,
  vars,
} from "./persona-5-royal-parts";
import type { Palace } from "./persona-5-royal-names";
import { STAR_PATH } from "./persona-5-royal-stars";
import {
  Tip,
  TipDay,
  TipHost,
  TipLines,
  TipTitle,
} from "./persona-5-royal-tips";
import { persona5RoyalWidget } from "./persona-5-royal-widget";

const DAYS_IN_WEEK = 7;
const SATURDAY = 6;
const DAY_TILT = { spread: 37, steps: 9, middle: 4 };
const WEEKDAY_TILTS = [-6, 3, -4, 5, -3, 4, -5];
const PAGE_ROOM_PX = 100;
const MAX_DAY_PX = 32;
const DAY_PADDING_PX = 12;
const DAY_COLORS = {
  sunday: ["#e5141b", "#7d1212"],
  saturday: ["#16c6d3", "#0e6f78"],
  weekday: ["#dcdcdc", "#6e6e6e"],
} as const;

const opensOn = (palace: Palace) => yearDay(palace[4], palace[5]);
const endsOn = (palace: Palace) => yearDay(palace[6], palace[7]);
const startsAt = (palace: Palace, month: number, day: number) =>
  palace[4] === month && palace[5] === day;
const endsAt = (palace: Palace, month: number, day: number) =>
  palace[6] === month && palace[7] === day;

interface CalendarData {
  date: GameDate;
  location: string;
  slots: SaveSlot[];
}

interface MonthPage {
  month: number;
  turn: number;
}

const dayColor = (weekday: number, isHoliday: boolean, isPast: boolean) => {
  let colors: readonly [string, string] = DAY_COLORS.weekday;
  if (weekday === 0 || isHoliday) colors = DAY_COLORS.sunday;
  else if (weekday === SATURDAY) colors = DAY_COLORS.saturday;
  return colors[isPast ? 1 : 0];
};

function CalendarDay({
  value,
  month,
  day,
  weekday,
  order,
  rowPx,
  isSelected,
  onSelect,
}: Readonly<{
  value: CalendarData;
  month: number;
  day: number;
  weekday: number;
  order: number;
  rowPx: number;
  isSelected: boolean;
  onSelect: () => void;
}>) {
  const game = useGame();
  const { names, say, name } = game;
  const { date, location, slots } = value;
  const now = yearDay(date.month, date.day);
  const at = yearDay(month, day);
  const isToday = at === now;
  const isPast = at < now;
  const row = dayRow(names, month, day);
  const weather = weatherAt(row, isToday ? date.time : null);
  const isHoliday = names.holidays.includes(monthDay({ month, day }));
  const open = names.palaces.find(
    (palace) => at >= opensOn(palace) && at <= endsOn(palace)
  );
  const isOpening = names.palaces.some((item) => startsAt(item, month, day));
  const isDeadline = names.palaces.some((item) => endsAt(item, month, day));
  const saves = slots.filter(
    (slot) => slot.date?.month === month && slot.date.day === day
  );
  const save = saves.at(-1);
  const place = isToday ? location : (save?.location ?? "");
  const time = isToday ? date.time : (save?.date?.time ?? null);
  const goal = targetOf(names, date, location).palace;
  const aim = open ?? (endsOn(goal) >= at ? goal : null);
  const left = aim ? endsOn(aim) - at : 0;
  const distance = at - now;
  let relative = "";
  if (distance < 0) relative = say("days_ago", { count: -distance });
  else if (distance > 0) relative = say("in_days", { count: distance });

  return (
    <TipHost
      className={cn("p5r-calendar__day", {
        "is-past": isPast,
        "is-today": isToday,
        "is-selected": isSelected,
        "is-window": open,
        "is-start": open && startsAt(open, month, day),
        "is-end": open && endsAt(open, month, day),
      })}
      onPointerEnter={onSelect}
      onFocus={onSelect}
      style={vars({
        "--k": order,
        "--r": `${((day * DAY_TILT.spread) % DAY_TILT.steps) - DAY_TILT.middle}deg`,
        ...(day === 1 && { gridColumnStart: weekday + 1 }),
      })}
    >
      <i className="p5r-calendar__cursor" />
      <Sprite
        id={`cn:${day}`}
        h={Math.min(MAX_DAY_PX, rowPx - DAY_PADDING_PX)}
        tint={`var(--ink, ${dayColor(weekday, isHoliday, isPast)})`}
        className="p5r-calendar__number"
        text={`${day}`}
      />
      {isToday && <i className="p5r-calendar__today">{say("today")}</i>}
      {isDeadline && (
        <Sprite
          id="cc:P5_CARD01"
          fit={[24, 17]}
          className="p5r-calendar__card"
        />
      )}
      {(saves.length > 0 || isDeadline || isOpening) && (
        <b className="p5r-calendar__dot" />
      )}
      <Tip tone="light" kind="day">
        <TipDay month={month} day={day} h={38}>
          <span className="p5r-tip__weekday">
            <Sprite id={`wdr:${WEEKDAYS[weekday]}`} fit={[88, 30]} />
          </span>
          {weather && (
            <span className="p5r-tip__weather">
              <Sprite id={`hwx:${weather}`} fit={[26, 26]} />
            </span>
          )}
        </TipDay>
        {relative && <span className="p5r-tip__when">{relative}</span>}
        <ul>
          {isOpening && <li>{say("infiltration")}</li>}
          {isDeadline && <li className="is-red">{say("deadline")}</li>}
          {place && <li>{name(place)}</li>}
          {time && <li>{timeName(game, time)}</li>}
          {weather && <li>{say(`weather_${weather}`)}</li>}
          {isDayOff(row) && <li>{say("no_school")}</li>}
        </ul>
        {aim && (
          <span className="p5r-tip__countdown">
            <b>{name(rulerOf(aim))}</b>
            <i />
            <p>{left ? say("days_left", { count: left }) : say("last_day")}</p>
          </span>
        )}
      </Tip>
    </TipHost>
  );
}

function CalendarCard({ value }: Readonly<{ value: CalendarData }>) {
  const game = useGame();
  const { box, names, name, say } = game;
  const { date } = value;
  const [page, setPage] = useState<MonthPage>({ month: date.month, turn: 0 });
  const [selected, setSelected] = useState<number | null>(null);
  const { month, turn } = page;
  const isCurrent = month === date.month;
  const year = yearOf(month);
  const first = new Date(Date.UTC(year, month - 1, 1)).getUTCDay();
  const length = new Date(Date.UTC(year, month, 0)).getUTCDate();
  const rows = Math.ceil((first + length) / DAYS_IN_WEEK);
  const rowPx = Math.floor((box.h - PAGE_ROOM_PX) / rows);
  const from = isCurrent ? yearDay(date.month, date.day) : yearDay(month, 1);
  const next = names.palaces.find(
    (palace) =>
      endsOn(palace) >= from && opensOn(palace) <= yearDay(month, length)
  );
  const place = SCHOOL_MONTHS.indexOf(month);
  const marked = selected ?? (isCurrent ? date.day : null);

  const turnButton = (by: number) => {
    const target = SCHOOL_MONTHS[place + by];
    return (
      <button
        type="button"
        className={cn("p5r-calendar__turn", { "is-back": by < 0 })}
        aria-label={target ? monthName(game, target) : undefined}
        disabled={!target}
        onClick={() => {
          setSelected(null);
          setPage({ month: target, turn: by });
        }}
      >
        <i />
      </button>
    );
  };

  return (
    <div
      className={cn("p5r-calendar", { "p5r-calendar--turned": turn })}
      style={vars({ "--dx": turn })}
    >
      <i className="p5r-calendar__banner" />
      {turn !== 0 && <i key={month} className="p5r-calendar__sweep" />}
      <div className="p5r-calendar__head">
        <span key={month} className="p5r-calendar__month">
          <Sprite id={`cn:${month}`} h={42} tint="#fff" text={`${month}`} />
          <FitText as="b">{monthName(game, month).toUpperCase()}</FitText>
        </span>
        {turnButton(-1)}
        {turnButton(1)}
      </div>
      {next && (
        <div className="p5r-calendar__deadline">
          <Sprite id="cc:P5_CARD01" fit={[42, 30]} />
          <span>
            <b>{name(rulerOf(next))}</b>
            <i>{`${say("deadline")} ${palaceEnd(next)}`}</i>
          </span>
        </div>
      )}
      <div className="p5r-calendar__page">
        <div className="p5r-calendar__week">
          {WEEKDAYS.map((weekday, index) => (
            <span
              key={weekday}
              className={cn({
                "is-sunday": index === 0,
                "is-saturday": index === SATURDAY,
              })}
              style={vars({ "--r": `${WEEKDAY_TILTS[index]}deg` })}
            >
              {say(`weekday_${weekday.toLowerCase()}`)}
            </span>
          ))}
        </div>
        <div
          key={month}
          className="p5r-calendar__grid"
          style={vars({ "--rh": `${rowPx}px` })}
          onPointerLeave={() => setSelected(null)}
        >
          {Array.from({ length }, (_, index) => {
            const day = index + 1;
            const order = first + index;
            return (
              <CalendarDay
                key={day}
                value={value}
                month={month}
                day={day}
                weekday={order % DAYS_IN_WEEK}
                order={order}
                rowPx={rowPx}
                isSelected={marked === day}
                onSelect={() => setSelected(day)}
              />
            );
          })}
        </div>
      </div>
    </div>
  );
}

export const Persona5RoyalCalendarWidget = persona5RoyalWidget({
  type: "g_persona_5_royal_calendar",
  needsNames: true,
  hasControls: true,
  read: (data, names): CalendarData | null => {
    const date = readDate(data.date, names);
    if (!date) return null;
    return {
      date,
      location: readText(data, "location"),
      slots: readSlots(data.slots, names),
    };
  },
  summary: ({ date }, { t }) =>
    t("widget_persona_5_royal_calendar_summary", { date: monthDay(date) }),
  render: (value, view) => (
    <GameCard view={view} className="p5r--calendar">
      <CalendarCard value={value} />
    </GameCard>
  ),
});

const LETTER = { w: 150, size: 17, card: [170, 92] } as const;

function CallingCard({
  value,
}: Readonly<{ value: Omit<CalendarData, "slots"> | null }>) {
  const { names, table, isTranslated, say, name } = useGame();
  const target = value && targetOf(names, value.date, value.location);
  const isOver = !target || (!target.isInside && target.left < 0);
  const faces = isOver
    ? ["cc:P5_CARD02", "cc:P5_CARD01"]
    : ["cc:P5_CARD01", "cc:P5_CARD02"];
  const palace = target?.palace;
  const sin = palace?.[isTranslated ? 3 : 2].toLowerCase() ?? "";
  const { phrases } = table;
  const to =
    isOver || !palace ? say("no_target") : say("to", { name: name(palace[1]) });
  let body = say("no_heart");
  if (!isOver && palace) {
    body = isFinal(palace)
      ? phrases.final
      : phrases.sinner.replace("{sin}", sin);
  }
  return (
    <div className={cn("p5r-calling", { "p5r-calling--empty": isOver })}>
      <div className="p5r-calling__card">
        <div className="p5r-calling__flip">
          <div className="p5r-calling__front">
            <Sprite id={faces[0]} fit={LETTER.card} />
          </div>
          <div className="p5r-calling__back">
            <Sprite id={faces[1]} fit={LETTER.card} />
          </div>
        </div>
      </div>
      <div className="p5r-calling__text">
        <div className="p5r-calling__to">
          <Ransom size={ransomSize(to, LETTER.w, LETTER.size)}>{to}</Ransom>
        </div>
        <div className="p5r-calling__body">{body}</div>
        {!isOver && (
          <div className="p5r-calling__signature">{phrases.signature}</div>
        )}
      </div>
      {!isOver && palace && (
        <span className="p5r-calling__deadline">
          {`${say("deadline")} ${palaceEnd(palace)}`}
        </span>
      )}
    </div>
  );
}

export const Persona5RoyalCallingWidget = persona5RoyalWidget({
  type: "g_persona_5_royal_calling",
  needsNames: true,
  read: (data, names) => {
    const date = readDate(data.date, names);
    const location = readText(data, "location");
    const target = date && targetOf(names, date, location);
    const hasTarget = target && (target.isInside || target.left >= 0);
    return {
      value: date && { date, location },
      target: hasTarget ? target.palace : null,
    };
  },
  summary: ({ target }, { t }) =>
    target
      ? t("widget_persona_5_royal_calling_summary", {
          name: target[1],
          date: palaceEnd(target),
        })
      : `${t("widget_persona_5_royal_no_target")}. ${t("widget_persona_5_royal_no_heart")}`,
  render: ({ value }, view) => (
    <GameCard view={view} className="p5r--calling">
      <CallingCard value={value} />
    </GameCard>
  ),
});

const AXIS_EDGE_PX = 18;
const AXIS_WIDTH = `100% - ${2 * AXIS_EDGE_PX}px`;
const FOG_SHARE = 0.2;
const DRAWN_PAST_DAYS = 4;
const LEVEL_GAP_PX = 32;
const LABEL_ROWS = 2;
const LABEL_GAP_PX = 3;
const MAX_THIEVES = 10;
const EMPTY_MONTH_OFFSET = 0.02;
const FOG_RANSOM = "???";

type DatedSlot = SaveSlot & { date: GameDate };

const slotDay = ({ date }: DatedSlot) => yearDay(date.month, date.day);

const axisLeft = (share: number) =>
  `calc(${AXIS_EDGE_PX}px + (${AXIS_WIDTH}) * ${share})`;
const axisWidth = (share: number) => `calc((${AXIS_WIDTH}) * ${share})`;

interface LevelLabel {
  slot: DatedSlot;
  isLow: boolean;
}

function placeLevels(
  slots: readonly DatedSlot[],
  shareOf: (day: number) => number,
  gap: number
): LevelLabel[] {
  const ends: [number, number] = [-1, -1];
  let previous = -1;
  let line = 0;
  return slots.slice(0, -1).flatMap((slot) => {
    if (slot.level === previous) return [];
    previous = slot.level;
    const share = shareOf(slotDay(slot));
    const isFree = (index: number) =>
      ends[index] < 0 || share - ends[index] >= gap;
    const wanted = line;
    line = 1 - line;
    const free = [wanted, 1 - wanted].find(isFree);
    if (free === undefined) return [];
    ends[free] = share;
    return [{ slot, isLow: free === 1 }];
  });
}

function SaveTip({
  slot,
  showsLevel,
}: Readonly<{ slot: DatedSlot; showsLevel: boolean }>) {
  const game = useGame();
  const { say, name, number } = game;
  const { month, day, time } = slot.date;
  return (
    <Tip tone="dark" kind="save">
      <TipDay month={month} day={day} h={34}>
        {time && (
          <span className="p5r-tip__weekday">
            <Sprite
              id={`tmb:${time}`}
              fit={[112, 34]}
              text={timeName(game, time)}
            />
          </span>
        )}
      </TipDay>
      {slot.location && (
        <span className="p5r-tip__place">
          <b>{name(slot.location)}</b>
        </span>
      )}
      <TipLines
        lines={[
          showsLevel && [say("level"), `${slot.level}`],
          [say("play_time"), playtimeText(game, slot.seconds)],
          [say("thieves"), `${slot.thieves}/${MAX_THIEVES}`],
          [say("confidants"), `${slot.confidants}`],
          slot.money !== null && ["¥", number(slot.money)],
        ]}
      />
    </Tip>
  );
}

function NoJourney() {
  const { say } = useGame();
  return (
    <div className="p5r-journey p5r-journey--empty">
      <i className="p5r-journey__lines" />
      <div className="p5r-journey__title">
        <Ransom size={20}>{say("journey")}</Ransom>
      </div>
      <div className="p5r-journey__axis" />
      {SCHOOL_MONTHS.map((month, index) => (
        <span
          key={month}
          className="p5r-journey__month"
          style={{
            left: axisLeft(index / SCHOOL_MONTHS.length + EMPTY_MONTH_OFFSET),
          }}
        >
          {month}
        </span>
      ))}
      <Sprite id="van" fit={[74, 50]} className="p5r-journey__van" />
      <Sprite id="cat" fit={[50, 39]} className="p5r-journey__cat" />
      <Banner>{say("no_saves")}</Banner>
    </div>
  );
}

function JourneyCard({ slots }: Readonly<{ slots: readonly DatedSlot[] }>) {
  const { box, names, name, say } = useGame();
  const last = slots.at(-1);
  if (!last) return <NoJourney />;
  const today = slotDay(last);
  const nextMonth = last.date.month === 12 ? 1 : last.date.month + 1;
  const afterNext = SCHOOL_MONTHS[SCHOOL_MONTHS.indexOf(nextMonth) + 1] ?? null;
  const isLastMonth = nextMonth === SCHOOL_MONTHS[0] || afterNext === null;
  const horizon = isLastMonth ? YEAR_DAYS : yearDay(afterNext, 1);
  const fog = horizon < YEAR_DAYS ? FOG_SHARE : 0;
  const shareOf = (day: number) =>
    (Math.min(day, horizon) * (1 - fog)) / horizon;
  const seen = names.palaces.filter((palace) => opensOn(palace) <= today);
  const hidden = names.palaces.length - seen.length;
  const axisPx = box.w - 2 * AXIS_EDGE_PX;
  const levels = placeLevels(slots, shareOf, LEVEL_GAP_PX / axisPx);
  const labelRoom = (index: number) => {
    const next = seen[index + LABEL_ROWS];
    if (!next) return undefined;
    const share = shareOf(opensOn(next)) - shareOf(opensOn(seen[index]));
    return share * axisPx - LABEL_GAP_PX;
  };
  return (
    <div className="p5r-journey">
      <i className="p5r-journey__lines" />
      <div className="p5r-journey__title">
        <Ransom size={20}>{say("journey")}</Ransom>
        <small>{say("save_slots", { count: slots.length })}</small>
      </div>
      {seen.map((palace, index) => {
        const start = opensOn(palace);
        const end = endsOn(palace);
        const drawnEnd = Math.min(end, today + DRAWN_PAST_DAYS, horizon);
        const openText = palaceStart(palace);
        const endText = palaceEnd(palace);
        return (
          <TipHost
            key={palace[0]}
            className={cn("p5r-journey__palace", {
              "is-done": end <= today,
            })}
            style={{
              left: axisLeft(shareOf(start)),
              width: axisWidth(shareOf(drawnEnd) - shareOf(start - 1)),
              ...vars({ "--i": index }),
            }}
          >
            <span
              className={cn("p5r-journey__ruler", {
                "is-low": index % LABEL_ROWS,
              })}
              style={{ maxWidth: labelRoom(index) }}
            >
              {name(palace[0])}
            </span>
            <PalaceTip palace={palace} dates={`${openText} – ${endText}`} />
          </TipHost>
        );
      })}
      <div className="p5r-journey__axis" />
      <div
        className="p5r-journey__progress"
        style={{ width: axisWidth(shareOf(today)) }}
      />
      {SCHOOL_MONTHS.filter((month) => yearDay(month, 1) < horizon).map(
        (month) => (
          <span
            key={month}
            className="p5r-journey__month"
            style={{ left: axisLeft(shareOf(yearDay(month, 1))) }}
          >
            {month}
          </span>
        )
      )}
      {slots.map((slot, index) => {
        const left = axisLeft(shareOf(slotDay(slot)));
        const isLast = slot === last;
        return (
          <TipHost
            as="span"
            key={slot.slot}
            className={cn({
              "p5r-journey__star": isLast,
              "p5r-journey__save": !isLast,
            })}
            style={{ left, ...vars({ "--d": index }) }}
          >
            {isLast && (
              <svg viewBox="-1.2 -1.2 2.4 2.4" aria-hidden="true">
                <path d={STAR_PATH} />
              </svg>
            )}
            <SaveTip
              slot={slot}
              showsLevel={!isLast && !levels.some((item) => item.slot === slot)}
            />
          </TipHost>
        );
      })}
      {levels.map(({ slot, isLow }) => (
        <span
          key={slot.slot}
          className={cn("p5r-journey__level", { "is-low": isLow })}
          style={{ left: axisLeft(shareOf(slotDay(slot))) }}
        >
          {say("level_short", { level: slot.level })}
        </span>
      ))}
      {fog > 0 && (
        <div className="p5r-journey__fog" style={{ left: axisLeft(1 - fog) }}>
          <b>
            <Ransom size={22}>{FOG_RANSOM}</Ransom>
          </b>
          <i>
            {hidden ? say("more_ahead", { count: hidden }) : say("keep_going")}
          </i>
        </div>
      )}
      <span className="p5r-journey__current">
        <Sprite
          id={`day:${last.date.day}`}
          fit={[28, 22]}
          text={`${last.date.day}`}
        />
        <b>{say("level_short", { level: last.level })}</b>
      </span>
    </div>
  );
}

function PalaceTip({
  palace,
  dates,
}: Readonly<{ palace: Palace; dates: string }>) {
  const { name, say, isTranslated } = useGame();
  return (
    <Tip tone="red" kind="palace">
      <TipTitle>{name(palace[1])}</TipTitle>
      <TipLines
        lines={[
          [say("sin"), palace[isTranslated ? 3 : 2]],
          [say("window"), dates],
        ]}
      />
    </Tip>
  );
}

export const Persona5RoyalJourneyWidget = persona5RoyalWidget({
  type: "g_persona_5_royal_journey",
  needsNames: true,
  hasControls: true,
  read: (data, names) =>
    readSlots(data.slots, names)
      .filter((slot): slot is DatedSlot => slot.date !== null)
      .sort((a, b) => slotDay(a) - slotDay(b) || a.seconds - b.seconds),
  summary: (slots, { t }) => {
    const last = slots.at(-1);
    if (!last) return t("widget_persona_5_royal_no_saves");
    return t("widget_persona_5_royal_journey_summary", {
      count: slots.length,
      day: playedDay(last.date),
      date: monthDay(last.date),
      level: last.level,
      ...hoursAndMinutes(last.seconds),
    });
  },
  render: (slots, view) => (
    <GameCard view={view} className="p5r--journey">
      <JourneyCard slots={slots} />
    </GameCard>
  ),
});
