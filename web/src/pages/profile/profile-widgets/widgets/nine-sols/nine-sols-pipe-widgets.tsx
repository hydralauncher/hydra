import type { CSSProperties } from "react";
import cn from "classnames";
import { delay, Picture } from "../slot-game/stats-parts";
import { amount } from "./nine-sols-data";
import { isNarrow, isRow } from "./nine-sols-layout";
import { Comic, Frames, Label, Note, Toy } from "./nine-sols-parts";
import { nineSolsWidget, type NineSolsView } from "./nine-sols-widget";

const DOSE_STAGGER_SECONDS = 0.03;
const MAX_HEALS = 8;
const STARTING_HEALS = 2;
const MAX_PIPE_LEVEL = 8;
const MAX_QI = 5;
const DOSES = Array.from({ length: MAX_HEALS }, (_, index) => index);
const TALISMANS = Array.from({ length: MAX_QI }, (_, index) => index);
const TALISMAN_TILT_DEGREES = 7;
const SMOKE = { frames: 8, seconds: 1.6 };
const THROW = { frames: 16, seconds: 1.5 };
const YI_SMOKE_PX = { small: 160, row: 166, column: 199, tall: 302 };
const HEALS_LAYOUT = {
  row: { figurePx: 100, figure: 128, label: 32, paddingX: 34 },
  narrowRow: { figurePx: 74, yiPx: 104 },
  column: {
    figurePx: 88,
    figure: 116,
    label: 34,
    paddingX: 36,
    dosesPaddingX: 24,
  },
  tall: { textShare: 0.46, figure: 176, label: 32, yiShare: 0.53 },
  small: { figurePx: 100, figure: 108, label: 32 },
  doseMaxPx: 32,
  doseGap: 2,
};
const PIPE_NOTE_SIZE = 18;
const QI_THROW_MIN_PX = 500;
const QI_LAYOUT = {
  small: { figureShare: 0.4, figure: 68, labelShare: 0.9, openDegrees: 11 },
  throw: { figureShare: 0.3, figure: 96, labelShare: 0.33, openDegrees: 16 },
  label: 28,
};
const THROW_YI_PX = 131;

interface Heals {
  charges: number;
  pipeLevel: number;
}

interface HealsProps {
  value: Heals;
  view: NineSolsView;
}

const YiSmoking = ({
  view,
  width,
}: Readonly<{ view: NineSolsView; width: number }>) => (
  <Frames
    view={view}
    id="strip/smoke"
    count={SMOKE.frames}
    seconds={SMOKE.seconds}
    width={width}
    className="nine-sols-heals__yi"
  />
);

const Doses = ({
  view,
  charges,
  width,
}: Readonly<{ view: NineSolsView; charges: number; width: number }>) => (
  <span className="nine-sols-heals__doses">
    {DOSES.map((dose) => (
      <Picture
        key={dose}
        view={view}
        id="ui/dose"
        className={
          dose < charges ? "nine-sols-dose" : "nine-sols-dose--missing"
        }
        style={{
          width: Math.min(
            HEALS_LAYOUT.doseMaxPx,
            width / MAX_HEALS - HEALS_LAYOUT.doseGap
          ),
          height: "auto",
          ...delay(dose * DOSE_STAGGER_SECONDS),
        }}
      />
    ))}
  </span>
);

const PipeNotes = ({
  value: { charges, pipeLevel },
  view: { text },
  width,
}: Readonly<HealsProps & { width: number }>) => (
  <>
    <Note width={width} size={PIPE_NOTE_SIZE}>
      {text.t("widget_nine_sols_pipe_vials", {
        total: Math.max(charges - STARTING_HEALS, 0),
        all: MAX_HEALS - STARTING_HEALS,
      })}
    </Note>
    <Note
      width={width}
      size={PIPE_NOTE_SIZE}
      className="nine-sols-heals__level"
    >
      {text.t("widget_nine_sols_pipe_level", {
        level: pipeLevel,
        all: MAX_PIPE_LEVEL,
      })}
    </Note>
  </>
);

function HealsRow({ value, view }: Readonly<HealsProps>) {
  const { box, isWide, text } = view;
  const { row, narrowRow } = HEALS_LAYOUT;
  const figurePx = isWide ? row.figurePx : narrowRow.figurePx;
  const yiPx = isWide ? YI_SMOKE_PX.row : narrowRow.yiPx;
  const width = box.w - yiPx - figurePx - row.paddingX;
  return (
    <div className="nine-sols-heals">
      <Comic
        width={figurePx}
        size={row.figure}
        className="nine-sols-heals__figure"
      >
        {text.number(value.charges)}
      </Comic>
      <div className="nine-sols-heals__text" style={{ width }}>
        <Label width={width} size={row.label}>
          {text.t("widget_nine_sols_heals_loaded")}
        </Label>
        <Doses view={view} charges={value.charges} width={width} />
        <PipeNotes value={value} view={view} width={width} />
      </div>
      <YiSmoking view={view} width={yiPx} />
    </div>
  );
}

