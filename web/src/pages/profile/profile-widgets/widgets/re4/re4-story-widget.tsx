import type { ReactNode } from "react";
import type { WidgetProps } from "../widget-props";
import { readStory } from "./re4-data";
import { glyphName, Glyphs, type GlyphStyle } from "./re4-glyphs";
import { chapterLabel, clock, isSeparateWays } from "./re4-text";
import type { Re4Story } from "./re4-types";
import { Re4Widget, type Re4View } from "./re4-widget";

const ART_POSITION: Readonly<Record<string, string>> = {
  "sw-3": "49% 50%",
  "sw-4": "0% 50%",
};
const FRAME_EDGE = "100% 50%";
const RESULT_POSITION = "49% 50%";
const LAST_CHAPTER = "5-4";

const artOf = (chapter: string) => {
  if (isSeparateWays(chapter)) return `story/art-${chapter}.webp`;
  const part = chapter === LAST_CHAPTER ? "6" : chapter[0];
  return `story/art-main-${part}.webp`;
};

function Label({ src, height }: Readonly<{ src: string; height: number }>) {
  return <img src={src} alt="" draggable={false} style={{ height }} />;
}

function Stat({
  label,
  children,
}: Readonly<{ label: ReactNode; children: ReactNode }>) {
  return (
    <div className="re4-story__stat">
      <span className="re4-story__label">{label}</span>
      {children}
    </div>
  );
}

interface StoryProps {
  view: Re4View;
  story: Re4Story;
}

function StoryCard({
  view,
  image,
  position,
  summary,
  head,
  stats,
}: Readonly<{
  view: Re4View;
  image: string;
  position: string;
  summary: string;
  head: ReactNode;
  stats: ReactNode;
}>) {
  return (
    <div
      className={view.isSmall ? "re4-story re4-story--small" : "re4-story"}
      role="img"
      aria-label={summary}
    >
      <img
        className="re4-cover"
        src={view.art(image)}
        alt=""
        draggable={false}
        style={{ objectPosition: position }}
      />
      <div className="re4-story__shade" />
      <div className="re4-story__head">{head}</div>
      <div className="re4-story__stats">{stats}</div>
    </div>
  );
}

function ChapterCard({
  view,
  story,
  chapter,
}: Readonly<StoryProps & { chapter: string }>) {
  const { art, isSmall, text } = view;
  const file = (char: string) => art(`story/digit-${glyphName(char)}.png`);
  const title: GlyphStyle = isSmall
    ? { file, width: 15, height: 18, tight: -1 }
    : { file, width: 20, height: 24, tight: -1 };
  const value: GlyphStyle = isSmall
    ? { file, width: 20, height: 24, tight: -1 }
    : { file, width: 30, height: 36, tight: -2 };
  const count: GlyphStyle = { ...value, thousands: isSmall ? 3 : 4 };
  const labelHeight = isSmall ? 12 : 18;

  return (
    <StoryCard
      view={view}
      image={artOf(chapter)}
      position={ART_POSITION[chapter] ?? FRAME_EDGE}
      summary={text.t("widget_re4_story_summary_chapter", {
        chapter: text.chapterName(chapter),
        hitRatio: story.hitRatio,
        kills: text.number(story.kills),
        deaths: text.number(story.deaths),
      })}
      head={
        <>
          <Label src={art("story/chapter.png")} height={isSmall ? 18 : 27} />
          <Glyphs text={chapterLabel(chapter)} style={title} />
        </>
      }
      stats={
        <>
          <Stat
            label={
              <Label src={art("story/hit-ratio.png")} height={labelHeight} />
            }
          >
            <Glyphs text={`${story.hitRatio}%`} style={value} />
          </Stat>
          <Stat
            label={
              <Label
                src={art("story/enemies-killed.png")}
                height={labelHeight}
              />
            }
          >
            <Glyphs text={String(story.kills)} style={count} />
          </Stat>
          {!isSmall && (
            <Stat
              label={
                <>
                  <Label src={art("story/number-of.png")} height={17.1} />
                  <Label src={art("story/times-killed.png")} height={18} />
                </>
              }
            >
              <Glyphs text={String(story.deaths)} style={count} />
            </Stat>
          )}
        </>
      }
    />
  );
}

