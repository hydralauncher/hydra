import { useEffect, useRef, useState } from "react";
import cn from "classnames";
import { readId, readNum } from "../slot-game/raw-read";
import { heroName, readText } from "./p3r-data";
import { Dg, Fit, formatNumber, pick, playTime, useP3R } from "./p3r-kit";
import { Tile } from "./p3r-tile";
import type { P3RCardProps } from "./p3r-widget";

const INTRO_WAIT_MS = 1600;

function useHeroVideos(aigis: boolean, wide: boolean) {
  const { art } = useP3R();
  const water = useRef<HTMLVideoElement>(null);
  const intro = useRef<HTMLVideoElement>(null);
  const loop = useRef<HTMLVideoElement>(null);
  const [started, setStarted] = useState(false);
  const [looping, setLooping] = useState(false);
  let introId = wide ? "vSm" : "vS";
  if (aigis) introId = wide ? "vSw" : "vSx";
  const introUrl = art.src(introId);
  const loopUrl = art.src(aigis ? "vLx" : "vL");
  const waterUrl = art.src(aigis ? "vWx" : "vW");

  useEffect(() => {
    const videos = [water.current, intro.current, loop.current];
    const [waterVideo, introVideo, loopVideo] = videos;
    if (!waterVideo || !introVideo || !loopVideo) return;
    setLooping(false);
    let current = introVideo;
    const play = (video: HTMLVideoElement) => {
      video.play()?.catch(() => undefined);
    };
    const swap = () => {
      current = loopVideo;
      loopVideo.currentTime = 0;
      loopVideo
        .play()
        ?.then(() => setLooping(true))
        .catch(() => setLooping(true));
    };
    const begin = () => setStarted(true);
    const timer = window.setTimeout(begin, INTRO_WAIT_MS);
    introVideo.addEventListener("playing", begin, { once: true });
    introVideo.addEventListener("ended", swap, { once: true });
    play(waterVideo);
    introVideo.play()?.catch(swap);
    const observer = new IntersectionObserver((entries) => {
      const visible = entries[entries.length - 1].isIntersecting;
      for (const video of [waterVideo, current]) {
        if (!visible) video.pause();
        else if (!video.ended) play(video);
      }
    });
    observer.observe(waterVideo);
    return () => {
      window.clearTimeout(timer);
      observer.disconnect();
      introVideo.removeEventListener("playing", begin);
      introVideo.removeEventListener("ended", swap);
    };
  }, [introUrl, loopUrl, waterUrl]);

  return {
    water,
    intro,
    loop,
    introUrl,
    loopUrl,
    waterUrl,
    started,
    looping,
  };
}

export function HeroCard({ data, size, aigis }: Readonly<P3RCardProps>) {
  const view = useP3R();
  const videos = useHeroVideos(aigis, size.w === 4);
  const name = heroName(view, data.name, aigis);
  const level = readNum(data, "level");
  const money = readNum(data, "money");
  const seconds = readNum(data, "playtimeSeconds");
  const difficulty = readId(data, "difficulty");
  const difficultyName = pick(view, view.text.difficulty[difficulty]);
  const summary = [
    name,
    `${view.t("widget_p3r_level")} ${level}`,
    readText(data, "difficulty") && difficultyName,
    `¥${formatNumber(view, money)}`,
    playTime(seconds),
  ]
    .filter(Boolean)
    .join(", ");

  return (
    <Tile
      size={size}
      name="hero"
      className={cn("hero3", aigis && "ax3", videos.started && "go4")}
      summary={summary}
      bg={
        <>
          <video
            ref={videos.water}
            className="mvW"
            src={videos.waterUrl}
            muted
            loop
            playsInline
            preload="auto"
          />
          <span className="mk">
            <video
              ref={videos.intro}
              className={cn("mvS", videos.looping && "off")}
              src={videos.introUrl}
              muted
              playsInline
              preload="auto"
            />
            <video
              ref={videos.loop}
              className={cn("mvL", videos.looping && "on")}
              src={videos.loopUrl}
              muted
              loop
              playsInline
              preload="auto"
            />
          </span>
        </>
      }
    >
      <div className="hm4">
        <div className="hw4 hn4">
          <Fit max={206}>
            <b>{name}</b>
            <i>
              <b>{name}</b>
            </i>
          </Fit>
        </div>
        <div className="hr4 ha4">
          <div className="hw4 hl4">
            <em>{view.t("widget_p3r_level_short")}</em>
            <Dg value={level} set="bl" h={44} />
          </div>
          <div className="hw4 hd4">
            <Fit as="em" max={176}>
              {difficultyName}
            </Fit>
          </div>
        </div>
        <div className="hr4 hb4">
          <div className="hw4 hc4">
            <em>¥</em>
            <Dg value={formatNumber(view, money)} set="bl" h={27} />
          </div>
          <div className="hw4 hp4">
            <Dg value={playTime(seconds)} set="bl" h={27} />
          </div>
        </div>
      </div>
    </Tile>
  );
}
