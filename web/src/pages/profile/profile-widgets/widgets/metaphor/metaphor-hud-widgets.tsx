import type { CSSProperties } from "react";
import cn from "classnames";
import {
  amount,
  readArchetype,
  readDay,
  readText,
  readVirtues,
  readVitals,
  type SaveDay,
  VIRTUE_ICONS,
  type Virtue,
} from "./metaphor-data";
import {
  Boil,
  digitsAspect,
  Digits,
  FitSprite,
  Grain,
  hostProps,
  Sprite,
  spriteSize,
  EmptyPlate,
} from "./metaphor-parts";
import { Bar, Meter, RankValue, TipCard, VitalsRow } from "./metaphor-tips";
import {
  dayIndexOf,
  DIFFICULTIES,
  monthDay,
  pick,
  playTime,
  saveWords,
  TIMES_OF_DAY,
  two,
  WEEKDAYS,
  wordAt,
  type MetaphorView,
} from "./metaphor-view";
import { WIDE_WIDTH, MID_WIDTH, PAIR_WIDTH } from "./metaphor-view";
import { metaphorWidget } from "./metaphor-widget";

const readCamp = (data: Record<string, unknown>) => ({
  ...readVitals(data),
  name: readText(data, "name"),
  seconds: amount(data, "playTimeSeconds"),
  difficulty: readText(data, "difficulty"),
  money: amount(data, "money"),
  mag: amount(data, "mag"),
  archetype: readArchetype(data.archetype),
});

type Camp = ReturnType<typeof readCamp>;

function CampFace({ view, h }: Readonly<{ view: MetaphorView; h: number }>) {
  const zoom = h / 300;
  const [left, top, width, height] = view.data.eye.map(
    (value) => +(value * zoom).toFixed(1)
  );
  return (
    <span className="mf-cface">
      <Boil
        view={view}
        keys={["top", "fa2", "fa3"]}
        h={h}
        className="mf-fbl"
        seconds={0.15}
      />
      <span className="mf-ceye" style={{ left, top, width, height }}>
        <span className="mf-eo">
          <Boil
            view={view}
            keys={["ey:01", "ey:01_02", "ey:01_03"]}
            h={height}
            seconds={0.15}
          />
        </span>
        <Sprite view={view} id="ey:02" h={height} className="mf-eb mf-eb2" />
        <Sprite view={view} id="ey:03" h={height} className="mf-eb mf-eb3" />
      </span>
    </span>
  );
}

