import {
  useContext,
  useState,
  type CSSProperties,
  type PointerEvent,
} from "react";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import { num, readVehicle, str, type Vehicle } from "./cyberpunk-data";
import { Frame, Img, Title, cssUrl, useCell } from "./cyberpunk-parts";
import { cyberpunkWidget, type CyberpunkView } from "./cyberpunk-widget";

const TAROT = [
  "fool01",
  "magician",
  "highpriestess",
  "empress",
  "emperor",
  "hierophant",
  "lovers",
  "chariot",
  "strength",
  "hermit",
  "wheeloffortune",
  "justice",
  "hangman",
  "death",
  "temperance",
  "devil",
  "tower",
  "star",
  "moon",
  "sun",
  "judgement",
  "world",
];
const CARD_RATIO = 334 / 666;

function CardFace({
  view,
  index,
  name,
}: Readonly<{ view: CyberpunkView; index: number; name: string }>) {
  const id = `tarot/${TAROT[index]}`;
  if (view.art.item(id)) return <Img view={view} id={id} alt={name} />;
  return <span className="cp-card-label">{name}</span>;
}

function Card({
  view,
  index,
  scanned,
  width,
  onPick,
}: Readonly<{
  view: CyberpunkView;
  index: number;
  scanned: number;
  width: number;
  onPick?: (index: number) => void;
}>) {
  const { t } = view.text;
  const complete = scanned >= TAROT.length;
  const found = index < scanned;
  const name = t(`widget_cyberpunk_tarot_${TAROT[index]}`);
  let title = t("widget_cyberpunk_tarot_missing");
  if (found) title = complete ? name : t("widget_cyberpunk_tarot_scanned");
  const className = cn("cd", {
    no: !found,
    "cp-card-back": found && !complete,
  });
  const style = {
    width,
    "--cw": `${width}px`,
    flex: "none",
  } as CSSProperties;
  const face = found && complete && (
    <CardFace view={view} index={index} name={name} />
  );
  if (!onPick || !found) {
    return (
      <span className={className} title={title} style={style}>
        {face}
      </span>
    );
  }
  return (
    <button
      type="button"
      className={className}
      title={title}
      aria-label={title}
      style={style}
      onPointerEnter={() => onPick(index)}
      onFocus={() => onPick(index)}
      onClick={() => onPick(index)}
    >
      {face}
    </button>
  );
}

function TarotBody({
  view,
  scanned,
}: Readonly<{ view: CyberpunkView; scanned: number }>) {
  const { w, h } = useCell();
  const { t } = view.text;
  const complete = scanned >= TAROT.length;
  const [picked, setPicked] = useState<number | null>(null);
  const shown = picked ?? (complete ? TAROT.indexOf("chariot") : 0);
  const head = (
    <div className="cp-head">
      <Title size={18}>{t("widget_cyberpunk_major_arcana")}</Title>
      <span className="rl" />
      <span className="cn n cp-total">
        {scanned}
        <small> / {TAROT.length}</small>
      </span>
    </div>
  );
  if (h === 1) {
    const width = 60;
    const run = TAROT.map((card, index) => (
      <Card
        key={card}
        view={view}
        index={index}
        scanned={scanned}
        width={width}
      />
    ));
    return (
      <Frame view={view} kind="v2 ta mqt">
        <div className="pad" style={{ padding: "10px 28px 8px 18px", gap: 8 }}>
          {head}
          <div className="tw">
            <div
              className="tr"
              style={
                {
                  "--n": TAROT.length,
                  "--st": `${width + 8}px`,
                } as CSSProperties
              }
            >
              {run}
              <span className="rp" aria-hidden="true">
                {run}
              </span>
            </div>
          </div>
        </div>
      </Frame>
    );
  }
  const bodyHeight = view.box.h - 68;
  const big = Math.round((bodyHeight - 24) * CARD_RATIO);
  const columns = w === 4 ? 11 : 8;
  const rows = Math.ceil(TAROT.length / columns);
  const gap = w === 4 ? 9 : 6;
  const width = Math.floor(
    Math.min(
      (view.box.w - 48 - big - 20 - (columns - 1) * gap) / columns,
      ((bodyHeight - (rows - 1) * gap) / rows) * CARD_RATIO
    )
  );
  return (
    <Frame view={view} kind="v2 ta">
      <div className="pad" style={{ padding: "14px 28px 20px 22px", gap: 12 }}>
        {head}
        <div className="cp-tarot-body">
          <div style={{ flex: "none", width: big }}>
            <span
              className={cn("cd big", { "cp-card-back": !complete })}
              style={{ width: big, "--cw": `${big}px` } as CSSProperties}
            >
              {complete && (
                <CardFace
                  view={view}
                  index={shown}
                  name={t(`widget_cyberpunk_tarot_${TAROT[shown]}`)}
                />
              )}
            </span>
            <div className="hd cn cp-card-name">
              {complete
                ? t(`widget_cyberpunk_tarot_${TAROT[shown]}`)
                : t("widget_cyberpunk_tarot_found", { count: scanned })}
            </div>
          </div>
          <div
            className="cp-tarot-grid"
            style={{
              gridTemplateColumns: `repeat(${columns},${width}px)`,
              gap,
            }}
          >
            {TAROT.map((card, index) => (
              <Card
                key={card}
                view={view}
                index={index}
                scanned={scanned}
                width={width}
                onPick={setPicked}
              />
            ))}
          </div>
        </div>
      </div>
    </Frame>
  );
}

