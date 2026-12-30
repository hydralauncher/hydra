import type { CSSProperties } from "react";
import cn from "classnames";
import {
  readEpisodes,
  readScenes,
  EPISODES,
  PHOTOS_PER_EPISODE,
  FIT_TITLE_PX,
  FIT_NAME_PX,
} from "./lis-data";
import { sceneIndex } from "./lis-lookup";
import { isWide } from "./lis-geometry";
import { lisWidget, type LisView } from "./lis-widget";
import {
  Art,
  Leaf,
  Scratch,
  SceneArt,
  Selection,
  Tip,
  ragged,
  spoken,
  tipProps,
} from "./lis-parts";

type Scenes = NonNullable<ReturnType<typeof readScenes>>;
type Episodes = ReturnType<typeof readEpisodes>;

const ROW_SCENES = { least: 3, most: 8, each: 150 };
const GRID_ROWS = 2;
const INFO_ROWS = 3;
const MIN_SEGMENT_SECONDS = 30;
const CARD_SEED = 20;
const SLICE_WIDTH = 110;

const columns = (count: number) => ({ "--lis-n": count }) as CSSProperties;

function Scenes({ value, view }: Readonly<{ value: Scenes; view: LisView }>) {
  const { z, w, t, n, time, data, text } = view;
  const scenes = value.scenes.flatMap((scene) => {
    const at = sceneIndex(data, scene);
    return at >= 0 ? [{ ...scene, at, title: text.sc[at] ?? scene.name }] : [];
  });
  const rows = (scene: (typeof scenes)[number]): [string, string][] => [
    [t("widget_lis_time_spent"), time(scene.seconds)],
    [t("widget_lis_rewinds"), n(scene.rewinds)],
    ...(scene.hints
      ? [[t("widget_lis_hints"), n(scene.hints)] as [string, string]]
      : []),
  ];
  const longest = [...scenes].sort((a, b) => b.seconds - a.seconds);

  const polaroid = (scene: (typeof scenes)[number], i: number) => {
    const info: [string, string][] = [
      ...rows(scene).slice(1),
      [t("widget_lis_episodes"), String(scene.episode)] as [string, string],
    ].slice(0, INFO_ROWS) as [string, string][];
    return (
      <div
        key={`${scene.id}-${scene.name}`}
        className="lis-pol lis-host"
        {...tipProps(spoken(`${scene.title} ${time(scene.seconds)}`, info), i)}
      >
        <div className="lis-im lis-cv">
          <SceneArt index={scene.at} />
        </div>
        <p>{scene.title}</p>
        <b>{time(scene.seconds)}</b>
        <Tip rows={info} />
      </div>
    );
  };

  if (z === "4x1") {
    const count = Math.max(
      ROW_SCENES.least,
      Math.min(ROW_SCENES.most, Math.round((w - 30) / ROW_SCENES.each))
    );
    return (
      <>
        <Scratch kind={2} />
        <div className="lis-s5 lis-rov" style={columns(count)}>
          {longest.slice(0, count).map((scene, i) => polaroid(scene, i))}
        </div>
      </>
    );
  }
  if (z === "2x2") {
    const count = isWide(w) ? 3 : 2;
    return (
      <>
        <Leaf />
        <div className="lis-hd">
          <span className="lis-h" data-fit={FIT_TITLE_PX}>
            {t("widget_lis_longest")}
          </span>
        </div>
        <div className="lis-s4 lis-rov" style={columns(count)}>
          {longest
            .slice(0, count * GRID_ROWS)
            .map((scene, i) => polaroid(scene, i))}
        </div>
      </>
    );
  }
  return (
    <>
      <Leaf />
      <div className={cn("lis-tl lis-rov", { "lis-small": !isWide(w) })}>
        {EPISODES.map((episode, i) => {
          const mine = scenes.filter((scene) => scene.episode === episode);
          return (
            <div key={episode}>
              <div className="lis-t">
                <b data-fit={FIT_NAME_PX}>{text.ept[i]}</b>
                <small>
                  {mine.length
                    ? time(value.times[i] ?? 0)
                    : t("widget_lis_episode", { number: episode })}
                </small>
              </div>
              {mine.length ? (
                <div className="lis-seg">
                  {mine.map((scene, at) => (
                    <span
                      key={`${scene.id}-${scene.name}`}
                      className="lis-cv lis-host"
                      style={{
                        flexGrow: Math.max(scene.seconds, MIN_SEGMENT_SECONDS),
                      }}
                      {...tipProps(spoken(scene.title, rows(scene)), at)}
                    >
                      <SceneArt index={scene.at} />
                      <Tip title={scene.title} rows={rows(scene)} />
                    </span>
                  ))}
                </div>
              ) : (
                <div className="lis-seg lis-no">
                  {t("widget_lis_not_reached")}
                </div>
              )}
            </div>
          );
        })}
      </div>
    </>
  );
}

