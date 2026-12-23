import type { WidgetProps } from "../widget-props";
import { readMercenaries } from "./re4-data";
import { Glyphs, type GlyphStyle } from "./re4-glyphs";
import {
  readRe4Background,
  readRe4Names,
  readRe4Stage,
} from "./re4-settings-model";
import { Re4Cover, Re4Picture } from "./re4-picture";
import type { Re4Character, Re4Stage, Re4StageBest } from "./re4-types";
import { Re4Widget, type Re4View } from "./re4-widget";

const STARS = [1, 2, 3, 4, 5] as const;

const CHARACTERS: Readonly<Record<Re4Character, string>> = {
  leon: "Leon S. Kennedy",
  ada: "Ada Wong",
  krauser: "Jack Krauser",
  hunk: "HUNK",
  wesker: "Albert Wesker",
};

export const RE4_STAGE_NAMES: Readonly<Record<Re4Stage, string>> = {
  pueblo: "Pueblo",
  castle: "Castle",
  base: "Base",
  waterworld: "Waterworld",
};

type DigitSize = Omit<GlyphStyle, "file">;
type DigitSizes = Readonly<{ small: DigitSize; large: DigitSize }>;

const SCENE_DIGITS: DigitSizes = {
  small: { width: 18, height: 32, tight: -3, thousands: 3 },
  large: { width: 30, height: 54, tight: -4, thousands: 5 },
};

const STAGE_DIGITS: DigitSizes = {
  small: { width: 17, height: 30, tight: -3, thousands: 3 },
  large: { width: 26, height: 46, tight: -4, thousands: 4 },
};

const CHARACTER_BOX = {
  small: { width: 124, height: 134 },
  large: { width: 320, height: 306 },
} as const;

const digitStyle = (view: Re4View, sizes: DigitSizes): GlyphStyle => ({
  file: (char) => view.art(`mercenaries/digit-${char}.png`),
  ...(view.isSmall ? sizes.small : sizes.large),
});

function Stars({ view, earned }: Readonly<{ view: Re4View; earned: number }>) {
  return (
    <span className="re4-merc__stars">
      {STARS.map((star) => (
        <img
          key={star}
          src={view.art(
            star <= earned
              ? "mercenaries/star.png"
              : "mercenaries/star-empty.png"
          )}
          alt=""
          draggable={false}
        />
      ))}
    </span>
  );
}

const className = (view: Re4View) =>
  view.isSmall ? "re4-merc re4-merc--small" : "re4-merc";

function RunCard({
  view,
  run,
  hasNames,
}: Readonly<{ view: Re4View; run: Re4StageBest; hasNames: boolean }>) {
  const { art, isSmall, text } = view;
  const digits = digitStyle(view, SCENE_DIGITS);
  const character = CHARACTERS[run.character];
  const stage = RE4_STAGE_NAMES[run.stage];
  return (
    <div
      className={className(view)}
      role="img"
      aria-label={text.t("widget_re4_merc_summary", {
        score: text.number(run.score),
        stars: run.stars,
        stage,
        character,
      })}
    >
      <Re4Cover
        view={view}
        path={`mercenaries/scene-${run.character}.webp`}
        className="re4-cover re4-merc__scene"
      />
      <div className="re4-merc__shade" />
      <img
        className="re4-merc__wordmark"
        src={art("mercenaries/wordmark.png")}
        alt=""
        draggable={false}
      />
      <div className="re4-merc__score">
        <img
          className="re4-merc__high"
          src={art("mercenaries/high-score.png")}
          alt=""
          draggable={false}
        />
        <Glyphs text={String(run.score)} style={digits} />
        <Stars view={view} earned={run.stars} />
        {hasNames && (
          <span className="re4-merc__names">
            {isSmall ? stage : `${character} · ${stage}`}
          </span>
        )}
      </div>
    </div>
  );
}

function StageRunCard({
  view,
  run,
}: Readonly<{ view: Re4View; run: Re4StageBest }>) {
  const { art, isSmall, text } = view;
  const digits = digitStyle(view, STAGE_DIGITS);
  const character = CHARACTERS[run.character];
  const stage = RE4_STAGE_NAMES[run.stage];
  const cutout = {
    view,
    path: `mercenaries/character-${run.character}.webp`,
    ...(isSmall ? CHARACTER_BOX.small : CHARACTER_BOX.large),
    fit: "contain",
  } as const;
  return (
    <div
      className={`${className(view)} re4-merc--stage`}
      role="img"
      aria-label={text.t("widget_re4_merc_summary", {
        score: text.number(run.score),
        stars: run.stars,
        stage,
        character,
      })}
    >
      <Re4Cover view={view} path={`mercenaries/stage-${run.stage}.webp`} />
      <div className="re4-merc__shade" />
      <Re4Picture
        {...cutout}
        className="re4-merc__character re4-merc__character--silhouette"
      />
      <Re4Picture {...cutout} className="re4-merc__character" />
      <img
        className="re4-merc__wordmark"
        src={art("mercenaries/wordmark.png")}
        alt=""
        draggable={false}
      />
      <div className="re4-merc__score">
        <img
          className="re4-merc__high"
          src={art("mercenaries/high-score.png")}
          alt=""
          draggable={false}
        />
        <Glyphs text={String(run.score)} style={digits} />
        <Stars view={view} earned={run.stars} />
      </div>
      <div className="re4-merc__run">
        <p className="re4-merc__stage">{stage}</p>
        {!isSmall && <p className="re4-merc__names">{character}</p>}
      </div>
    </div>
  );
}

function EmptyRunCard({
  view,
  stage,
}: Readonly<{ view: Re4View; stage: Re4Stage | null }>) {
  const { art, text } = view;
  return (
    <div className={`${className(view)} re4-merc--empty`}>
      <Re4Cover view={view} path="mercenaries/empty.webp" />
      <div className="re4-merc__dim" />
      <img
        className="re4-merc__wordmark"
        src={art("mercenaries/wordmark.png")}
        alt=""
        draggable={false}
      />
      <div className="re4-merc__score" aria-hidden>
        <img
          className="re4-merc__high"
          src={art("mercenaries/high-score.png")}
          alt=""
          draggable={false}
        />
        <img
          className="re4-merc__dash"
          src={art("mercenaries/digit-dash.png")}
          alt=""
          draggable={false}
        />
        <Stars view={view} earned={0} />
      </div>
      <div className="re4-merc__message">
        <h3>
          {stage
            ? text.t("widget_re4_merc_empty_stage", {
                stage: RE4_STAGE_NAMES[stage],
              })
            : text.t("widget_re4_merc_empty_title")}
        </h3>
        {view.isMe && !view.isSmall && (
          <p>{text.t("widget_re4_merc_empty_text")}</p>
        )}
      </div>
    </div>
  );
}

export function Re4MercenariesWidget(props: Readonly<WidgetProps>) {
  const picked = readRe4Stage(props.settings);
  const hasNames = readRe4Names(props.settings);
  const isOnStage = readRe4Background(props.settings) === "stage";
  return (
    <Re4Widget
      {...props}
      type="g_re4_merc"
      render={(view) => {
        const { best, stages } = readMercenaries(view.data);
        const shown = picked ?? best;
        const run = stages.find(({ stage }) => stage === shown);
        if (!run) return <EmptyRunCard view={view} stage={picked} />;
        return isOnStage ? (
          <StageRunCard view={view} run={run} />
        ) : (
          <RunCard view={view} run={run} hasNames={hasNames} />
        );
      }}
    />
  );
}
