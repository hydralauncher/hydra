import cn from "classnames";
import { clock, count, orNull, readTotal } from "./re7-data";
import { TIGHT_SPACING } from "./re7-layout";
import {
  Backdrop,
  Label,
  Line,
  Note,
  Picture,
  Scratch,
  Tally,
  Torch,
} from "./re7-parts";
import { re7Widget } from "./re7-widget";

const EVERYWHERE_TOTAL = 20;
const NAME_WIDTH = 330;

export const Re7EverywhereWidget = re7Widget({
  type: "g_re7_everywhere",
  read: (data) => orNull(count(data.destroyed)),
  summary: (total, { t }) =>
    t("widget_re7_everywhere_summary", { total, all: EVERYWHERE_TOTAL }),
  render: (total, view) => {
    const { box, isWide, isSmall, text } = view;
    const name = text.t("widget_re7_mr_everywhere");
    if (isSmall) {
      const isTall = box.h > box.w;
      const width = isTall ? box.w - 32 : box.w - 124;
      return (
        <>
          <Picture
            view={view}
            id="scene/everywheresmall"
            className={cn("re7-everywhere__face", {
              "re7-everywhere__face--tall": isTall,
            })}
          />
          <div
            className={isTall ? "re7-foot" : "re7-beside"}
            style={isTall ? undefined : { left: 112 }}
          >
            <Scratch
              view={view}
              text={`${total}/${EVERYWHERE_TOTAL}`}
              height={isTall ? 72 : 66}
              width={width}
              tone="blood"
            />
            <Label width={width} size={18} spacing={TIGHT_SPACING}>
              {name}
            </Label>
          </div>
        </>
      );
    }
    const smashed = text.t("widget_re7_bobbleheads", { count: total });
    const of = text.t("widget_re7_of", { total: EVERYWHERE_TOTAL });
    if (!isWide) {
      return (
        <>
          <Backdrop
            view={view}
            id="scene/everywhere"
            at="100% 50%"
            className="re7-everywhere__near"
          />
          <Torch x="70%" y="38%" reach={520} fails />
          <span className="re7-shade-foot" />
          <div className="re7-everywhere__column">
            <Scratch
              view={view}
              text={String(total)}
              height={150}
              width={116}
              tone="blood"
            />
            <Label width={116} size={32}>
              {of}
            </Label>
            <Tally
              view={view}
              count={total}
              height={40}
              step={20}
              tone="bone"
            />
          </div>
          <div className="re7-foot">
            <Label width={box.w - 40} size={28} spacing={TIGHT_SPACING}>
              {name}
            </Label>
            <Line width={box.w - 40} size={21} className="re7-dim">
              {smashed}
            </Line>
          </div>
        </>
      );
    }
    return (
      <>
        <Backdrop view={view} id="scene/everywhere" at="100% 50%" />
        <span className="re7-shade-left" />
        <Torch x="62%" y="38%" reach={620} fails />
        <div className="re7-everywhere">
          <div className="re7-everywhere__figure">
            <Scratch
              view={view}
              text={String(total)}
              height={250}
              width={180}
              tone="blood"
            />
            <Label width={122} size={42}>
              {of}
            </Label>
          </div>
          <Label width={NAME_WIDTH} size={29} spacing={TIGHT_SPACING}>
            {name}
          </Label>
          <Line width={NAME_WIDTH} size={22} className="re7-dim">
            {smashed}
          </Line>
          <div className="re7-everywhere__tally">
            <Tally
              view={view}
              count={total}
              height={66}
              step={26}
              tone="bone"
            />
          </div>
        </div>
      </>
    );
  },
});

const SPEEDRUN_SECONDS = 4 * 3600;

export const Re7ClockWidget = re7Widget({
  type: "g_re7_clock",
  read: (data) => {
    const seconds = Math.floor(count(data.playtimeSeconds));
    return seconds ? { seconds, difficulty: data.difficulty } : null;
  },
  summary: ({ seconds }, { t }) =>
    t("widget_re7_clock_summary", { time: clock(seconds) }),
  render: ({ seconds, difficulty }, view) => {
    const { box, text } = view;
    const width = box.w - 24;
    const isOver = seconds > SPEEDRUN_SECONDS;
    const level =
      difficulty === "casual" ||
      difficulty === "normal" ||
      difficulty === "hard"
        ? text.t(`widget_re7_difficulty_${difficulty}`)
        : null;
    const title = text.t("widget_re7_story_time");
    return (
      <>
        <Backdrop view={view} id="scene/clock" />
        <span className="re7-shade-foot" />
        <Torch x="50%" y="42%" reach={560} fails />
        <div className="re7-top">
          <Line width={width} size={66}>
            {clock(seconds)}
          </Line>
          <Label
            width={width}
            size={20}
            spacing={TIGHT_SPACING}
            className="re7-dim"
          >
            {level ? `${title}, ${level}` : title}
          </Label>
        </div>
        <div className="re7-foot">
          <Note size={18}>
            {text.t(
              isOver ? "widget_re7_speedrun_over" : "widget_re7_speedrun_left",
              { time: clock(Math.abs(SPEEDRUN_SECONDS - seconds)) }
            )}
          </Note>
          <Note size={18}>{text.t("widget_re7_speedrun_name")}</Note>
        </div>
      </>
    );
  },
});

