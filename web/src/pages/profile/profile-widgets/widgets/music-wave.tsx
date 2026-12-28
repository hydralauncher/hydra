import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  type KeyboardEvent,
} from "react";
import { useTranslation } from "react-i18next";
import type { MusicTrack } from "./itunes-api";
import { clock, keepFromFrame } from "./music-controls";
import {
  BACK,
  FRONT,
  THUMB_RADIUS,
  barCenter,
  thumbX,
  wavePath,
  type WaveFrame,
} from "./music-wave-shape";
import { readLoudness } from "./preview-audio";
import { previewPosition, seekPreview, usePreview } from "./preview-player";

const MAX_FRAME_SECONDS = 0.05;
const LIFT_SPEED = 6;
const RISE_SPEED = 9;
const FALL_SPEED = 3;
const FLAT = 0.002;
const KEY_STEP_SECONDS = 2;
const KEY_STEPS: Record<string, number> = {
  ArrowLeft: -KEY_STEP_SECONDS,
  ArrowDown: -KEY_STEP_SECONDS,
  ArrowRight: KEY_STEP_SECONDS,
  ArrowUp: KEY_STEP_SECONDS,
};

const ease = (from: number, to: number, speed: number, seconds: number) =>
  from + (to - from) * (1 - Math.exp(-seconds * speed));

/** The song's progress as a wave that follows its loudness. Drag it to seek. */
export function MusicWave({ track }: Readonly<{ track: MusicTrack }>) {
  const { t } = useTranslation("user_profile");
  const { isPlaying, elapsed, duration } = usePreview(track.id);
  const boxRef = useRef<HTMLDivElement>(null);
  const railRef = useRef<SVGRectElement>(null);
  const backRef = useRef<SVGPathElement>(null);
  const frontRef = useRef<SVGPathElement>(null);
  const thumbRef = useRef<SVGCircleElement>(null);
  const seekRef = useRef<HTMLInputElement>(null);
  const isDragging = useRef(false);
  const draggedTo = useRef<number | null>(null);
  const frame = useRef<WaveFrame>({
    width: 0,
    height: 0,
    progress: 0,
    seconds: 0,
    level: 0,
    lift: 0,
  });

  const draw = useCallback(() => {
    const now = frame.current;
    if (now.width === 0) return;
    const position = draggedTo.current ?? previewPosition(track.id);
    now.progress = Math.min(1, position / duration);
    const center = String(barCenter(now.height));
    railRef.current?.setAttribute(
      "y",
      String(barCenter(now.height) - THUMB_RADIUS / 2 + 1)
    );
    backRef.current?.setAttribute("d", wavePath(now, BACK));
    frontRef.current?.setAttribute("d", wavePath(now, FRONT));
    thumbRef.current?.setAttribute("cx", thumbX(now).toFixed(2));
    thumbRef.current?.setAttribute("cy", center);
    if (seekRef.current && !isDragging.current) {
      seekRef.current.value = String(position);
    }
  }, [track.id, duration]);

  useLayoutEffect(() => {
    const box = boxRef.current;
    if (!box) return undefined;
    const measure = () => {
      frame.current.width = box.clientWidth;
      frame.current.height = box.clientHeight;
      draw();
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(box);
    return () => observer.disconnect();
  }, [draw]);

  useEffect(draw, [draw, elapsed]);

  useEffect(() => {
    const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
    let last = performance.now();
    let request = 0;
    const step = (time: number) => {
      const seconds = Math.min(MAX_FRAME_SECONDS, (time - last) / 1000);
      last = time;
      const now = frame.current;
      if (motion.matches) {
        now.lift = 0;
      } else {
        now.lift = ease(now.lift, isPlaying ? 1 : 0, LIFT_SPEED, seconds);
      }
      if (isPlaying) {
        now.seconds += seconds;
        const loudness = readLoudness();
        const speed = loudness > now.level ? RISE_SPEED : FALL_SPEED;
        now.level = ease(now.level, loudness, speed, seconds);
      } else if (now.lift < FLAT) {
        now.lift = 0;
        draw();
        return;
      }
      draw();
      request = requestAnimationFrame(step);
    };
    request = requestAnimationFrame(step);
    return () => cancelAnimationFrame(request);
  }, [draw, isPlaying]);

  const drop = () => {
    const to = draggedTo.current;
    isDragging.current = false;
    draggedTo.current = null;
    if (to !== null) seekPreview(track, to);
  };

  const handleKey = (event: KeyboardEvent) => {
    event.stopPropagation();
    const change = KEY_STEPS[event.key];
    if (!change) return;
    event.preventDefault();
    seekPreview(track, previewPosition(track.id) + change);
  };

  return (
    <div className="music__wave" ref={boxRef}>
      <svg aria-hidden>
        <rect
          ref={railRef}
          className="music__wave-rail"
          width="100%"
          height={THUMB_RADIUS - 2}
          rx={THUMB_RADIUS / 2 - 1}
        />
        <path ref={backRef} className="music__wave-back" />
        <path ref={frontRef} className="music__wave-front" />
        <circle ref={thumbRef} className="music__wave-thumb" r={THUMB_RADIUS} />
      </svg>
      <input
        ref={seekRef}
        type="range"
        min={0}
        max={duration}
        step="any"
        defaultValue={0}
        aria-label={t("widget_music_seek")}
        aria-valuetext={clock(elapsed)}
        onPointerDown={(event) => {
          keepFromFrame(event);
          isDragging.current = true;
        }}
        onPointerUp={drop}
        onPointerCancel={drop}
        onClick={keepFromFrame}
        onKeyDown={handleKey}
        onChange={(event) => {
          const to = Number(event.target.value);
          if (isDragging.current) {
            draggedTo.current = to;
            draw();
          } else {
            seekPreview(track, to);
          }
        }}
      />
    </div>
  );
}
