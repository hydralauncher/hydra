import { useEffect, useRef, useState } from "react";
import cn from "classnames";
import { readFlag, readNum, readOptionalNum } from "../slot-game/raw-read";
import {
  amount,
  dayRow,
  fullName,
  hoursAndMinutes,
  isNight,
  playedDay,
  readDate,
  readDifficulty,
  readText,
  rulerOf,
  targetOf,
  weatherAt,
  isDayOff,
  type GameDate,
} from "./persona-5-royal-data";
import {
  GameCard,
  monthDay,
  palaceEnd,
  timeKey,
  useGame,
} from "./persona-5-royal-game";
import { cardWidth } from "./persona-5-royal-layout";
import {
  CardLabel,
  Digits,
  Figures,
  Ransom,
  ransomSize,
  Sprite,
  useArtUrl,
  vars,
} from "./persona-5-royal-parts";
import { StarWall, STAR_PATH } from "./persona-5-royal-stars";
import { Tip, TipHost, TipLines } from "./persona-5-royal-tips";
import { persona5RoyalWidget } from "./persona-5-royal-widget";

const NAME = { narrow: 180, medium: 190, wide: 230, size: 24 };
const MONEY_SIZES = [
  { above: 8, size: 17 },
  { above: 6, size: 20 },
  { above: 0, size: 23 },
];
const YEN_EXTRA_PX = 9;
const CARD_WALLS = {
  narrow: { w: 240, h: 216, x: 128, y: -24, coverW: 348, coverH: 168 },
  medium: { w: 278, h: 216, x: 274, y: -24, coverW: 528, coverH: 168 },
  wide: { w: 420, h: 216, x: 300, y: -24, coverW: 708, coverH: 168 },
};
const STRIKE_PAUSE_MS = 900;
const SHAKE = {
  share: 0.27,
  duration: 117,
  steps: [
    [22, -8],
    [0, 18],
    [26, 12],
    [-20, -14],
    [14, -20],
    [-24, 8],
    [10, 14],
  ],
};
const HAND_ENTERS_MS = 552;
const HAND_STRIKES_MS = 264;
const SUNDAY = "Sun";
const WEATHER_TURNS: Readonly<Record<string, number>> = { sun: -16, cloud: 4 };
const DAYS_IN_GAME = 349;
const URGENT_DAYS = 3;
const STICKER = {
  spread: 50,
  turn: -12.5,
  timeTurn: -22.4,
  weekdayRoom: 196,
  timeRoom: 118,
  weekdayLeft: 99,
  weekdayTop: { long: 104, short: 106 },
  timeRight: 131,
  timeTop: 168,
  timeLeft: 76,
  month: {
    late: [66, 77, 0],
    longDay: [73, 78, 0],
    shortDay: [73, 75, 4],
  },
  firstDigit: [122, 66],
  onlyDigit: [147, 67, 5],
  weatherBox: { long: [240, 45, 0], short: [231, 43, 0] },
  weather: { long: 244, short: 234, top: 45 },
} as const;
const LAST_ONE_DIGIT_MONTH = 9;
const SPARKS = [
  { left: 96, top: 44, size: 22, wait: 0 },
  { left: 120, top: 30, size: 14, wait: 0.08 },
  { left: 70, top: 58, size: 16, wait: 0.16 },
];
const COUNT_TILT_DEGREES = [-13, -7];
const COUNT_DIGIT_PX = 17;

interface CardData {
  name: string;
  team: string;
  seconds: number;
  money: number;
  level: number;
  difficulty: string;
}

const prefersStill = () =>
  window.matchMedia("(prefers-reduced-motion: reduce)").matches;