function campCard(camp: Camp, view: MetaphorView) {
  const { archetype } = camp;
  const name = archetype ? pick(view, view.data.archetypes[archetype.id]) : "";
  const difficulty = wordAt(saveWords(view).df, DIFFICULTIES, camp.difficulty);
  const money = view.t("widget_metaphor_money");
  const faceHeight = { v21: 126, v31: 150, v41: 152 }[view.variant] ?? 150;
  return (
    <div
      className={cn("mf-tl mf-camp mf-bgp mf-host", `mf-${view.variant}`)}
      {...hostProps(view, camp.name || name)}
    >
      <Grain />
      <Boil view={view} h={190} className="mf-cbr" />
      <Sprite view={view} id="br:d4" h={120} className="mf-scr mf-cs1" />
      <CampFace view={view} h={faceHeight} />
      <div className="mf-cwho">
        <div className="mf-cnm">{camp.name}</div>
        <div className="mf-clv">
          <Sprite view={view} id="l:lv" h={14} />
          <Digits view={view} value={camp.level} set="rn" h={30} />
          <span className="mf-cpt">
            <i>{view.t("widget_metaphor_playtime")}</i>
            <b>{playTime(camp.seconds)}</b>
          </span>
          {difficulty && (
            <span className="mf-cpt">
              <i>{view.t("widget_metaphor_difficulty")}</i>
              <b data-mw={104}>{difficulty}</b>
            </span>
          )}
        </div>
      </div>
      <div className="mf-cmx">
        {[
          ["cmon", camp.money, money],
          ["cmag", camp.mag, "MAG"],
        ].map(([icon, value, label]) => (
          <span
            key={icon}
            role="img"
            aria-label={`${label} ${view.number(Number(value))}`}
          >
            <Sprite view={view} id={String(icon)} h={14} />
            <b>{view.number(Number(value))}</b>
          </span>
        ))}
      </div>
      <div className="mf-hud">
        {archetype && (
          <span className="mf-hem">
            <Sprite view={view} id={`a:${archetype.id}`} h={44} />
          </span>
        )}
        <div className="mf-hb">
          <b className="mf-hcl">{name}</b>
          <div className="mf-hr">
            <i className="mf-hl">HP</i>
            <b>{camp.hp}</b>
            <Bar value={camp.hp} max={camp.maxHp} tone="g" />
          </div>
          <div className="mf-hr">
            <i className="mf-hl mf-hl--mp">MP</i>
            <b>{camp.mp}</b>
            <Bar value={camp.mp} max={camp.maxMp} tone="b" />
          </div>
        </div>
      </div>
      <TipCard
        view={view}
        kind={archetype ? "mf-ka" : undefined}
        title={name || camp.name}
        value={
          archetype && <RankValue view={view} rank={archetype.rank} max={20} />
        }
        art={
          archetype && <Sprite view={view} id={`a:${archetype.id}`} h={150} />
        }
      >
        <VitalsRow vitals={camp} />
        {archetype && (
          <span className="mf-p">
            {pick(view, view.data.archetypeHelp[archetype.id])}
          </span>
        )}
      </TipCard>
    </div>
  );
}

const campVariant = (size: { w: number }, width: number) => {
  if (size.w === 4 && width >= WIDE_WIDTH)
    return { name: "v41", w: 708, h: 168 };
  if (size.w >= 3 && width >= MID_WIDTH) return { name: "v31", w: 528, h: 168 };
  return { name: "v21", w: 348, h: 168 };
};

export const MetaphorCampWidget = metaphorWidget({
  type: "g_metaphor_camp",
  variant: campVariant,
  read: readCamp,
  summary: (camp, view) =>
    view.t("widget_metaphor_camp_summary", {
      name: camp.name,
      level: camp.level,
      time: playTime(camp.seconds),
      money: view.number(camp.money),
      mag: view.number(camp.mag),
    }),
  render: campCard,
});

function dayEvents(view: MetaphorView, date: SaveDay) {
  const { days, events, ranges } = view.data;
  const index = (month: number, day: number) => dayIndexOf(days, month, day);
  const today = date.month ? index(date.month, date.day) : date.dayIndex;
  const current = new Set<string>();
  events.forEach(([month, day, en, pt]) => {
    if (month === date.month && day === date.day) {
      current.add(pick(view, [en, pt]));
    }
  });
  ranges.forEach(([month, day, endMonth, endDay, en, pt]) => {
    if (today >= index(month, day) && today <= index(endMonth, endDay)) {
      current.add(pick(view, [en, pt]));
    }
  });
  const next = events
    .filter(([month, day]) => month >= 6 && index(month, day) > today)
    .sort((a, b) => index(a[0], a[1]) - index(b[0], b[1]))[0];
  return {
    current: [...current],
    next: next
      ? {
          date: monthDay(view, next[0], next[1]),
          name: pick(view, [next[2], next[3]]),
        }
      : null,
  };
}

const EventRow = ({
  view,
  date,
  name,
}: Readonly<{ view: MetaphorView; date?: string; name: string }>) => (
  <span className={cn("mf-cev", { "mf-nx": date })}>
    <Sprite view={view} id="ce:event" h={14} />
    {date && <b>{date}</b>}
    <span>{name}</span>
  </span>
);

