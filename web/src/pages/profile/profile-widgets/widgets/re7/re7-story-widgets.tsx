import { useState } from "react";
import cn from "classnames";
import { clock, count, hoursAndMinutes, orNull, readTotal } from "./re7-data";
import {
  Backdrop,
  FootShade,
  Label,
  LeftShade,
  NARROW_NUMBER,
  narrowLayout,
  Picture,
  Scratch,
  scratchWidth,
  Shade,
  Tally,
  TopShade,
  Words,
} from "./re7-parts";
import { re7Widget, type Re7Text, type Re7View } from "./re7-widget";

const EVERYWHERE_TOTAL = 20;
/** With more scratches than this, they stand closer together. */
const MAX_WIDE_TALLY = 10;
const BOBBLEHEAD = { w: 186, h: 502 };

/** Mr. Everywhere, who wobbles when he is tapped. */
function Bobblehead({
  view,
  x,
  y,
  height,
}: Readonly<{ view: Re7View; x: number; y: number; height: number }>) {
  const [taps, setTaps] = useState(0);
  const k = height / BOBBLEHEAD.h;
  return (
    <button
      type="button"
      className="re7-bob"
      aria-label={view.text.t("widget_re7_everywhere_tap")}
      onClick={() => setTaps((current) => current + 1)}
      style={{ left: x, top: y, width: BOBBLEHEAD.w * k, height }}
    >
      <Picture
        view={view}
        id="layer/bob-body"
        className="re7-prop"
        style={{ left: 0, top: 102 * k, width: 179 * k, height: 400 * k }}
      />
      <Picture
        view={view}
        id="layer/bob-head"
        className={cn("re7-prop re7-bob__head", {
          "re7-bob__head--odd": taps % 2 === 1,
          "re7-bob__head--even": taps > 0 && taps % 2 === 0,
        })}
        style={{ left: 2.4 * k, top: 0, width: 183.5 * k, height: 214 * k }}
      />
    </button>
  );
}

const everywhereOf = ({ text }: Re7View) =>
  text.t("widget_re7_of", { total: EVERYWHERE_TOTAL });
const everywhereLabel = (total: number, { text }: Re7View) =>
  text.t("widget_re7_bobbleheads", { count: total });