function EpisodesCard({
  value,
  view,
}: Readonly<{ value: Episodes; view: LisView }>) {
  const { z, w, t, n, time, text, art } = view;
  const image = (episode: number) => {
    const src = art.src(`e${episode}`);
    return src ? { backgroundImage: `url("${src}")` } : undefined;
  };
  if (z === "2x1") {
    const episode = value.current;
    return (
      <div className="lis-ep1">
        <div className="lis-cutb" style={ragged(w, 168, 11, [3, 3, 3, 3])}>
          <div className="lis-im" style={image(episode)} />
          <div className="lis-dk" />
        </div>
        <Selection />
        <Art id="logo" className="lis-lg" />
        <div className="lis-x lis-wob">
          <div>
            <small>{t("widget_lis_episode", { number: episode })}</small>
            <b>{text.ept[episode - 1]}</b>
          </div>
          <small>
            {t("widget_lis_played")} {time(value.playTime)}
          </small>
        </div>
      </div>
    );
  }
  const card = (w - 4) / EPISODES.length;
  const slice = card < SLICE_WIDTH;
  return (
    <div className={cn("lis-ep5 lis-rov", { "lis-slices": slice })}>
      {EPISODES.map((number, i) => {
        const episode = value.episodes[i];
        const played = episode?.playTime ?? 0;
        let state = "";
        if (episode?.finished) state = t("widget_lis_finished");
        else if (!played) state = t("widget_lis_not_reached");
        const rows: [string, string][] =
          episode && played
            ? [
                [
                  t("widget_lis_photos"),
                  `${episode.photos}/${PHOTOS_PER_EPISODE}`,
                ],
                [t("widget_lis_rewinds"), n(episode.rewinds)],
                [t("widget_lis_documents"), n(episode.documents)],
              ]
            : [];
        const name = text.ept[i] ?? "";
        const states = state ? [state] : [];
        const heading = t("widget_lis_episode", { number });
        return (
          <div
            key={number}
            className={`lis-host${played ? "" : " lis-no"}`}
            {...tipProps(spoken(`${heading} ${name}`, rows, states), i)}
          >
            <div
              className="lis-cp"
              style={ragged(card, 168, CARD_SEED + i, [3, 2.5, 3, 2.5])}
            >
              <div className="lis-im" style={image(number)} />
              <div className="lis-dk" />
            </div>
            <Selection />
            <div className="lis-x lis-wob">
              {slice ? (
                <b>{number}</b>
              ) : (
                <>
                  <small>{heading}</small>
                  <b data-fit="13">{name}</b>
                </>
              )}
              {played > 0 && <small>{time(played)}</small>}
            </div>
            <Tip
              title={slice ? name : state || undefined}
              rows={rows}
              notes={slice ? states : undefined}
            />
          </div>
        );
      })}
    </div>
  );
}

export const LisScenesWidget = lisWidget({
  type: "g_lis_scenes",
  read: readScenes,
  render: (value, view) => <Scenes value={value} view={view} />,
});

export const LisEpisodesWidget = lisWidget({
  type: "g_lis_episodes",
  read: readEpisodes,
  render: (value, view) => <EpisodesCard value={value} view={view} />,
});