function FieldDate({
  view,
  date,
}: Readonly<{ view: MetaphorView; date: SaveDay }>) {
  const words = saveWords(view);
  const day = two(date.day);
  const aspect = (id: string) => {
    const size = spriteSize(view, id);
    return size ? size.w / size.h : 0;
  };
  const width =
    digitsAspect(view, day, "fd") * 40 + aspect(`fm:${date.month}`) * 23 + 5;
  const zoom = Math.min(1, 150 / width);
  const number = (
    <span className="mf-dbd">
      <Digits view={view} value={day} set="fd" h={+(40 * zoom).toFixed(1)} />
    </span>
  );
  const month = (
    <span className="mf-dbm">
      <Sprite view={view} id={`fm:${date.month}`} h={+(23 * zoom).toFixed(1)} />
    </span>
  );
  const slash = (
    <span className="mf-dsl">
      <Sprite view={view} id="wx:sl" h={30} />
    </span>
  );
  const weekday = wordAt(words.wd, WEEKDAYS, date.weekday);
  const time = wordAt(words.tm, TIMES_OF_DAY, date.timeOfDay);
  return (
    <div className="mf-dhd">
      <span className="mf-dci">
        <Sprite view={view} id="wx:ci" h={88} />
      </span>
      <span className="mf-dvl">
        <Sprite view={view} id="wx:vl" h={188} />
      </span>
      <span className="mf-dhl">
        <Sprite view={view} id="wx:ln" h={9} />
      </span>
      <span className="mf-dhl mf-d2">
        <Sprite view={view} id="wx:ln" h={9} />
      </span>
      {date.month > 0 && (
        <div className={cn("mf-dbg", { "mf-m1": !view.isPt })}>
          {view.isPt ? (
            <>
              {number}
              {slash}
              {month}
            </>
          ) : (
            <>
              {month}
              {slash}
              {number}
            </>
          )}
        </div>
      )}
      {weekday && (
        <div className="mf-dpw">
          <span data-mw={80}>{weekday}</span>
        </div>
      )}
      {time && (
        <div className="mf-dpt">
          <span data-mw={84}>{time}</span>
        </div>
      )}
    </div>
  );
}

function dateCard(date: SaveDay, view: MetaphorView) {
  const events = dayEvents(view, date);
  const wide = view.variant === "v21";
  const title = view.t("widget_metaphor_days_in");
  const rows = (list: string[]) => (
    <>
      {list.map((name) => (
        <EventRow key={name} view={view} name={name} />
      ))}
      {events.next && (
        <EventRow view={view} date={events.next.date} name={events.next.name} />
      )}
    </>
  );
  return (
    <div
      className={cn("mf-tl mf-date mf-bgp", {
        "mf-s21 mf-v21": wide,
        "mf-host": !wide,
      })}
      {...(wide ? {} : hostProps(view, title))}
    >
      <Grain />
      <div className={cn({ "mf-zd3": wide })}>
        <FieldDate view={view} date={date} />
      </div>
      {!date.month && (
        <EmptyPlate
          view={view}
          text={view.t("widget_metaphor_story_over")}
          width={wide ? 150 : 130}
        />
      )}
      {wide && (
        <div className="mf-zd0">
          <div className="mf-zd1">
            <i data-mw={96}>{title}</i>
            <Digits view={view} value={date.dayIndex + 1} set="rn" h={24} />
          </div>
          <div className="mf-zd2" data-mh={98}>
            {rows(events.current.slice(0, 2))}
          </div>
        </div>
      )}
      {!wide && (
        <TipCard
          view={view}
          kind="mf-kd"
          title={title}
          value={
            <Digits view={view} value={date.dayIndex + 1} set="rn" h={20} />
          }
        >
          {rows(events.current)}
        </TipCard>
      )}
    </div>
  );
}

