import { clock, count, orNull, readStages, readTotal } from "./re7-data";
import { fitGrid, TIGHT_SPACING, TWO_COLUMN_MIN_PX } from "./re7-layout";
import {
  Backdrop,
  Bar,
  Label,
  Line,
  Note,
  Picture,
  Scratch,
  Torch,
} from "./re7-parts";
import { re7Widget } from "./re7-widget";

export const Re7TwentyOneWidget = re7Widget({
  type: "g_re7_twentyone",
  read: readTotal,
  summary: (total, { t, number }) =>
    t("widget_re7_twentyone_summary", { total: number(total) }),
  render: (total, view) => {
    const { box, isWide, text } = view;
    const width = box.w * 0.4;
    return (
      <>
        <Backdrop
          view={view}
          id="scene/twentyone"
          at="100% 50%"
          className={isWide ? undefined : "re7-twentyone__cards"}
        />
        {isWide && <span className="re7-shade-left" />}
        <Torch
          x="65%"
          y={isWide ? "45%" : "60%"}
          reach={isWide ? 620 : 420}
          fails
        />
        <div className={isWide ? "re7-side" : "re7-head"}>
          <Scratch
            view={view}
            text={String(total)}
            height={isWide ? 158 : 96}
            width={width}
          />
          <div>
            {["widget_re7_twentyone_1", "widget_re7_twentyone_2"].map((key) => (
              <Label key={key} width={width} size={29}>
                {text.t(key, { count: total })}
              </Label>
            ))}
          </div>
        </div>
      </>
    );
  },
});

export const Re7TrumpsWidget = re7Widget({
  type: "g_re7_trumps",
  read: readTotal,
  summary: (total, { t, number }) =>
    t("widget_re7_trumps_summary", { total: number(total) }),
  render: (total, view) => {
    const isTall = view.box.h > view.box.w;
    const width = isTall ? view.box.w - 32 : view.box.w - 132;
    return (
      <>
        <Backdrop view={view} id="scene/trumps" at="0 0" />
        {isTall && <span className="re7-shade-foot" />}
        <div
          className={isTall ? "re7-foot" : "re7-beside"}
          style={isTall ? undefined : { left: 120 }}
        >
          <Scratch
            view={view}
            text={String(total)}
            height={isTall ? 62 : 86}
            width={width}
            tone="blood"
          />
          {["widget_re7_trumps_1", "widget_re7_trumps_2"].map((key) => (
            <Label key={key} width={width} size={18} spacing={TIGHT_SPACING}>
              {view.text.t(key, { count: total })}
            </Label>
          ))}
        </div>
      </>
    );
  },
});

export const Re7NightmareWidget = re7Widget({
  type: "g_re7_nightmare",
  read: (data) => {
    const high = count(data.highScore);
    return high ? { high, total: orNull(count(data.totalScore)) } : null;
  },
  summary: ({ high }, { t, number }) =>
    t("widget_re7_nightmare_summary", { score: number(high) }),
  render: ({ high, total }, view) => {
    const { t, number } = view.text;
    const width = view.box.w - 24;
    return (
      <>
        <Backdrop view={view} id="scene/nightmare" />
        <span className="re7-shade-low" />
        <div className="re7-foot re7-nightmare">
          <Line width={width} size={68}>
            {number(high)}
          </Line>
          <Label width={width} size={23}>
            {t("widget_re7_nightmare_1")}
          </Label>
          <Label width={width} size={23}>
            {t("widget_re7_nightmare_2")}
          </Label>
          {total && (
            <Line width={width} size={18} className="re7-dim">
              {t("widget_re7_nightmare_total", { score: number(total) })}
            </Line>
          )}
        </div>
      </>
    );
  },
});

const MAX_STAGES = 8;

export const Re7BirthdayWidget = re7Widget({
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
  render: ({ stages, fastest }, view) => {
    const { box, isWide, text } = view;
    const slowest = Math.max(...stages.map(({ seconds }) => seconds));
    const isDouble = box.w >= TWO_COLUMN_MIN_PX;
    const width = isWide ? 420 : box.w - 48;
    return (
      <>
        <Backdrop view={view} id="scene/birthday" at="64% 0" />
        <span className="re7-shade-birthday" />
        <div className="re7-birthday__head">
          <Line width={width} size={isWide ? 128 : 92}>
            {clock(fastest.seconds)}
          </Line>
          <Label width={width} size={22}>
            {text.t("widget_re7_birthday_fastest")}
          </Label>
          <Line width={width} size={20} className="re7-dim">
            {text.t("widget_re7_birthday_stage", { stage: fastest.stage })}
          </Line>
        </div>
        <div
          className="re7-birthday__stages"
          style={{
            gridTemplateColumns: isDouble ? "1fr 1fr" : "1fr",
            gridTemplateRows: isDouble
              ? `repeat(${Math.ceil(stages.length / 2)}, 40px)`
              : `repeat(${stages.length}, 30px)`,
          }}
        >
          {stages.map((stage, index) => (
            <div
              key={stage.stage}
              className={
                stage === fastest ? "re7-birthday__fastest" : undefined
              }
            >
              <Line width={86} size={18}>
                {text.t("widget_re7_birthday_stage", { stage: stage.stage })}
              </Line>
              <Bar
                share={stage.seconds / slowest}
                isTop={stage === fastest}
                index={index}
              />
              <Line width={64} size={20}>
                {clock(stage.seconds)}
              </Line>
            </div>
          ))}
        </div>
      </>
    );
  },
});

const FOODS_TOTAL = 19;
const CAKE_GAP = 8;
const MAX_CAKE_SCALE = 1.6;

export const Re7FoodsWidget = re7Widget({
  type: "g_re7_foods",
  read: (data) => orNull(Math.min(count(data.found), FOODS_TOTAL)),
  summary: (found, { t }) =>
    t("widget_re7_foods_summary", { total: found, all: FOODS_TOTAL }),
  render: (found, view) => {
    const { box, isWide } = view;
    const figure = isWide ? 244 : 124;
    const cake = view.art.item("item/cake");
    const cell = { w: (cake?.w ?? 1) + CAKE_GAP, h: (cake?.h ?? 1) + CAKE_GAP };
    const { columns, scale } = fitGrid(
      FOODS_TOTAL,
      cell,
      { w: box.w - figure - 36, h: box.h - 20 },
      MAX_CAKE_SCALE
    );
    return (
      <>
        <Backdrop view={view} id="scene/foods" />
        <div className="re7-foods__head" style={{ width: figure }}>
          <Scratch
            view={view}
            text={`${found}/${FOODS_TOTAL}`}
            height={92}
            width={figure - 8}
            tone="blood"
          />
          <Note size={isWide ? 22 : 17} className="re7-note--caps">
            {view.text.t("widget_re7_birthday_foods")}
          </Note>
        </div>
        <div
          className="re7-foods__plates"
          style={{
            left: figure + 24,
            gridTemplateColumns: `repeat(${columns}, ${cell.w * scale}px)`,
          }}
        >
          {Array.from({ length: FOODS_TOTAL }, (_, index) => (
            <Picture
              key={index}
              view={view}
              id="item/cake"
              className={index < found ? undefined : "re7-unlit"}
              style={{
                width: (cake?.w ?? 0) * scale,
                height: (cake?.h ?? 0) * scale,
                margin: (CAKE_GAP * scale) / 2,
              }}
            />
          ))}
        </div>
      </>
    );
  },
});