export const CyberpunkTarotWidget = cyberpunkWidget<number>({
  type: "g_cyberpunk_tarot",
  minWidth: (size) => (size.h === 1 ? 0 : 500),
  hasControls: true,
  read: (data) => num(data.scanned),
  summary: (scanned, { t }) =>
    t("widget_cyberpunk_tarot_summary", {
      total: scanned,
      all: TAROT.length,
    }),
  render: (scanned, view) => <TarotBody view={view} scanned={scanned} />,
});

interface Quest {
  id: string | null;
}

const questKind = (id: string | null) => {
  if (id?.startsWith("sq")) return "side";
  if (id?.startsWith("mq")) return "minor";
  return id ? "main" : "tracked";
};

function QuestBody({
  view,
  quest,
}: Readonly<{ view: CyberpunkView; quest: Quest }>) {
  const { w } = useCell();
  const { t } = view.text;
  const { isMe } = useContext(userProfileContext);
  const [revealed, setRevealed] = useState(false);
  const one = w === 1;
  const kind = t(`widget_cyberpunk_quest_${questKind(quest.id)}`);
  const title = (quest.id && view.names.quests[quest.id]) || kind;
  return (
    <Frame view={view} kind="v2 cq">
      <div
        className="pad"
        aria-hidden={(!isMe && !revealed) || undefined}
        style={{
          padding: `14px ${one ? 18 : 30}px 14px 18px`,
          gap: one ? 8 : 14,
          justifyContent: "center",
        }}
      >
        <div className="cp-row" style={{ gap: 10 }}>
          <Title>{t("widget_cyberpunk_current_quest")}</Title>
          <span className="rl" style={{ flex: 1 }} />
        </div>
        <div className="jq hov" style={{ minHeight: one ? 84 : 74 }}>
          <span className="ex">!</span>
          <div style={{ flex: 1, padding: "6px 0", minWidth: 0 }}>
            <div
              className="cn u cp-quest-title"
              style={{ fontSize: one ? 16 : 19 }}
            >
              {title}
            </div>
            <div className="cp-quest-kind" style={{ fontSize: one ? 14 : 15 }}>
              {kind}
            </div>
          </div>
        </div>
      </div>
      {!isMe && !revealed && (
        <div className="cp-spoiler">
          <button type="button" onClick={() => setRevealed(true)}>
            {t("widget_cyberpunk_spoiler")}
          </button>
        </div>
      )}
    </Frame>
  );
}

export const CyberpunkQuestWidget = cyberpunkWidget<Quest>({
  type: "g_cyberpunk_quest",
  hasControls: true,
  read: (data) => (data.tracked === true ? { id: str(data.questId) } : null),
  summary: (_, { t }) => t("widget_cyberpunk_current_quest"),
  render: (quest, view) => <QuestBody view={view} quest={quest} />,
});