export const MetaphorDateWidget = metaphorWidget({
  type: "g_metaphor_date",
  variant: (_size, width) =>
    width >= PAIR_WIDTH
      ? { name: "v21", w: 348, h: 168 }
      : { name: "v11", w: 168, h: 168 },
  read: readDay,
  summary: (date, view) =>
    view.t("widget_metaphor_date_summary", {
      date: date.month ? monthDay(view, date.month, date.day) : "",
      day: date.dayIndex + 1,
    }),
  render: dateCard,
});

const SPIKE_ANGLES = [160, 125, 90, 55, 20].map((a) => (a * Math.PI) / 180);
const CROWN = { cx: 264, cy: 204, rx: 140, ry: 150, base: [74, 58] };

const virtueName = (view: MetaphorView, virtue: string) =>
  view.t(`widget_metaphor_virtue_${virtue}`);

const virtueTitle = (view: MetaphorView, index: number, virtue: Virtue) =>
  pick(view, view.data.titles[index]?.[virtue.rank - 1]) || virtue.title;

function VirtueTip({
  view,
  virtue,
  index,
}: Readonly<{ view: MetaphorView; virtue: Virtue; index: number }>) {
  const thresholds = view.data.thresholds[index] ?? [];
  const titles = view.data.titles[index] ?? [];
  const next = virtue.nextRankAt;
  return (
    <TipCard
      view={view}
      kind="mf-kv"
      title={virtueName(view, virtue.virtue)}
      value={
        <>
          {view.number(virtue.points)}
          {next > 0 && <i className="mf-k6m">/{next}</i>}
        </>
      }
      art={<Sprite view={view} id={`v:${VIRTUE_ICONS[index]}`} h={120} />}
    >
      <Meter
        value={next ? virtue.points : 1}
        from={next ? (thresholds[virtue.rank - 1] ?? 0) : 0}
        to={next || 1}
      />
      <span className="mf-ol">
        {titles.map((title, rank) => (
          <span
            key={title[0]}
            className={cn("mf-li", {
              "mf-ps": rank + 1 < virtue.rank,
              "mf-on": rank + 1 === virtue.rank,
            })}
          >
            <i>{rank + 1}</i>
            <b>{pick(view, title)}</b>
            <em>
              {rank === virtue.rank && next
                ? `+${Math.max(0, next - virtue.points)}`
                : view.number(thresholds[rank] ?? 0)}
            </em>
          </span>
        ))}
      </span>
    </TipCard>
  );
}

function crownOf(virtues: Virtue[]) {
  const { cx, cy, rx, ry, base } = CROWN;
  const points: [number, number][] = [];
  const spikes = virtues.map((virtue, index) => {
    const angle = SPIKE_ANGLES[index];
    const tip: [number, number] = [
      cx + Math.cos(angle) * (base[0] + virtue.rank * 17),
      cy - Math.sin(angle) * (base[1] + virtue.rank * 15),
    ];
    const before = angle + (index === 0 ? 0.36 : 0.3);
    const after = angle - (index === 4 ? 0.36 : 0.3);
    points.push(
      [cx + Math.cos(before) * base[0], cy - Math.sin(before) * base[1]],
      tip,
      [cx + Math.cos(after) * base[0], cy - Math.sin(after) * base[1]]
    );
    const icon: [number, number] = [
      cx + Math.cos(angle) * rx,
      cy - Math.sin(angle) * (index === 2 ? 179 : ry),
    ];
    return { tip, icon };
  });
  return {
    polygon: points
      .map((p) => `${p[0].toFixed(1)},${p[1].toFixed(1)}`)
      .join(" "),
    spikes,
  };
}