export const Re7HealingWidget = re7Widget({
  type: "g_re7_healing",
  read: readTotal,
  summary: (total, { t, number }) =>
    t("widget_re7_healing_summary", { total: number(total) }),
  render: (total, view) => (
    <>
      <Backdrop view={view} id="scene/healing" at="50% 100%" />
      <span className="re7-shade-top" />
      <div className="re7-top">
        <Scratch
          view={view}
          text={String(total)}
          height={128}
          width={view.box.w - 48}
        />
        {["widget_re7_healing_1", "widget_re7_healing_2"].map((key) => (
          <Label key={key} width={view.box.w - 24} size={24}>
            {view.text.t(key, { count: total })}
          </Label>
        ))}
      </div>
    </>
  ),
});

export const Re7GuardsWidget = re7Widget({
  type: "g_re7_guards",
  read: readTotal,
  summary: (total, { t, number }) =>
    t("widget_re7_guards_summary", { total: number(total) }),
  render: (total, view) => (
    <>
      <Backdrop view={view} id="scene/guards" at="100% 50%" />
      <span className="re7-shade-left" />
      <div className="re7-strip">
        <Scratch
          view={view}
          text={String(total)}
          height={104}
          width={view.box.w * 0.5}
        />
        <Label width={view.box.w * 0.72} size={23}>
          {view.text.t("widget_re7_attacks_guarded", { count: total })}
        </Label>
      </div>
    </>
  ),
});

export const Re7ItemBoxWidget = re7Widget({
  type: "g_re7_itembox",
  read: readTotal,
  summary: (total, { t, number }) =>
    t("widget_re7_itembox_summary", { total: number(total) }),
  render: (total, view) => {
    const width = view.box.w - 24;
    return (
      <>
        <Backdrop view={view} id="scene/itembox" at="50% 100%" />
        <span className="re7-shade-foot" />
        <div className="re7-top">
          <Scratch
            view={view}
            text={String(total)}
            height={104}
            width={width - 24}
          />
          <Note size={21} className="re7-note--caps">
            {view.text.t("widget_re7_itembox_openings", { count: total })}
          </Note>
        </div>
        <div className="re7-foot">
          <Note size={18}>{view.text.t("widget_re7_resource_manager")}</Note>
        </div>
      </>
    );
  },
});

export const Re7DoorsWidget = re7Widget({
  type: "g_re7_doors",
  read: readTotal,
  summary: (total, { t, number }) =>
    t("widget_re7_doors_summary", { total: number(total) }),
  render: (total, view) => (
    <>
      <Backdrop view={view} id="scene/doors" at="100% 50%" />
      <span className="re7-shade-left" />
      <div className="re7-side">
        <Scratch
          view={view}
          text={String(total)}
          height={150}
          width={view.box.w * 0.52}
          tone="blood"
        />
        {["widget_re7_doors_1", "widget_re7_doors_2"].map((key) => (
          <Label key={key} width={view.box.w * 0.5} size={32}>
            {view.text.t(key, { count: total })}
          </Label>
        ))}
      </div>
    </>
  ),
});

export const Re7RestartsWidget = re7Widget({
  type: "g_re7_restarts",
  read: (data) =>
    typeof data.restarts === "number" && data.restarts >= 0
      ? { total: Math.floor(data.restarts) }
      : null,
  summary: ({ total }, { t, number }) =>
    t("widget_re7_restarts_summary", { total: number(total) }),
  render: ({ total }, view) => (
    <>
      <Backdrop view={view} id="table/red" />
      <span className="re7-restarts__dark" />
      <div className="re7-restarts">
        <Picture view={view} id="ui/dead" className="re7-restarts__dead" />
        <Scratch
          view={view}
          text={String(total)}
          height={Math.min(82, view.box.h - 88)}
          width={view.box.w - 48}
          tone="blood"
        />
        <Label width={view.box.w - 32} size={20}>
          {view.text.t("widget_re7_restarts", { count: total })}
        </Label>
      </div>
    </>
  ),
});