export const Re7EverywhereWidget = re7Widget<number>({
  type: "g_re7_everywhere",
  hasButton: true,
  read: (data) => orNull(Math.min(count(data.destroyed), EVERYWHERE_TOTAL)),
  summary: (total, { t }) =>
    t("widget_re7_everywhere_summary", { total, all: EVERYWHERE_TOTAL }),
  layouts: [
    {
      w: 568,
      h: 536,
      text: 30,
      render: (total, view) => (
        <>
          <Backdrop view={view} id="scene/bobwall" />
          <LeftShade view={view} />
          <Bobblehead view={view} x={352} y={22} height={500} />
          <Scratch
            view={view}
            text={String(total)}
            x={34}
            y={22}
            w={300}
            height={250}
            tone="blood"
          />
          <Label
            x={42 + scratchWidth(view, String(total), 250)}
            y={200}
            w={150}
            size={42}
          >
            {everywhereOf(view)}
          </Label>
          <Label x={34} y={316} w={310} size={30} lines={2} spacing={0.08}>
            {everywhereLabel(total, view)}
          </Label>
          <Tally
            view={view}
            count={total}
            x={36}
            y={420}
            height={72}
            step={total > MAX_WIDE_TALLY ? 13.5 : 26}
          />
        </>
      ),
    },
    {
      w: 568,
      h: 352,
      text: 26,
      render: (total, view) => (
        <>
          <Backdrop view={view} id="scene/bobwall" at={[0.6, 0.35]} />
          <LeftShade view={view} />
          <Bobblehead view={view} x={400} y={14} height={326} />
          <Scratch
            view={view}
            text={String(total)}
            x={30}
            y={20}
            w={300}
            height={160}
            tone="blood"
          />
          <Label
            x={36 + scratchWidth(view, String(total), 160)}
            y={132}
            w={150}
            size={34}
          >
            {everywhereOf(view)}
          </Label>
          <Label x={30} y={204} w={300} size={26} lines={2} spacing={0.08}>
            {everywhereLabel(total, view)}
          </Label>
          <Tally
            view={view}
            count={total}
            x={32}
            y={288}
            height={46}
            step={total > MAX_WIDE_TALLY ? 15 : 20}
          />
        </>
      ),
    },
    {
      w: 276,
      h: 352,
      text: 21,
      render: (total, view) => (
        <>
          <Backdrop view={view} id="scene/bobwall" at={[0.62, 0.3]} />
          <Bobblehead view={view} x={83} y={104} height={310} />
          <TopShade height={110} />
          <Scratch
            view={view}
            text={String(total)}
            x={20}
            y={10}
            w={96}
            height={92}
            tone="blood"
            align="right"
          />
          <Label x={128} y={50} w={130} size={32}>
            {everywhereOf(view)}
          </Label>
          <FootShade height={120} />
          <Label
            x={8}
            y={290}
            w={260}
            size={21}
            lines={2}
            spacing={0.06}
            align="center"
          >
            {everywhereLabel(total, view)}
          </Label>
        </>
      ),
    },
    {
      w: 276,
      h: 168,
      text: 17.5,
      render: (total, view) => (
        <>
          <Backdrop view={view} id="scene/bobwall" at={[0.6, 0.3]} />
          <Shade
            from="left"
            stops={[
              [0, 0.15],
              [127, 0.92],
            ]}
          />
          <Bobblehead view={view} x={2} y={12} height={300} />
          <Scratch
            view={view}
            text={String(total)}
            x={118}
            y={20}
            w={66}
            height={84}
            tone="blood"
            align="right"
          />
          <Label x={190} y={60} w={82} size={25} spacing={0.04}>
            {everywhereOf(view)}
          </Label>
          <Label x={122} y={116} w={150} size={17.5} lines={2} spacing={0.03}>
            {everywhereLabel(total, view)}
          </Label>
        </>
      ),
    },
    narrowLayout(
      (view) => <Backdrop view={view} id="scene/bobwall" at={[0.6, 0.3]} />,
      (total, view) => (
        <Scratch
          view={view}
          text={`${total}/${EVERYWHERE_TOTAL}`}
          tone="blood"
          {...NARROW_NUMBER}
        />
      ),
      everywhereLabel
    ),
  ],
});

const CLOCK_PX = 402;

/** The grandfather clock of the main house, with its pendulum swinging. */
function GrandfatherClock({
  view,
  x,
  y,
  height,
}: Readonly<{ view: Re7View; x: number; y: number; height: number }>) {
  const k = height / CLOCK_PX;
  return (
    <>
      <Picture
        view={view}
        id="layer/clock"
        className="re7-prop re7-clock"
        style={{ left: x, top: y, width: 151.5 * k, height }}
      />
      <span
        className="re7-clock__window"
        style={{
          left: x + 53 * k,
          top: y + 134 * k,
          width: 57 * k,
          height: 174 * k,
          borderRadius: `${28 * k}px ${28 * k}px 0 0`,
        }}
      >
        <Picture
          view={view}
          id="layer/pendulum"
          className="re7-prop re7-clock__pendulum"
          style={{
            left: 14 * k,
            top: -112 * k,
            width: 15 * k,
            height: 200 * k,
          }}
        />
      </span>
    </>
  );
}

const playtimeLabel = (_: number, { text }: Re7View) =>
  text.t("widget_re7_story_playtime");

