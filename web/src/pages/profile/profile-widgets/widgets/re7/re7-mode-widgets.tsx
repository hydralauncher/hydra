import {
  clock,
  count,
  orNull,
  readStages,
  readTotal,
  type StageTime,
} from "./re7-data";
import {
  Backdrop,
  Bar,
  FootShade,
  Label,
  LeftShade,
  NARROW_NUMBER,
  narrowLayout,
  Picture,
  Scratch,
  Shade,
  TopShade,
  Words,
} from "./re7-parts";
import { re7Widget, type Re7View } from "./re7-widget";

const HAND = [
  { id: "layer/card-10", x: 10, y: 10, turn: -7 },
  { id: "layer/card-11", x: 156, y: 14, turn: 8 },
] as const;

/** A 10 and an 11 on the table: exactly 21. */
const Hand = ({
  view,
  x,
  y,
  scale,
}: Readonly<{ view: Re7View; x: number; y: number; scale: number }>) =>
  HAND.map((card) => (
    <Picture
      key={card.id}
      view={view}
      id={card.id}
      className="re7-prop re7-playing-card"
      style={{
        left: x + card.x * scale,
        top: y + card.y * scale,
        width: 150 * scale,
        height: 233 * scale,
        rotate: `${card.turn}deg`,
      }}
    />
  ));

const twentyOneLabel = (total: number, { text }: Re7View) =>
  text.t("widget_re7_twentyone", { count: total });

export const Re7TwentyOneWidget = re7Widget<number>({
  type: "g_re7_twentyone",
  read: readTotal,
  summary: (total, { t, number }) =>
    t("widget_re7_twentyone_summary", { total: number(total) }),
  layouts: [
    {
      w: 568,
      h: 352,
      text: 23,
      render: (total, view) => (
        <>
          <Backdrop view={view} id="scene/cardtable" />
          <LeftShade view={view} />
          <Hand view={view} x={232} y={40} scale={1.02} />
          <Scratch
            view={view}
            text={String(total)}
            x={28}
            y={52}
            w={205}
            height={158}
          />
          <Label x={28} y={236} w={215} size={23} lines={2} spacing={0.03}>
            {twentyOneLabel(total, view)}
          </Label>
        </>
      ),
    },
    {
      w: 276,
      h: 352,
      text: 20,
      render: (total, view) => (
        <>
          <Backdrop view={view} id="scene/cardtable" at={[0.75, 0.5]} />
          <TopShade height={190} />
          <Hand view={view} x={24} y={158} scale={0.72} />
          <Scratch
            view={view}
            text={String(total)}
            x={20}
            y={12}
            w={236}
            height={92}
            align="center"
          />
          <Label
            x={10}
            y={106}
            w={256}
            size={20}
            lines={2}
            spacing={0.06}
            align="center"
          >
            {twentyOneLabel(total, view)}
          </Label>
        </>
      ),
    },
    {
      w: 276,
      h: 168,
      text: 16.5,
      render: (total, view) => (
        <>
          <Backdrop view={view} id="scene/cardtable" at={[0.75, 0.5]} />
          <Shade
            from="left"
            stops={[
              [110, 0],
              [171, 0.8],
            ]}
          />
          <Hand view={view} x={2} y={24} scale={0.48} />
          <Scratch
            view={view}
            text={String(total)}
            x={160}
            y={22}
            w={108}
            height={76}
            align="center"
          />
          <Label x={150} y={108} w={124} size={16.5} lines={2} align="center">
            {twentyOneLabel(total, view)}
          </Label>
        </>
      ),
    },
    narrowLayout(
      (view) => <Backdrop view={view} id="scene/cardtable" at={[0.75, 0.5]} />,
      (total, view) => (
        <Scratch view={view} text={String(total)} {...NARROW_NUMBER} />
      ),
      twentyOneLabel
    ),
  ],
});

const winsLabel = (total: number, { text }: Re7View) =>
  text.t("widget_re7_wins", { count: total });

export const Re7WinsWidget = re7Widget<number>({
  type: "g_re7_wins",
  read: readTotal,
  summary: (total, { t, number }) =>
    t("widget_re7_wins_summary", { total: number(total) }),
  layouts: [
    {
      w: 276,
      h: 168,
      text: 19,
      render: (total, view) => (
        <>
          <Backdrop view={view} id="scene/trumps" />
          <Scratch
            view={view}
            text={String(total)}
            x={126}
            y={16}
            w={140}
            height={86}
            tone="blood"
            align="center"
          />
          <Label
            x={118}
            y={110}
            w={154}
            size={19}
            lines={2}
            spacing={0.03}
            align="center"
          >
            {winsLabel(total, view)}
          </Label>
        </>
      ),
    },
    narrowLayout(
      (view) => <Backdrop view={view} id="scene/trumps" at={[0.1, 0.5]} />,
      (total, view) => (
        <Scratch
          view={view}
          text={String(total)}
          tone="blood"
          {...NARROW_NUMBER}
        />
      ),
      winsLabel
    ),
  ],
});