function HealsSmall({ value, view }: Readonly<HealsProps>) {
  const { figurePx, figure, label } = HEALS_LAYOUT.small;
  return (
    <div className="nine-sols-heals nine-sols-heals--small">
      <div className="nine-sols-heals__text">
        <Comic
          width={figurePx}
          size={figure}
          className="nine-sols-heals__figure"
        >
          {view.text.number(value.charges)}
        </Comic>
        <Label width={figurePx} size={label}>
          {view.text.t("widget_nine_sols_heals")}
        </Label>
      </div>
      <YiSmoking view={view} width={YI_SMOKE_PX.small} />
    </div>
  );
}

function HealsColumn({ value, view }: Readonly<HealsProps>) {
  const { box, text } = view;
  const { figurePx, figure, label, paddingX, dosesPaddingX } =
    HEALS_LAYOUT.column;
  return (
    <div className="nine-sols-heals nine-sols-heals--column">
      <div className="nine-sols-heals__top">
        <Comic
          width={figurePx}
          size={figure}
          className="nine-sols-heals__figure"
        >
          {text.number(value.charges)}
        </Comic>
        <Label width={box.w - figurePx - paddingX} size={label} wraps>
          {text.t("widget_nine_sols_heals_loaded")}
        </Label>
      </div>
      <Doses
        view={view}
        charges={value.charges}
        width={box.w - dosesPaddingX}
      />
      <YiSmoking view={view} width={YI_SMOKE_PX.column} />
    </div>
  );
}

function HealsTall({ value, view }: Readonly<HealsProps>) {
  const { box, text } = view;
  const { textShare, figure, label, yiShare } = HEALS_LAYOUT.tall;
  const width = box.w * textShare;
  return (
    <div className="nine-sols-heals nine-sols-heals--tall">
      <div className="nine-sols-heals__text" style={{ width }}>
        <Comic width={width} size={figure} className="nine-sols-heals__figure">
          {text.number(value.charges)}
        </Comic>
        <Label width={width} size={label}>
          {text.t("widget_nine_sols_heals_loaded")}
        </Label>
        <Doses view={view} charges={value.charges} width={width} />
        <PipeNotes value={value} view={view} width={width} />
      </div>
      <YiSmoking
        view={view}
        width={Math.min(YI_SMOKE_PX.tall, box.w * yiShare)}
      />
    </div>
  );
}

const healsCard = (box: NineSolsView["box"]) => {
  if (isRow(box)) return isNarrow(box) ? HealsSmall : HealsRow;
  return isNarrow(box) ? HealsColumn : HealsTall;
};

export const NineSolsHealsWidget = nineSolsWidget({
  type: "g_nine_sols_heals",
  read: (data) => {
    const charges = amount(data.charges);
    return charges ? { charges, pipeLevel: amount(data.pipeLevel) ?? 0 } : null;
  },
  summary: ({ charges, pipeLevel }, { t }) =>
    t("widget_nine_sols_heals_summary", {
      charges,
      all: MAX_HEALS,
      level: pipeLevel,
      max: MAX_PIPE_LEVEL,
    }),
  render: (value, view) => {
    const Card = healsCard(view.box);
    return <Card value={value} view={view} />;
  },
});

export const NineSolsQiWidget = nineSolsWidget({
  type: "g_nine_sols_qi",
  hasControls: true,
  read: (data) => amount(data.charges) || null,
  summary: (charges, { t }) =>
    t("widget_nine_sols_qi_summary", { charges, all: MAX_QI }),
  render: (charges, view) => {
    const { box, text } = view;
    const hasThrow = box.w >= QI_THROW_MIN_PX;
    const { figureShare, figure, labelShare, openDegrees } =
      QI_LAYOUT[hasThrow ? "throw" : "small"];
    return (
      <div className={cn("nine-sols-qi", { "nine-sols-qi--throw": hasThrow })}>
        <Comic
          width={box.w * figureShare}
          size={figure}
          className="nine-sols-qi__figure"
        >
          {`${charges}/${MAX_QI}`}
        </Comic>
        <Label
          width={box.w * labelShare}
          size={QI_LAYOUT.label}
          className="nine-sols-qi__label"
        >
          {text.t("widget_nine_sols_qi_charges")}
        </Label>
        <Toy
          label={text.t("widget_nine_sols_open_talismans")}
          className="nine-sols-qi__toy"
        >
          {(plays) => (
            <>
              <span className="nine-sols-qi__fan">
                {TALISMANS.map((index) => {
                  const place = index - (MAX_QI - 1) / 2;
                  return (
                    <Picture
                      key={index}
                      view={view}
                      id="ui/talisman"
                      className={
                        index < charges ? undefined : "nine-sols-qi__missing"
                      }
                      style={
                        {
                          rotate: `${place * TALISMAN_TILT_DEGREES}deg`,
                          "--open": `${place * openDegrees}deg`,
                        } as CSSProperties
                      }
                    />
                  );
                })}
              </span>
              {hasThrow && (
                <Frames
                  view={view}
                  id="strip/talisman"
                  count={THROW.frames}
                  seconds={THROW.seconds}
                  width={THROW_YI_PX}
                  plays={plays}
                />
              )}
            </>
          )}
        </Toy>
      </div>
    );
  },
});