function JokerPose({ strikes }: Readonly<{ strikes: number }>) {
  const ref = useRef<HTMLDivElement>(null);
  const frames = useArtUrl("jkf");
  const body = useArtUrl("jkb");
  const left = useArtUrl("jkl");
  const right = useArtUrl("jkr");

  useEffect(() => {
    if (prefersStill()) return;
    const timer = window.setTimeout(
      () => {
        ref.current?.parentElement?.animate(
          [
            ...SHAKE.steps.map(([x, y]) => ({
              translate: `${x * SHAKE.share}px ${y * SHAKE.share}px`,
              easing: "steps(1, end)",
            })),
            { translate: "0 0" },
          ],
          { duration: SHAKE.duration }
        );
      },
      strikes ? HAND_STRIKES_MS : HAND_ENTERS_MS
    );
    return () => window.clearTimeout(timer);
  }, [strikes]);

  return (
    <div
      ref={ref}
      key={strikes}
      className={cn("p5r-phantom__joker is-entering", {
        "is-striking": strikes > 0,
      })}
    >
      <i className="p5r-phantom__frames" style={{ backgroundImage: frames }} />
      <span className="p5r-phantom__pose">
        <i className="p5r-phantom__body" style={{ backgroundImage: body }} />
        <span className="p5r-phantom__left">
          <i style={{ backgroundImage: left }} />
        </span>
        <span className="p5r-phantom__right">
          <i style={{ backgroundImage: right }} />
        </span>
      </span>
    </div>
  );
}

function PhantomCard({ value }: Readonly<{ value: CardData }>) {
  const { box, say, number } = useGame();
  const [strikes, setStrikes] = useState(0);
  const lastStrike = useRef(performance.now());
  const size = cardWidth(box.w);
  const { hours, minutes } = hoursAndMinutes(value.seconds);
  const money = number(value.money);
  const moneySize =
    MONEY_SIZES.find(({ above }) => money.length > above)?.size ?? 0;
  const strike = () => {
    const now = performance.now();
    if (now - lastStrike.current < STRIKE_PAUSE_MS || prefersStill()) return;
    lastStrike.current = now;
    setStrikes((count) => count + 1);
  };
  return (
    <div
      className={cn("p5r-phantom", `p5r-phantom--${size}`)}
      onPointerEnter={strike}
    >
      <i className="p5r-phantom__band" />
      <i className="p5r-phantom__shard">
        <StarWall {...CARD_WALLS[size]} />
      </i>
      <JokerPose strikes={strikes} />
      <div className="p5r-phantom__who">
        {value.name && (
          <div className="p5r-phantom__name">
            <Ransom size={ransomSize(value.name, NAME[size], NAME.size)}>
              {value.name}
            </Ransom>
          </div>
        )}
        <div className="p5r-phantom__group">
          {value.team || say("phantom_thieves")}
        </div>
      </div>
      <div className="p5r-phantom__stats">
        <div className="p5r-phantom__time">
          <span>
            <Digits value={hours} set="dg" h={30} />
            <i>{say("hour_mark")}</i>
            <Digits value={minutes} set="dg" h={30} />
            <i>{say("minute_mark")}</i>
          </span>
        </div>
        <div className="p5r-phantom__money">
          <Sprite id="yen" h={moneySize + YEN_EXTRA_PX} text="¥" />
          <Figures value={money} h={moneySize} />
        </div>
      </div>
      <div className="p5r-phantom__level">
        <b>{say("level_mark")}</b>
        <Digits value={value.level} set="dg" h={36} />
        {value.difficulty && (
          <span className="p5r-phantom__difficulty">
            <Sprite
              id={`diff:${value.difficulty}`}
              fit={[96, 22]}
              text={say(`difficulty_${value.difficulty.toLowerCase()}`)}
            />
          </span>
        )}
      </div>
    </div>
  );
}

export const Persona5RoyalCardWidget = persona5RoyalWidget({
  type: "g_persona_5_royal_card",
  needsNames: true,
  read: (data): CardData => ({
    name: fullName(data),
    team: readText(data, "teamName"),
    seconds: readNum(data, "playTimeSeconds"),
    money: amount(readOptionalNum(data, "money")) ?? 0,
    level: readNum(data, "level"),
    difficulty: readDifficulty(data),
  }),
  summary: ({ name, team, seconds, money, level, difficulty }, text) =>
    text.t("widget_persona_5_royal_card_summary", {
      name,
      team: team || text.t("widget_persona_5_royal_phantom_thieves"),
      level,
      difficulty: difficulty
        ? text.t(
            `widget_persona_5_royal_difficulty_${difficulty.toLowerCase()}`
          )
        : "–",
      money: text.number(money),
      ...hoursAndMinutes(seconds),
    }),
  render: (value, view) => (
    <GameCard view={view} className="p5r--card">
      <PhantomCard value={value} />
    </GameCard>
  ),
});

type Offset = readonly [x: number, y: number];