interface Nightmare {
  high: number;
  total: number | null;
}

const nightmareLabel = (_: Nightmare, { text }: Re7View) =>
  text.t("widget_re7_nightmare_best");
const nightmareTotal = (total: number, { text }: Re7View) =>
  text.t("widget_re7_nightmare_total", { score: text.number(total) });

export const Re7NightmareWidget = re7Widget<Nightmare>({
  type: "g_re7_nightmare",
  read: (data) => {
    const high = count(data.highScore);
    return high ? { high, total: orNull(count(data.totalScore)) } : null;
  },
  summary: ({ high }, { t, number }) =>
    t("widget_re7_nightmare_summary", { score: number(high) }),
  layouts: [
    {
      w: 568,
      h: 352,
      text: 19,
      render: (value, view) => (
        <>
          <Backdrop view={view} id="scene/nightmarewide" at={[0.6, 0.5]} />
          <FootShade height={210} />
          <Words x={28} y={186} w={512} size={92}>
            {view.text.number(value.high)}
          </Words>
          <Label x={30} y={304} w={310} size={20} spacing={0.02}>
            {nightmareLabel(value, view)}
          </Label>
          {value.total && (
            <Words x={350} y={304} w={194} size={19} align="right">
              {nightmareTotal(value.total, view)}
            </Words>
          )}
        </>
      ),
    },
    {
      w: 276,
      h: 536,
      text: 19,
      render: (value, view) => (
        <>
          <Backdrop view={view} id="scene/nightmare" />
          <Shade
            from="foot"
            stops={[
              [157, 0.92],
              [286, 0],
            ]}
          />
          <Words x={10} y={340} w={256} size={66} align="center">
            {view.text.number(value.high)}
          </Words>
          <Label
            x={10}
            y={420}
            w={256}
            size={21}
            lines={2}
            spacing={0.04}
            align="center"
          >
            {nightmareLabel(value, view)}
          </Label>
          {value.total && (
            <Words x={10} y={488} w={256} size={19} align="center">
              {nightmareTotal(value.total, view)}
            </Words>
          )}
        </>
      ),
    },
    {
      w: 568,
      h: 168,
      text: 20,
      render: (value, view) => (
        <>
          <Backdrop view={view} id="scene/nightmarewide" at={[0.5, 0.3]} />
          <LeftShade view={view} />
          <Words x={24} y={24} w={320} size={78}>
            {view.text.number(value.high)}
          </Words>
          <Label x={26} y={124} w={330} size={20} spacing={0.02}>
            {nightmareLabel(value, view)}
          </Label>
        </>
      ),
    },
    {
      w: 276,
      h: 168,
      text: 18,
      render: (value, view) => (
        <>
          <Backdrop view={view} id="scene/nightmarewide" at={[0.7, 0.3]} />
          <FootShade height={168} />
          <Words x={14} y={40} w={248} size={60} align="center">
            {view.text.number(value.high)}
          </Words>
          <Label
            x={14}
            y={114}
            w={248}
            size={18}
            lines={2}
            spacing={0.02}
            align="center"
          >
            {nightmareLabel(value, view)}
          </Label>
        </>
      ),
    },
  ],
});

const MAX_STAGES = 8;

interface Birthday {
  stages: StageTime[];
  fastest: StageTime;
}

/** Every stage and its time, down one column after another. */
function StageTimes({
  view,
  value,
  x,
  y,
  columns,
  step,
  size,
  name,
  bar,
  time,
}: Readonly<{
  view: Re7View;
  value: Birthday;
  x: number;
  y: number;
  columns: number;
  step: { x: number; y: number };
  size: number;
  name: number;
  bar: { w: number; h: number };
  time: number;
}>) {
  const { stages, fastest } = value;
  const rows = Math.ceil(stages.length / columns);
  const slowest = Math.max(...stages.map(({ seconds }) => seconds));
  const height = size * 1.4;
  return stages.map((stage, index) => {
    const left = x + step.x * Math.floor(index / rows);
    const top = y + step.y * (index % rows);
    const isFastest = stage === fastest;
    return (
      <span key={stage.stage}>
        <Words x={left} y={top} w={name - 6} h={height} size={size}>
          {view.text.t("widget_re7_birthday_stage", { stage: stage.stage })}
        </Words>
        <Bar
          share={stage.seconds / slowest}
          isTop={isFastest}
          index={index}
          left={left + name}
          top={top + (height - bar.h) / 2}
          width={bar.w}
          height={bar.h}
        />
        <Words
          x={left + name + bar.w + 10}
          y={top}
          w={time}
          h={height}
          size={size}
          align="right"
          className={isFastest ? "re7-fastest" : undefined}
        >
          {clock(stage.seconds)}
        </Words>
      </span>
    );
  });
}