export const Re7ClockWidget = re7Widget<number>({
  type: "g_re7_clock",
  read: (data) => orNull(Math.floor(count(data.playtimeSeconds))),
  summary: (seconds, { t }) =>
    t("widget_re7_clock_summary", { time: clock(seconds) }),
  layouts: [
    {
      w: 568,
      h: 352,
      text: 19,
      render: (seconds, view) => (
        <>
          <Backdrop view={view} id="scene/clockwallwide" />
          <GrandfatherClock view={view} x={44} y={16} height={328} />
          <Shade
            from="left"
            stops={[
              [170, 0],
              [330, 0.72],
            ]}
          />
          <Words x={212} y={70} w={340} size={92}>
            {clock(seconds)}
          </Words>
          <Label x={216} y={190} w={336} size={28} spacing={0.08}>
            {playtimeLabel(seconds, view)}
          </Label>
          <Words x={216} y={240} w={336} size={19} lines={2} h={25}>
            {view.text.t("widget_re7_clock_achievement")}
          </Words>
        </>
      ),
    },
    {
      w: 276,
      h: 536,
      text: 19,
      render: (seconds, view) => (
        <>
          <Backdrop view={view} id="scene/clockwall" />
          <GrandfatherClock view={view} x={62} y={124} height={372} />
          <FootShade height={110} />
          <Words x={10} y={16} w={256} size={64} spacing={0.02} align="center">
            {clock(seconds)}
          </Words>
          <Label x={10} y={86} w={256} size={21} spacing={0.08} align="center">
            {playtimeLabel(seconds, view)}
          </Label>
          <Words x={10} y={478} w={256} size={19} lines={2} align="center">
            {view.text.t("widget_re7_clock_achievement")}
          </Words>
        </>
      ),
    },
    {
      w: 276,
      h: 352,
      text: 21,
      render: (seconds, view) => (
        <>
          <Backdrop view={view} id="scene/clockwall" at={[0.5, 0.6]} />
          <GrandfatherClock view={view} x={76} y={104} height={330} />
          <TopShade height={130} />
          <FootShade height={80} />
          <Words x={10} y={12} w={256} size={60} spacing={0.02} align="center">
            {clock(seconds)}
          </Words>
          <Label x={10} y={314} w={256} size={21} spacing={0.06} align="center">
            {playtimeLabel(seconds, view)}
          </Label>
        </>
      ),
    },
  ],
});

const TV = { w: 483, h: 332 };

interface Survival {
  average: number;
  seconds: number;
  restarts: number;
}

const survivalText = (average: number, { t }: Re7Text) => {
  const { hours, minutes } = hoursAndMinutes(average);
  return hours
    ? t("widget_re7_survival_hours", { hours, minutes })
    : t("widget_re7_survival_minutes", { minutes });
};

const survivalLabel = (_: Survival, { text }: Re7View) =>
  text.t("widget_re7_survival_label");

/** The old television, with the number on its screen. */
function Television({
  view,
  x,
  y,
  height,
  size,
  value,
  label,
}: Readonly<{
  view: Re7View;
  x: number;
  y: number;
  height: number;
  size: number;
  value: string;
  label?: string;
}>) {
  const k = height / TV.h;
  const screen = { w: 268 * k, h: 240 * k };
  const labelSize = Math.max(16.5, 22 * k);
  return (
    <>
      <Picture
        view={view}
        id="layer/tv"
        className="re7-prop re7-tv"
        style={{ left: x, top: y, width: TV.w * k, height }}
      />
      <span
        className="re7-tv__screen"
        style={{
          left: x + 39 * k,
          top: y + 47 * k,
          width: screen.w,
          height: screen.h,
          borderRadius: `${26 * k}px / ${34 * k}px`,
        }}
      >
        <span
          className="re7-tv__static"
          style={{
            backgroundImage: `url("${view.art.src("ui/noise@2x")}")`,
            backgroundSize: 150 * k,
          }}
        />
        <span className="re7-tv__lines" />
        <span className="re7-tv__roll" />
        <Words
          x={8 * k}
          y={screen.h * (label ? 0.12 : 0.28)}
          w={screen.w - 16 * k}
          h={screen.h * 0.42}
          size={size}
          align="center"
          className="re7-tv__text"
        >
          {value}
        </Words>
        {label && (
          <Label
            x={8 * k}
            y={screen.h * 0.55}
            w={screen.w - 16 * k}
            size={labelSize}
            lines={2}
            spacing={0.03}
            align="center"
            className="re7-tv__text"
          >
            {label}
          </Label>
        )}
      </span>
    </>
  );
}