interface Story {
  main: number | null;
  liberty: number | null;
  side: number | null;
}

const MAIN_JOBS = 16;
const LIBERTY_JOBS = 7;

function StoryBody({
  view,
  story,
}: Readonly<{ view: CyberpunkView; story: Story }>) {
  const { h } = useCell();
  const { t } = view.text;
  const cards = [
    {
      art: "mq/pic_legend",
      label: t("widget_cyberpunk_side_jobs"),
      value: story.side === null ? "—" : String(story.side),
    },
    {
      art: "mq/pic_never_fade",
      label: t("widget_cyberpunk_phantom_liberty"),
      value: story.liberty === null ? "—" : `${story.liberty}/${LIBERTY_JOBS}`,
    },
    {
      art: "mq/pic_survive",
      label: t("widget_cyberpunk_main_jobs"),
      value: story.main === null ? "—" : `${story.main}/${MAIN_JOBS}`,
    },
  ];
  const picture = (art: string) => (
    <span style={{ "--p": cssUrl(view, art) } as CSSProperties} />
  );
  if (h === 1) {
    return (
      <Frame view={view} kind="v2 mq">
        <div
          className="pad"
          style={{
            padding: "14px 34px 14px 26px",
            flexDirection: "row",
            gap: 20,
            alignItems: "center",
          }}
        >
          {cards.map((card) => (
            <div key={card.art} className="cp-story-short">
              <div className="mqc">{picture(card.art)}</div>
              <div style={{ minWidth: 0 }}>
                <b className="cn n" style={{ fontSize: 25 }}>
                  {card.value}
                </b>
                <div className="u" style={{ fontSize: 14 }}>
                  {card.label}
                </div>
              </div>
            </div>
          ))}
        </div>
      </Frame>
    );
  }
  return (
    <Frame view={view} kind="v2 mq">
      <div
        className="pad"
        style={{
          padding: "22px 36px 22px 30px",
          flexDirection: "row",
          gap: 16,
        }}
      >
        {cards.map((card) => (
          <div key={card.art} className="cp-story">
            <div className="mqc">{picture(card.art)}</div>
            <div className="cp-story__row">
              <b className="cn n">{card.value}</b>
              <span className="u">{card.label}</span>
            </div>
          </div>
        ))}
      </div>
    </Frame>
  );
}

export const CyberpunkStoryWidget = cyberpunkWidget<Story>({
  type: "g_cyberpunk_story",
  minWidth: () => 567,
  read: (data) => {
    const story = {
      main: num(data.mainJobsDone),
      liberty: num(data.libertyJobsDone),
      side: num(data.sideJobs),
    };
    return Object.values(story).every((value) => value === null) ? null : story;
  },
  summary: (story, { t }) =>
    t("widget_cyberpunk_story_summary", {
      main: story.main ?? 0,
      all: MAIN_JOBS,
    }),
  render: (story, view) => <StoryBody view={view} story={story} />,
});

const LIST_MAX = 12;
const WIDE_LIST_MAX = 8;

function Glyph({ isBike }: Readonly<{ isBike: boolean }>) {
  return isBike ? (
    <svg viewBox="0 0 22 12" aria-hidden="true">
      <circle
        cx="4.5"
        cy="8"
        r="3.2"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.6"
      />
      <circle
        cx="17.5"
        cy="8"
        r="3.2"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.6"
      />
      <path
        d="M4.5 8 9 3.5h5l3.5 4.5M8 3.5h3l2-2.5h3"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.6"
      />
    </svg>
  ) : (
    <svg viewBox="0 0 22 12" aria-hidden="true">
      <path d="M1 8.5V6.5l3-1 3.5-3h7l4 3 2.5.6v2.4z" fill="currentColor" />
      <circle
        cx="5.5"
        cy="9"
        r="2.2"
        fill="#0a080e"
        stroke="currentColor"
        strokeWidth="1.4"
      />
      <circle
        cx="16.5"
        cy="9"
        r="2.2"
        fill="#0a080e"
        stroke="currentColor"
        strokeWidth="1.4"
      />
    </svg>
  );
}