export const Re7BirthdayWidget = re7Widget<Birthday>({
  type: "g_re7_birthday",
  read: (data) => {
    const stages = readStages(data.stages).slice(0, MAX_STAGES);
    if (!stages.length) return null;
    const fastest = stages.reduce(
      (best, stage) => (stage.seconds < best.seconds ? stage : best),
      stages[0]
    );
    return { stages, fastest };
  },
  summary: ({ stages, fastest }, { t }) =>
    t("widget_re7_birthday_summary", {
      time: clock(fastest.seconds),
      stage: fastest.stage,
      stages: stages
        .map(({ stage, seconds }) => `${stage}: ${clock(seconds)}`)
        .join(", "),
    }),
  layouts: [
    {
      w: 860,
      h: 536,
      text: 19,
      render: (value, view) => (
        <>
          <Backdrop view={view} id="scene/birthday" />
          <span className="re7-full re7-birthday__dark" />
          <Words x={34} y={22} w={420} size={128}>
            {clock(value.fastest.seconds)}
          </Words>
          <Label x={38} y={186} w={420} size={25} spacing={0.08}>
            {view.text.t("widget_re7_birthday_fastest")}
          </Label>
          <Words x={38} y={222} w={460} size={21}>
            {view.text.t("widget_re7_birthday_where", {
              stage: value.fastest.stage,
            })}
          </Words>
          <StageTimes
            view={view}
            value={value}
            x={38}
            y={356}
            columns={2}
            step={{ x: 410, y: 42 }}
            size={19}
            name={90}
            bar={{ w: 210, h: 18 }}
            time={64}
          />
        </>
      ),
    },
    {
      w: 568,
      h: 352,
      text: 18,
      render: (value, view) => (
        <>
          <Backdrop view={view} id="scene/birthday" at={[0.7, 0]} />
          <span className="re7-full re7-birthday__dark" />
          <Words x={24} y={14} w={320} size={92}>
            {clock(value.fastest.seconds)}
          </Words>
          <Label x={26} y={130} w={400} size={22} spacing={0.06}>
            {view.text.t("widget_re7_birthday_fastest")}
          </Label>
          <Words x={26} y={160} w={420} size={19}>
            {view.text.t("widget_re7_birthday_where", {
              stage: value.fastest.stage,
            })}
          </Words>
          <StageTimes
            view={view}
            value={value}
            x={26}
            y={196}
            columns={2}
            step={{ x: 266, y: 36 }}
            size={18}
            name={80}
            bar={{ w: 100, h: 14 }}
            time={54}
          />
        </>
      ),
    },
    {
      w: 300,
      h: 420,
      text: 18,
      render: (value, view) => (
        <>
          <Backdrop view={view} id="scene/birthday" at={[0.66, 0]} />
          <span className="re7-full re7-birthday__dark" />
          <Words x={16} y={10} w={268} size={80}>
            {clock(value.fastest.seconds)}
          </Words>
          <Label x={18} y={112} w={264} size={19} spacing={0.04}>
            {view.text.t("widget_re7_birthday_fastest")}
          </Label>
          <Words x={18} y={138} w={264} size={18}>
            {view.text.t("widget_re7_birthday_where", {
              stage: value.fastest.stage,
            })}
          </Words>
          <StageTimes
            view={view}
            value={value}
            x={18}
            y={180}
            columns={1}
            step={{ x: 0, y: 29 }}
            size={18}
            name={80}
            bar={{ w: 120, h: 13 }}
            time={54}
          />
        </>
      ),
    },
    {
      w: 276,
      h: 168,
      text: 18,
      render: ({ fastest }, view) => (
        <>
          <Backdrop
            view={view}
            id="scene/birthday"
            at={[0.66, 0.1]}
            zoom={1.75}
          />
          <Shade
            from="left"
            stops={[
              [0, 0.92],
              [132, 0.82],
              [221, 0],
            ]}
          />
          <Words x={16} y={20} w={180} size={74}>
            {clock(fastest.seconds)}
          </Words>
          <Label x={18} y={112} w={180} size={18} lines={2}>
            {view.text.t("widget_re7_birthday_fastest_small")}
          </Label>
        </>
      ),
    },
    narrowLayout(
      (view) => <Backdrop view={view} id="scene/birthday" at={[0.66, 0.1]} />,
      ({ fastest }) => (
        <Words x={10} y={16} w={160} h={78} size={64} align="center">
          {clock(fastest.seconds)}
        </Words>
      ),
      (_, view) => view.text.t("widget_re7_birthday_fastest_small")
    ),
  ],
});