const offsetAt = (
  offsets: readonly number[] | undefined,
  index: number
): Offset => [offsets?.[index] ?? 0, offsets?.[index + 1] ?? 0];

function StickerPiece({
  id,
  at: [x, y, turn],
  order,
  offset = [0, 0],
  shrink = 1,
  text,
}: Readonly<{
  id: string;
  at: readonly [x: number, y: number, turn: number];
  order: number;
  offset?: Offset;
  shrink?: number;
  text?: string;
}>) {
  const { names, sprite } = useGame();
  const rect = sprite(id);
  if (!rect) return null;
  const share = names.hud.scale * shrink;
  const w = rect[3] * share;
  const h = rect[4] * share;
  return (
    <span
      className="p5r-date__piece"
      style={{
        left: x - w / 2,
        top: y - h / 2,
        transform: `rotate(${turn}deg) translate(${offset[0] * shrink}px, ${offset[1] * shrink}px)`,
        ...vars({ "--k": order }),
      }}
    >
      <Sprite id={id} w={w} h={h} text={text} />
    </span>
  );
}

function DateSticker({
  date,
  weather,
}: Readonly<{ date: GameDate; weather: string }>) {
  const { names, table, sprite, isTranslated, say } = useGame();
  const { month, day, weekday, time } = date;
  const { hud, holidays } = names;
  const days = Array.from(String(day));
  const isLong = days.length > 1;
  const isRed = weekday === SUNDAY || holidays.includes(monthDay(date));
  const widthOf = (id: string) => (sprite(id)?.[3] ?? 0) * hud.scale;

  const weekdayW = widthOf(`hwo:${weekday}`);
  const weekdayShrink = isTranslated
    ? Math.min(1, STICKER.weekdayRoom / weekdayW)
    : 1;
  const weekdayX = isTranslated
    ? STICKER.weekdayLeft + (weekdayW * weekdayShrink) / 2
    : (hud.weekdayX[weekday] ?? 0);
  const length = isLong ? "long" : "short";
  const weekdayAt = [
    weekdayX,
    STICKER.weekdayTop[length],
    STICKER.turn,
  ] as const;
  const weekdayOffsets =
    table.hud?.[`w${weekday}`] ?? hud.offsets[`w${weekday}`];

  const timeW = time ? widthOf(`htm:${time}`) : 0;
  const timeShrink = isTranslated ? Math.min(1, STICKER.timeRoom / timeW) : 1;
  const [timeX, timeY] = isTranslated
    ? [STICKER.timeRight - (timeW * timeShrink) / 2, STICKER.timeTop]
    : (hud.time[time ?? ""] ?? [STICKER.timeLeft, STICKER.timeTop]);

  let monthAt: readonly [number, number, number] = STICKER.month.shortDay;
  if (month > LAST_ONE_DIGIT_MONTH) monthAt = STICKER.month.late;
  else if (isLong) monthAt = STICKER.month.longDay;
  const [digitX, digitY] = STICKER.firstDigit;
  const dayAt = (index: number) =>
    isLong
      ? ([digitX + index * STICKER.spread, digitY, 0] as const)
      : STICKER.onlyDigit;
  const weatherTurn = WEATHER_TURNS[weather] ?? 0;

  const layer = (
    monthSet: string,
    daySet: string,
    weekSet: string,
    index: number
  ) => (
    <>
      <StickerPiece
        id={`${monthSet}:${month}`}
        text={index < 0 ? `${month}` : undefined}
        at={monthAt}
        order={0}
        offset={
          index < 0 ? undefined : offsetAt(hud.offsets[`m${month}`], index)
        }
      />
      {days.map((digit, place) => (
        <StickerPiece
          key={place}
          id={`${daySet}:${digit}`}
          text={index < 0 ? digit : undefined}
          at={dayAt(place)}
          order={place + 1}
          offset={
            index < 0 ? undefined : offsetAt(hud.offsets[`d${digit}`], index)
          }
        />
      ))}
      <StickerPiece
        id={`${weekSet}:${weekday}`}
        text={index < 0 ? say(`weekday_${weekday.toLowerCase()}`) : undefined}
        at={weekdayAt}
        order={4}
        shrink={weekdayShrink}
        offset={index < 0 ? undefined : offsetAt(weekdayOffsets, index)}
      />
    </>
  );

  return (
    <div className="p5r-date__sticker">
      <StickerPiece id="hbx" at={STICKER.weatherBox[length]} order={3} />
      {weather && (
        <StickerPiece
          id={`hwx:${weather}`}
          at={[STICKER.weather[length], STICKER.weather.top, weatherTurn]}
          order={3}
        />
      )}
      {layer("hmo", "hdo", "hwo", -1)}
      {layer("hmi", "hdi", "hwi", 0)}
      {layer("hmg", "hdg", isRed ? "hwr" : "hwg", 2)}
      {time && (
        <StickerPiece
          id={`htm:${time}`}
          text={say(timeKey(time))}
          at={[timeX, timeY, STICKER.timeTurn]}
          order={5}
          shrink={timeShrink}
        />
      )}
    </div>
  );
}