export const Re7SurvivalWidget = re7Widget<Survival>({
  type: "g_re7_survival",
  read: (data) => {
    const seconds = Math.floor(count(data.playtimeSeconds));
    const restarts = Math.floor(count(data.restarts));
    return seconds && restarts
      ? { average: seconds / restarts, seconds, restarts }
      : null;
  },
  summary: ({ average }, text) =>
    text.t("widget_re7_survival_summary", {
      time: survivalText(average, text),
    }),
  layouts: [
    {
      w: 860,
      h: 352,
      text: 22,
      render: (value, view) => (
        <>
          <Backdrop view={view} id="scene/tvwall" />
          <LeftShade view={view} />
          <Television
            view={view}
            x={366}
            y={14}
            height={328}
            size={74}
            value={survivalText(value.average, view.text).toLocaleUpperCase()}
          />
          <Label x={32} y={96} w={340} size={29} lines={2} spacing={0.05}>
            {survivalLabel(value, view)}
          </Label>
          <Words x={32} y={198} w={340} size={22} spacing={0.02}>
            {view.text.t("widget_re7_survival_note", {
              time: clock(value.seconds),
              count: value.restarts,
            })}
          </Words>
        </>
      ),
    },
    {
      w: 568,
      h: 352,
      text: 22,
      render: (value, view) => (
        <>
          <Backdrop view={view} id="scene/tvwall" at={[0.8, 0.5]} />
          <Television
            view={view}
            x={40}
            y={8}
            height={336}
            size={76}
            value={survivalText(value.average, view.text).toLocaleUpperCase()}
            label={survivalLabel(value, view)}
          />
        </>
      ),
    },
    {
      w: 276,
      h: 168,
      text: 16.5,
      render: (value, view) => (
        <>
          <Backdrop view={view} id="scene/tvwall" at={[0.8, 0.5]} />
          <Television
            view={view}
            x={-14}
            y={-26}
            height={228}
            size={50}
            value={survivalText(value.average, view.text).toLocaleUpperCase()}
            label={survivalLabel(value, view)}
          />
        </>
      ),
    },
    narrowLayout(
      (view) => <Backdrop view={view} id="scene/tvwall" at={[0.8, 0.5]} />,
      ({ average }, view) => (
        <Label x={10} y={20} w={160} h={72} size={52} align="center">
          {survivalText(average, view.text)}
        </Label>
      ),
      survivalLabel
    ),
  ],
});

const restartsLabel = ({ total }: { total: number }, { text }: Re7View) =>
  text.t("widget_re7_restarts", { count: total });