const CLEARED_LARGE = { time: 30, digit: 24, label: 18, longLabel: 18.9 };
const CLEARED_SMALL = { time: 20, digit: 16, label: 12, longLabel: 12.6 };
const GLYPH_RATIO = 1.5;

function ClearedCard({ view, story }: Readonly<StoryProps>) {
  const { art, isSmall, text } = view;
  const scale = isSmall ? CLEARED_SMALL : CLEARED_LARGE;
  const file = (char: string) =>
    art(`story/result-${char === "%" ? "" : "digit-"}${glyphName(char)}.png`);
  const time: GlyphStyle = {
    file,
    width: scale.time,
    height: scale.time * GLYPH_RATIO,
    tight: scale.time * -0.05,
    overrides: {
      ":": { marginLeft: scale.time * -0.15, marginRight: scale.time * -0.1 },
    },
  };
  const value: GlyphStyle = {
    file,
    width: scale.digit,
    height: scale.digit * GLYPH_RATIO,
    tight: 0,
    overrides: {
      "%": {
        width: scale.digit * 1.25,
        height: scale.digit * 1.3125,
        marginBottom: scale.digit / 16,
      },
    },
  };
  const count: GlyphStyle = { ...value, thousands: isSmall ? 3 : 4 };
  const playtime = clock(story.playtimeSeconds);

  return (
    <StoryCard
      view={view}
      image="story/art-result.webp"
      position={RESULT_POSITION}
      summary={text.t(
        story.separateWays
          ? "widget_re4_story_summary_separate_ways"
          : "widget_re4_story_summary_cleared",
        {
          time: playtime,
          hitRatio: story.hitRatio,
          kills: text.number(story.kills),
          deaths: text.number(story.deaths),
        }
      )}
      head={
        <span className="re4-story__time">
          <Label
            src={art("story/result-clear-time.png")}
            height={scale.longLabel}
          />
          <Glyphs text={playtime} style={time} />
        </span>
      }
      stats={
        <>
          <Stat
            label={
              <Label
                src={art("story/result-hit-ratio.png")}
                height={scale.label}
              />
            }
          >
            <Glyphs text={`${story.hitRatio}%`} style={value} />
          </Stat>
          <Stat
            label={
              <Label
                src={art("story/result-enemies-killed.png")}
                height={scale.longLabel}
              />
            }
          >
            <Glyphs text={String(story.kills)} style={count} />
          </Stat>
          {!isSmall && (
            <Stat
              label={
                <>
                  <Label
                    src={art("story/result-number-of.png")}
                    height={scale.longLabel}
                  />
                  <Label
                    src={art("story/result-times-killed.png")}
                    height={scale.longLabel}
                  />
                </>
              }
            >
              <Glyphs text={String(story.deaths)} style={count} />
            </Stat>
          )}
        </>
      }
    />
  );
}

function EmptyCard({ view, story }: Readonly<StoryProps>) {
  const { t } = view.text;
  return (
    <div className="re4-story">
      <img
        className="re4-cover"
        src={view.art(
          story.separateWays ? "story/art-sw-1.webp" : "story/art-main-1.webp"
        )}
        alt=""
        draggable={false}
        style={{ objectPosition: FRAME_EDGE }}
      />
      <div className="re4-story__dim" />
      <div className="re4-story__empty">
        <h3>{t("widget_re4_story_empty_title")}</h3>
        {view.isMe && !view.isSmall && (
          <p>
            {t(
              story.separateWays
                ? "widget_re4_story_empty_separate_ways"
                : "widget_re4_story_empty_main"
            )}
          </p>
        )}
      </div>
    </div>
  );
}

function renderStory(view: Re4View) {
  const story = readStory(view.data);
  if (story.cleared) return <ClearedCard view={view} story={story} />;
  if (!story.completedChapter) return <EmptyCard view={view} story={story} />;
  return (
    <ChapterCard view={view} story={story} chapter={story.completedChapter} />
  );
}

export function Re4StoryWidget(props: Readonly<WidgetProps>) {
  return <Re4Widget {...props} type="g_re4_story" render={renderStory} />;
}