interface DateData {
  date: GameDate;
  location: string;
  deadline: string | null;
}

function DateCard({
  value: { date, location, deadline },
}: Readonly<{ value: DateData }>) {
  const { names, table, name, say, box } = useGame();
  const row = dayRow(names, date.month, date.day);
  const weather = weatherAt(row, date.time);
  const { palace, left } = targetOf(names, date, location);
  const city = useArtUrl(
    `${isNight(date.time) ? "n8" : "d8"}_${weather || "sun"}`
  );
  const isHeist = palace[0] !== "Mementos";
  return (
    <TipHost
      className={cn("p5r-date", {
        "p5r-date--wide": cardWidth(box.w) !== "narrow",
      })}
      style={{ backgroundImage: city }}
    >
      <i className="p5r-date__shade" />
      <DateSticker date={date} weather={weather} />
      {deadline !== null && (
        <div
          className={cn("p5r-date__deadline", {
            "is-urgent": left <= URGENT_DAYS,
          })}
        >
          <div className="p5r-date__count">
            <span>
              <i>{say("days_until")}</i>
              <b>{`${table.phrases.deadlines[palace[0]] ?? say("deadline")}:`}</b>
            </span>
            <em>
              {Array.from(String(left)).map((digit, index) => (
                <u
                  key={index}
                  style={vars({ "--r": `${COUNT_TILT_DEGREES[index % 2]}deg` })}
                >
                  <Sprite
                    id={`hdg:${digit}`}
                    h={COUNT_DIGIT_PX}
                    tint="#0a0a0a"
                    text={digit}
                  />
                </u>
              ))}
            </em>
          </div>
          <div className="p5r-date__heart">
            {isHeist
              ? table.phrases.heart.replace("{name}", name(rulerOf(palace)))
              : name(palace[0])}
          </div>
        </div>
      )}
      <Tip tone="dark" kind="date">
        {location && (
          <span className="p5r-tip__place">
            <svg viewBox="0 0 20 24" aria-hidden="true">
              <path
                d="M10 0C4 0 0 4 0 9.6 0 16 10 24 10 24S20 16 20 9.6C20 4 16 0 10 0Z"
                fill="#e5191c"
              />
              <path
                d={STAR_PATH}
                fill="#fff"
                transform="translate(10 10) scale(6)"
              />
            </svg>
            <b>{name(location)}</b>
          </span>
        )}
        <TipLines
          lines={[
            [say("day_of_year"), `${playedDay(date)} / ${DAYS_IN_GAME}`],
            isDayOff(row) && [say("school"), say("day_off")],
            deadline !== null && [say("deadline"), deadline],
          ]}
        />
      </Tip>
    </TipHost>
  );
}

export const Persona5RoyalDateWidget = persona5RoyalWidget({
  type: "g_persona_5_royal_date",
  needsNames: true,
  hasControls: true,
  read: (data, names): DateData | null => {
    const date = readDate(data.date, names);
    if (!date) return null;
    const location = readText(data, "location");
    const { palace, left } = targetOf(names, date, location);
    return { date, location, deadline: left >= 0 ? palaceEnd(palace) : null };
  },
  summary: ({ date, deadline }, { t }) =>
    t("widget_persona_5_royal_date_summary", {
      date: monthDay(date),
      time: date.time ? t(`widget_persona_5_royal_${timeKey(date.time)}`) : "–",
      deadline: deadline
        ? `${t("widget_persona_5_royal_deadline")}: ${deadline}.`
        : "",
    }),
  render: (value, view) => (
    <GameCard view={view} className="p5r--date">
      <DateCard value={value} />
    </GameCard>
  ),
});