export const Re7RestartsWidget = re7Widget<{ total: number }>({
  type: "g_re7_restarts",
  read: (data) =>
    typeof data.restarts === "number" && data.restarts >= 0
      ? { total: Math.floor(data.restarts) }
      : null,
  summary: ({ total }, { t, number }) =>
    t("widget_re7_restarts_summary", { total: number(total) }),
  layouts: [
    {
      w: 568,
      h: 352,
      text: 27,
      render: (value, view) => (
        <>
          <Backdrop view={view} id="scene/hands" at={[1, 0]} />
          <Shade
            from="right"
            stops={[
              [193, 0.96],
              [307, 0],
            ]}
          />
          <Scratch
            view={view}
            text={String(value.total)}
            x={360}
            y={44}
            w={188}
            height={176}
            tone="blood"
            align="center"
          />
          <Label
            x={354}
            y={248}
            w={200}
            size={27}
            lines={2}
            spacing={0.05}
            align="center"
          >
            {restartsLabel(value, view)}
          </Label>
        </>
      ),
    },
    {
      w: 568,
      h: 168,
      text: 21,
      render: (value, view) => (
        <>
          <Backdrop view={view} id="scene/hands" at={[0, 0.3]} />
          <Shade
            from="right"
            stops={[
              [204, 0.95],
              [352, 0],
            ]}
          />
          <Scratch
            view={view}
            text={String(value.total)}
            x={356}
            y={12}
            w={200}
            height={104}
            tone="blood"
            align="center"
          />
          <Label
            x={346}
            y={126}
            w={220}
            size={21}
            spacing={0.04}
            align="center"
          >
            {restartsLabel(value, view)}
          </Label>
        </>
      ),
    },
    {
      w: 276,
      h: 290,
      text: 21,
      render: (value, view) => (
        <>
          <Backdrop view={view} id="scene/hands" at={[0.14, 0]} />
          <Shade
            from="foot"
            stops={[
              [110, 0.95],
              [180, 0],
            ]}
          />
          <Scratch
            view={view}
            text={String(value.total)}
            x={20}
            y={144}
            w={236}
            height={96}
            tone="blood"
            align="center"
          />
          <Label x={10} y={250} w={256} size={21} spacing={0.04} align="center">
            {restartsLabel(value, view)}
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
          <Backdrop view={view} id="scene/hands" at={[0.55, 0.25]} zoom={1.9} />
          <Shade
            from="right"
            stops={[
              [121, 0.95],
              [171, 0],
            ]}
          />
          <Scratch
            view={view}
            text={String(value.total)}
            x={150}
            y={12}
            w={120}
            height={88}
            tone="blood"
            align="center"
          />
          <Label
            x={145}
            y={110}
            w={130}
            size={18}
            lines={2}
            spacing={0.02}
            align="center"
          >
            {restartsLabel(value, view)}
          </Label>
        </>
      ),
    },
    narrowLayout(
      (view) => <Backdrop view={view} id="scene/hands" at={[0.4, 0.25]} />,
      ({ total }, view) => (
        <Scratch
          view={view}
          text={String(total)}
          tone="blood"
          {...NARROW_NUMBER}
        />
      ),
      restartsLabel
    ),
  ],
});

const healingLabel = (total: number, { text }: Re7View) =>
  text.t("widget_re7_healing", { count: total });

export const Re7HealingWidget = re7Widget<number>({
  type: "g_re7_healing",
  read: readTotal,
  summary: (total, { t, number }) =>
    t("widget_re7_healing_summary", { total: number(total) }),
  layouts: [
    {
      w: 568,
      h: 352,
      text: 27,
      render: (total, view) => (
        <>
          <Backdrop view={view} id="scene/healingwide" />
          <LeftShade view={view} />
          <Scratch
            view={view}
            text={String(total)}
            x={28}
            y={54}
            w={260}
            height={158}
          />
          <Label x={28} y={238} w={260} size={27} lines={2} spacing={0.12}>
            {healingLabel(total, view)}
          </Label>
        </>
      ),
    },
    {
      w: 276,
      h: 536,
      text: 23,
      render: (total, view) => (
        <>
          <Backdrop view={view} id="scene/healing" />
          <TopShade height={230} />
          <Scratch
            view={view}
            text={String(total)}
            x={20}
            y={22}
            w={236}
            height={124}
            align="center"
          />
          <Label
            x={10}
            y={156}
            w={256}
            size={23}
            lines={2}
            spacing={0.12}
            align="center"
          >
            {healingLabel(total, view)}
          </Label>
        </>
      ),
    },
  ],
});

const guardsLabel = (total: number, { text }: Re7View) =>
  text.t("widget_re7_guards", { count: total });