function Crown({
  view,
  virtues,
}: Readonly<{ view: MetaphorView; virtues: Virtue[] }>) {
  const { cx, cy, base } = CROWN;
  const crown = crownOf(virtues);
  return (
    <>
      <span className="mf-moon">
        <FitSprite view={view} id="moon" w={240} h={1000} />
      </span>
      <svg
        className="mf-vs"
        width="528"
        height="168"
        viewBox="0 0 528 168"
        aria-hidden="true"
      >
        {[1, 2, 3, 4, 5].map((level) => (
          <ellipse
            key={level}
            cx={cx}
            cy={cy}
            rx={base[0] + level * 17}
            ry={base[1] + level * 15}
            className={cn("mf-rg", { "mf-r5": level === 5 })}
          />
        ))}
        <polygon points={crown.polygon} className="mf-crown" />
        {crown.spikes.map(({ tip, icon }, index) => (
          <g key={index}>
            <line
              x1={tip[0]}
              y1={tip[1]}
              x2={icon[0]}
              y2={icon[1]}
              className="mf-vl"
            />
            <circle cx={tip[0]} cy={tip[1]} r="3" className="mf-vd" />
          </g>
        ))}
      </svg>
    </>
  );
}

function virtuesCard(virtues: Virtue[], view: MetaphorView) {
  const tall = view.variant === "v22";
  const { spikes } = crownOf(virtues);
  const width = tall ? 348 : 528;
  const offset = Math.max(0, (view.box.w - width) / 2);
  return (
    <div className={cn("mf-tl mf-virt mf-bgd", { "mf-v22": tall })}>
      <Grain />
      <div className="mf-stage" style={{ left: offset, width }}>
        <Crown view={view} virtues={virtues} />
        {virtues.map((virtue, index) => {
          const [x, y] = spikes[index].icon.map(Math.round);
          const left = index < 2;
          const name = virtueName(view, virtue.virtue);
          return (
            <div
              key={virtue.virtue}
              className={cn("mf-vi", {
                "mf-lf": left && !tall,
                "mf-host": !tall,
              })}
              style={{ left: x, top: y }}
              {...(tall ? {} : hostProps(view, `${name} ${virtue.rank}`))}
            >
              <span className="mf-vc">
                <Sprite view={view} id="v:base" h={30} className="mf-vb" />
                <Sprite
                  view={view}
                  id={`v:${VIRTUE_ICONS[index]}`}
                  h={26}
                  className="mf-vic"
                />
              </span>
              {!tall && (
                <>
                  <span
                    className="mf-vt"
                    data-mw={Math.floor(left ? x - 34 : 528 - x - 34)}
                  >
                    <Digits view={view} value={virtue.rank} set="rn" h={28} />
                    <span className="mf-vn">
                      <b>{name}</b>
                      <i>{virtueTitle(view, index, virtue)}</i>
                    </span>
                  </span>
                  <VirtueTip view={view} virtue={virtue} index={index} />
                </>
              )}
            </div>
          );
        })}
      </div>
      <span className="mf-lb">{view.t("widget_metaphor_virtues")}</span>
      {tall && (
        <div className="mf-zv0">
          {virtues.map((virtue, index) => (
            <div
              key={virtue.virtue}
              className="mf-zv1 mf-host"
              style={{ "--mf-i": index } as CSSProperties}
              {...hostProps(view, virtueName(view, virtue.virtue))}
            >
              <span className="mf-zvi">
                <Sprite view={view} id={`v:${VIRTUE_ICONS[index]}`} h={22} />
              </span>
              <Digits view={view} value={virtue.rank} set="rn" h={24} />
              <b data-mw={116}>{virtueName(view, virtue.virtue)}</b>
              <i data-mw={112}>{virtueTitle(view, index, virtue)}</i>
              <VirtueTip view={view} virtue={virtue} index={index} />
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

export const MetaphorVirtuesWidget = metaphorWidget({
  type: "g_metaphor_virtues",
  variant: (size) =>
    size.h >= 2
      ? { name: "v22", w: 348, h: 348 }
      : { name: "v31", w: 528, h: 168 },
  read: readVirtues,
  summary: (virtues, view) =>
    virtues
      .map((virtue) => `${virtueName(view, virtue.virtue)} ${virtue.rank}`)
      .join(", "),
  render: virtuesCard,
});