interface PlaytimeData {
  seconds: number;
  date: GameDate | null;
}

function PlaytimeCard({
  value: { seconds, date },
}: Readonly<{ value: PlaytimeData }>) {
  const { say, table } = useGame();
  const { hours, minutes } = hoursAndMinutes(seconds);
  const perDay = date
    ? hoursAndMinutes(seconds / Math.max(1, playedDay(date)))
    : null;
  return (
    <TipHost className="p5r-time" isActive={perDay !== null}>
      <Sprite id="hat" h={70} className="p5r-time__hat" />
      <Sprite id="chibi" h={104} className="p5r-time__joker" />
      <div className="p5r-time__logo">
        <Sprite id="tyt" w={120} />
      </div>
      {SPARKS.map(({ left, top, size, wait }) => (
        <Sprite
          key={left}
          id="spark"
          h={size}
          className="p5r-time__spark"
          style={{ left, top, transitionDelay: `${wait}s` }}
        />
      ))}
      <div className="p5r-time__hours">
        {hours}
        <small>{say("hour_mark")}</small> {minutes}
        <small>{say("minute_mark")}</small>
      </div>
      <div className="p5r-time__caption">{table.phrases.takeYourTime}</div>
      {perDay && (
        <Tip tone="dark" kind="time">
          <span className="p5r-tip__figure">
            {perDay.hours > 0 && (
              <>
                {perDay.hours}
                <small>{say("hour_mark")}</small>{" "}
              </>
            )}
            {perDay.hours > 0 ? perDay.minutes : Number(perDay.minutes)}
            <small>{say("minute_mark")}</small>
          </span>
          <p>{say("time_per_day")}</p>
        </Tip>
      )}
    </TipHost>
  );
}

export const Persona5RoyalPlaytimeWidget = persona5RoyalWidget({
  type: "g_persona_5_royal_playtime",
  needsNames: true,
  hasControls: true,
  read: (data, names): PlaytimeData => ({
    seconds: readNum(data, "playTimeSeconds"),
    date: readDate(data.date, names),
  }),
  summary: ({ seconds }, { t }) =>
    t("widget_persona_5_royal_playtime_summary", hoursAndMinutes(seconds)),
  render: (value, view) => (
    <GameCard view={view} className="p5r--playtime">
      <PlaytimeCard value={value} />
    </GameCard>
  ),
});

interface RunData {
  cycle: number;
  isCleared: boolean;
  difficulty: string;
}

function RunCard({
  value: { cycle, isCleared, difficulty },
}: Readonly<{ value: RunData }>) {
  const { say } = useGame();
  return (
    <div className={cn("p5r-run", { "p5r-run--cleared": isCleared })}>
      <CardLabel>{say("run")}</CardLabel>
      <div className="p5r-run__showtime">
        <Sprite id="showtime" fit={[118, 38]} />
      </div>
      <div className="p5r-run__cycle">
        <small>{say(cycle ? "new_game_plus" : "run")}</small>
        {cycle || 1}
      </div>
      {difficulty && (
        <div className="p5r-run__difficulty">
          <Sprite
            id={`diff:${difficulty}`}
            fit={[104, 26]}
            className="p5r-sprite--inverted"
            text={say(`difficulty_${difficulty.toLowerCase()}`)}
          />
        </div>
      )}
      <Sprite id="done" h={70} className="p5r-run__done" />
    </div>
  );
}

export const Persona5RoyalRunWidget = persona5RoyalWidget({
  type: "g_persona_5_royal_run",
  needsNames: true,
  read: (data): RunData => ({
    cycle: readNum(data, "newGamePlus"),
    isCleared: readFlag(data, "cleared"),
    difficulty: readDifficulty(data),
  }),
  summary: ({ cycle, isCleared, difficulty }, { t }) =>
    t(`widget_persona_5_royal_run_summary${isCleared ? "_cleared" : ""}`, {
      run: cycle + 1,
      difficulty: difficulty
        ? t(`widget_persona_5_royal_difficulty_${difficulty.toLowerCase()}`)
        : "–",
    }),
  render: (value, view) => (
    <GameCard view={view} className="p5r--run">
      <RunCard value={value} />
    </GameCard>
  ),
});
