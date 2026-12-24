import {
  useEffect,
  useMemo,
  useRef,
  type CSSProperties,
  type RefObject,
} from "react";
import type { WidgetProps } from "../widget-props";
import { SLOT_MARGINS } from "./hades2-constants";
import { Hx2Img } from "./hades2-media";
import { Hades2Widget, Hx2Tip, type Hades2View } from "./hades2-widget";

type Phase = "idle" | "in" | "loop" | "out" | "sel";

const MARK = { loop: 15 / 30, out: 60 / 30, sel: 73 / 30, end: 88 / 30 };
const LOOP_EDGE = 0.03;
const END_EDGE = 0.06;
const START: Record<"in" | "out" | "sel", number> = {
  in: 0,
  out: MARK.out,
  sel: MARK.sel,
};

function createSlotPlayer(video: RefObject<HTMLVideoElement | null>) {
  let phase: Phase = "idle";
  let hover = false;
  let raf = 0;

  const rest = (element: HTMLVideoElement) => {
    element.pause();
    element.currentTime = 0;
    phase = "idle";
  };

  const loop = (element: HTMLVideoElement) => {
    phase = "loop";
    element.currentTime = MARK.loop;
  };

  const tick = () => {
    raf = 0;
    const element = video.current;
    if (!element || element.paused) return;
    const at = element.currentTime;
    if ((phase === "in" || phase === "loop") && at >= MARK.out - LOOP_EDGE) {
      loop(element);
    } else if (phase === "out" && at >= MARK.sel - LOOP_EDGE) {
      rest(element);
    } else if (phase === "sel" && at >= MARK.end - END_EDGE) {
      if (hover) loop(element);
      else rest(element);
    }
    raf = requestAnimationFrame(tick);
  };

  const go = (next: "in" | "out" | "sel") => {
    const element = video.current;
    if (!element) return;
    phase = next;
    element.currentTime = START[next];
    element
      .play()
      .then(() => {
        if (!raf) raf = requestAnimationFrame(tick);
      })
      .catch(() => rest(element));
  };

  const stop = () => {
    cancelAnimationFrame(raf);
    raf = 0;
    hover = false;
    const element = video.current;
    if (element) rest(element);
  };

  return {
    enter: () => {
      if (hover) return;
      hover = true;
      if (phase !== "loop" && phase !== "sel") go("in");
    },
    leave: () => {
      if (!hover) return;
      hover = false;
      if (phase === "in" || phase === "loop") go("out");
    },
    select: () => go("sel"),
    stop,
    dispose: () => cancelAnimationFrame(raf),
  };
}

interface SlotTip {
  name: string;
  sub?: string;
  body: string;
}

interface SlotMediaProps {
  view: Hades2View;
  label: string;
  tip?: SlotTip;
}

function SlotMedia({ view, label, tip }: Readonly<SlotMediaProps>) {
  const { size, reduced } = view;
  const videoRef = useRef<HTMLVideoElement>(null);
  const player = useMemo(() => createSlotPlayer(videoRef), []);
  useEffect(() => player.dispose, [player]);
  useEffect(() => {
    if (reduced) player.stop();
  }, [reduced, player]);
  const src = view.src(`slot/slot_${size}.webm`);
  const poster = view.src(`slot/slot_${size}.webp`);
  const live = !reduced;
  const margin = SLOT_MARGINS[size];
  const bleed: CSSProperties | undefined = margin && {
    left: -margin.left,
    top: -margin.top,
    width: view.width + margin.left + margin.right,
    height: view.height + margin.top + margin.bottom,
  };
  return (
    <>
      {src ? (
        <video
          ref={videoRef}
          className="slotv"
          style={bleed}
          src={src}
          poster={poster}
          muted
          playsInline
          preload="auto"
        />
      ) : (
        <Hx2Img className="slotv" src={poster} style={bleed} />
      )}
      {tip ? (
        <Hx2Tip
          className="slotbtn"
          name={tip.name}
          sub={tip.sub}
          body={tip.body}
          aria-label={label}
          onPointerEnter={live ? player.enter : undefined}
          onPointerLeave={live ? player.leave : undefined}
          onFocus={live ? player.enter : undefined}
          onBlur={live ? player.leave : undefined}
          onClick={live ? player.select : undefined}
        />
      ) : (
        <button
          type="button"
          className="slotbtn"
          aria-label={label}
          onPointerEnter={live ? player.enter : undefined}
          onPointerLeave={live ? player.leave : undefined}
          onFocus={live ? player.enter : undefined}
          onBlur={live ? player.leave : undefined}
          onClick={live ? player.select : undefined}
        />
      )}
    </>
  );
}

const label = ({ data, text }: Hades2View) =>
  `Hades II: ${text.location(data.profile.location)}, ${text.N(data.profile.runs)} ${text.L("nights").toLowerCase()}`;

function Field({ name, value }: Readonly<{ name: string; value: string }>) {
  return (
    <div className="fld a">
      <div className="lb">{name}</div>
      <div className="vl num">{value}</div>
    </div>
  );
}

function render(view: Hades2View) {
  const { data, size, text } = view;
  const { profile } = view.data;
  const place = text.location(profile.location);
  const nights = <Field name={text.L("nights")} value={text.N(profile.runs)} />;
  const clears = (
    <Field name={text.L("clears")} value={text.N(profile.clears)} />
  );
  const grasp = <Field name={text.L("grasp")} value={text.N(profile.grasp)} />;
  const played = (
    <Field
      name={text.L("lastPlayed")}
      value={profile.savedAt ? text.date(profile.savedAt) : "—"}
    />
  );
  const ending = data.profile.trueEnding ? (
    <div className="te a">{text.L("trueEnding")}</div>
  ) : null;
  const media = <SlotMedia view={view} label={place} />;

  if (size === "1x3") {
    return (
      <>
        {media}
        <div className="body body--tall">
          <div className="loc a">{place}</div>
          <div className="rule a" />
          {nights}
          {clears}
          {grasp}
          {played}
          {ending}
        </div>
      </>
    );
  }
  if (size === "2x1") {
    const tip: SlotTip = {
      name: place,
      sub: profile.trueEnding ? text.L("trueEnding") : undefined,
      body: [
        `${text.L("clears")}: ${text.N(profile.clears)}`,
        `${text.L("lastPlayed")}: ${profile.savedAt ? text.date(profile.savedAt) : "—"}`,
      ].join(" · "),
    };
    return (
      <>
        <SlotMedia view={view} label={place} tip={tip} />
        <div className="body body--compact">
          <div className="head">
            <div className="loc a">{place}</div>
            {ending}
          </div>
          <div className="fields">
            {nights}
            {grasp}
          </div>
        </div>
      </>
    );
  }
  return (
    <>
      {media}
      <div className="body body--wide">
        <div className="head">
          <div className="loc a">{place}</div>
          {ending}
        </div>
        <div className="fields">
          {nights}
          {clears}
          {grasp}
          {played}
        </div>
      </div>
    </>
  );
}

export function HxSaveSlotWidget(props: Readonly<WidgetProps>) {
  return (
    <Hades2Widget
      {...props}
      type="g_hades2_save_slot"
      label={label}
      render={render}
    />
  );
}