export const Re7GuardsWidget = re7Widget<number>({
  type: "g_re7_guards",
  read: readTotal,
  summary: (total, { t, number }) =>
    t("widget_re7_guards_summary", { total: number(total) }),
  layouts: [
    {
      w: 568,
      h: 168,
      text: 22,
      render: (total, view) => (
        <>
          <Backdrop view={view} id="scene/guards" />
          <LeftShade view={view} />
          <Scratch
            view={view}
            text={String(total)}
            x={24}
            y={14}
            w={280}
            height={108}
          />
          <Label x={24} y={130} w={330} size={22} spacing={0.05}>
            {guardsLabel(total, view)}
          </Label>
        </>
      ),
    },
    {
      w: 276,
      h: 168,
      text: 18,
      render: (total, view) => (
        <>
          <Backdrop view={view} id="scene/guards" at={[1, 0.5]} />
          <LeftShade view={view} />
          <Scratch
            view={view}
            text={String(total)}
            x={16}
            y={12}
            w={150}
            height={88}
          />
          <Label x={16} y={110} w={170} size={18} lines={2} spacing={0.03}>
            {guardsLabel(total, view)}
          </Label>
        </>
      ),
    },
  ],
});

const ITEM_BOX = { w: 240, h: 170 };

const ItemBox = ({
  view,
  x,
  y,
  width,
}: Readonly<{ view: Re7View; x: number; y: number; width: number }>) => (
  <Picture
    view={view}
    id="layer/box"
    className="re7-prop re7-itembox"
    style={{
      left: x,
      top: y,
      width,
      height: (width / ITEM_BOX.w) * ITEM_BOX.h,
    }}
  />
);

const itemBoxLabel = (total: number, { text }: Re7View) =>
  text.t("widget_re7_itembox", { count: total });

export const Re7ItemBoxWidget = re7Widget<number>({
  type: "g_re7_itembox",
  read: readTotal,
  summary: (total, { t, number }) =>
    t("widget_re7_itembox_summary", { total: number(total) }),
  layouts: [
    {
      w: 568,
      h: 352,
      text: 19,
      render: (total, view) => (
        <>
          <Backdrop view={view} id="scene/boxwall" />
          <LeftShade view={view} />
          <ItemBox view={view} x={236} y={96} width={310} />
          <Scratch
            view={view}
            text={String(total)}
            x={28}
            y={40}
            w={230}
            height={150}
          />
          <Label x={30} y={206} w={250} size={24} lines={2} spacing={0.05}>
            {itemBoxLabel(total, view)}
          </Label>
          <Words x={30} y={284} w={210} size={19} lines={2}>
            {view.text.t("widget_re7_itembox_achievement")}
          </Words>
        </>
      ),
    },
    {
      w: 276,
      h: 352,
      text: 20,
      render: (total, view) => (
        <>
          <Backdrop view={view} id="scene/boxwall" at={[0.52, 0.5]} />
          <TopShade height={190} />
          <ItemBox view={view} x={22} y={176} width={232} />
          <Scratch
            view={view}
            text={String(total)}
            x={20}
            y={12}
            w={236}
            height={84}
            align="center"
          />
          <Label
            x={10}
            y={100}
            w={256}
            size={20}
            lines={2}
            spacing={0.06}
            align="center"
          >
            {itemBoxLabel(total, view)}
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
          <Backdrop view={view} id="scene/boxwall" at={[0.5, 0.6]} />
          <ItemBox view={view} x={8} y={46} width={140} />
          <Shade
            from="left"
            stops={[
              [110, 0],
              [185, 0.88],
            ]}
          />
          <Scratch
            view={view}
            text={String(total)}
            x={148}
            y={14}
            w={120}
            height={80}
            align="center"
          />
          <Label x={138} y={104} w={136} size={16.5} lines={2} align="center">
            {itemBoxLabel(total, view)}
          </Label>
        </>
      ),
    },
    narrowLayout(
      (view) => (
        <>
          <Backdrop view={view} id="scene/boxwall" at={[0.5, 0.6]} />
          <ItemBox view={view} x={10} y={30} width={160} />
        </>
      ),
      (total, view) => (
        <Scratch view={view} text={String(total)} {...NARROW_NUMBER} />
      ),
      itemBoxLabel
    ),
  ],
});