const vehicleArt = (view: CyberpunkView, vehicle: Vehicle) => {
  const words = vehicle.id.split("_").slice(2);
  const key = Object.keys(view.names.vehicles).find((name) =>
    words.join("_").startsWith(name)
  );
  return key ? view.names.vehicles[key] : null;
};

function GarageBody({
  view,
  vehicles,
}: Readonly<{ view: CyberpunkView; vehicles: Vehicle[] }>) {
  const { w, h, settings } = useCell();
  const { t } = view.text;
  const main =
    vehicles.find((vehicle) => vehicle.id === settings.vehicle) ?? vehicles[0];
  const order = [main, ...vehicles.filter((vehicle) => vehicle !== main)].slice(
    0,
    LIST_MAX
  );
  const [preview, setPreview] = useState<string | null>(null);
  const shown = order.find((vehicle) => vehicle.id === preview) ?? main;
  const isMain = shown === main;
  const kind = (vehicle: Vehicle) =>
    t(`widget_cyberpunk_vehicle_${vehicle.kind}`);
  const label = isMain
    ? t("widget_cyberpunk_main_ride")
    : t("widget_cyberpunk_in_garage");
  const art = vehicleArt(view, shown);
  const picture = (width: number, height: number) => (
    <div className="fr dots" style={{ width, height, flex: "none" }}>
      {art ? (
        <Img
          key={shown.id}
          view={view}
          id={art}
          alt={shown.name}
          className="sw"
        />
      ) : (
        <span className="cp-garage-none">
          <Glyph isBike={shown.isBike} />
        </span>
      )}
    </div>
  );
  const data = (columns: number, size: number, pairs: [string, string][]) => (
    <div
      className="kv"
      style={{
        gridTemplateColumns: `repeat(${columns},auto)`,
        fontSize: size,
      }}
    >
      {pairs.map(([name, value]) => (
        <div key={name}>
          <b>{name}</b>
          <span>{value}</span>
        </div>
      ))}
    </div>
  );
  const facts: [string, string][] = [
    [
      t("widget_cyberpunk_vehicle_type"),
      t(
        shown.isBike
          ? "widget_cyberpunk_vehicle_motorbike"
          : "widget_cyberpunk_vehicle_car"
      ),
    ],
    [t("widget_cyberpunk_vehicle_make"), shown.make],
    [t("widget_cyberpunk_vehicle_class"), kind(shown)],
    [
      t("widget_cyberpunk_vehicle_favorite"),
      t(isMain ? "widget_cyberpunk_yes" : "widget_cyberpunk_no"),
    ],
  ];
  const item = (vehicle: Vehicle, height: number, size: number) => (
    <button
      type="button"
      key={vehicle.id}
      className={cn("it", {
        on: vehicle === main,
        hv: vehicle.id === preview,
      })}
      style={{ height, fontSize: size }}
      onPointerEnter={() => setPreview(vehicle.id)}
      onFocus={() => setPreview(vehicle.id)}
      onClick={() => setPreview(vehicle.id)}
    >
      <Glyph isBike={vehicle.isBike} />
      <span>{vehicle.name}</span>
    </button>
  );
  const scrub = (event: PointerEvent<HTMLElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    const index = Math.floor(
      ((event.clientX - rect.left) / rect.width) * order.length
    );
    setPreview(order[Math.max(0, Math.min(order.length - 1, index))].id);
  };
  const zones = order.length > 1 && (
    <>
      <button
        type="button"
        className="gz"
        aria-label={shown.name}
        onPointerMove={scrub}
        onPointerDown={scrub}
        onClick={(event) => {
          if (event.detail !== 0) return;
          const next = (order.indexOf(shown) + 1) % order.length;
          setPreview(order[next].id);
        }}
      />
      <div className="gt" aria-hidden="true">
        {order.map((vehicle) => (
          <i key={vehicle.id} className={cn({ on: vehicle === shown })} />
        ))}
      </div>
    </>
  );
  const column = (size: number) => (
    <div className="cp-col cp-garage-data">
      <div>
        <b className="u">{label}</b>
        <div className="u gn" style={{ fontSize: size + 6 }}>
          {shown.name}
        </div>
      </div>
      {data(2, size, facts)}
    </div>
  );
  const bar = (height: number, size: number) => (
    <div
      className="bar gn"
      style={{ height, fontSize: size, justifyContent: "space-between" }}
    >
      <span>{shown.name}</span>
      <b>{label}</b>
    </div>
  );
  let body;
  if (w === 2 && h === 1) {
    body = (
      <>
        <div
          className="pad"
          style={{
            flexDirection: "row",
            padding: "12px 14px 16px 12px",
            gap: 16,
          }}
        >
          {picture(258, view.box.h - 28)}
          {column(15)}
        </div>
        {zones}
      </>
    );
  } else if (w === 1 && h === 2) {
    body = (
      <>
        <div
          className="pad"
          style={{ padding: "12px 14px 24px 12px", gap: 12 }}
        >
          {picture(view.box.w - 26, 164)}
          {column(15)}
        </div>
        {zones}
      </>
    );
  } else if (w === 1) {
    body = (
      <>
        <div className="pad" style={{ padding: "9px 14px 14px 12px", gap: 5 }}>
          <div className="bar gn" style={{ height: 26, fontSize: 16 }}>
            <span>{shown.name}</span>
          </div>
          {picture(view.box.w - 26, view.box.h - 54)}
        </div>
        {zones}
      </>
    );
  } else if (h === 1) {
    const rows = Math.max(
      4,
      Math.ceil(Math.min(order.length, WIDE_LIST_MAX) / 2)
    );
    body = (
      <div className="pad" style={{ padding: "10px 14px 13px 12px", gap: 6 }}>
        {bar(28, 17)}
        <div className="cp-garage-row">
          {picture(222, view.box.h - 56)}
          <div
            className="vl cp-garage-grid"
            style={{ gridTemplateRows: `repeat(${rows},26px)` }}
          >
            {order
              .slice(0, WIDE_LIST_MAX)
              .map((vehicle) => item(vehicle, 26, 14))}
          </div>
          <div
            className="info"
            style={{ width: 170, flex: "none", padding: "8px 10px" }}
          >
            {data(2, 14, facts)}
          </div>
        </div>
      </div>
    );
  } else {
    const cars = vehicles.filter((vehicle) => !vehicle.isBike).length;
    const rowHeight = Math.min(
      30,
      Math.floor((view.box.h - 84) / order.length) - 2
    );
    body = (
      <div className="pad" style={{ padding: "12px 14px 18px 12px", gap: 10 }}>
        {bar(32, 19)}
        <div className="cp-garage-row">
          <div className="cp-col" style={{ width: 262, flex: "none", gap: 8 }}>
            {picture(262, 170)}
            <div className="fr" style={{ padding: "9px 12px", flex: 1 }}>
              {data(2, 15, [
                ...facts.slice(0, 3),
                [
                  t("widget_cyberpunk_vehicle_counts"),
                  `${cars} · ${vehicles.length - cars}`,
                ],
              ])}
            </div>
          </div>
          <div
            className="vl"
            style={{ flex: 1, justifyContent: "space-between" }}
          >
            {order.map((vehicle) => item(vehicle, rowHeight, 15))}
          </div>
        </div>
      </div>
    );
  }
  return (
    <Frame
      view={view}
      kind="cv gx"
      marks={false}
      className={cn({ pv: !isMain })}
    >
      <div className="cp-garage" onPointerLeave={() => setPreview(null)}>
        {body}
      </div>
    </Frame>
  );
}

export const CyberpunkGarageWidget = cyberpunkWidget<Vehicle[]>({
  type: "g_cyberpunk_garage",
  minWidth: (size) => (size.w === 2 && size.h === 1 ? 450 : 0),
  hasControls: true,
  read: (data) => {
    const vehicles = Array.isArray(data.vehicles)
      ? data.vehicles.flatMap((record) => {
          const name = str(record);
          return name ? [readVehicle(name)] : [];
        })
      : [];
    return vehicles.length > 0 ? vehicles : null;
  },
  summary: (vehicles, { t }) =>
    t("widget_cyberpunk_garage_summary", {
      list: vehicles.map((vehicle) => vehicle.name).join(", "),
    }),
  render: (vehicles, view) => <GarageBody view={view} vehicles={vehicles} />,
});
