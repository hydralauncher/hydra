import type { CSSProperties } from "react";
import type { WidgetProps } from "../widget-props";
import {
  BIOME_BY_LETTER,
  DEFAULT_BIOME_LETTER,
  RARITY_COLOR,
  TIP_FAIL_COLOR,
  TIP_GOLD_COLOR,
  type Hades2SizeKey,
} from "./hades2-constants";
import { Hx2Img, Hx2Video } from "./hades2-media";
import { BoonTile, fitGrid } from "./hades2-parts";
import { Hades2Widget, Hx2Tip, type Hades2View } from "./hades2-widget";
import type { Hades2Night } from "./hades2-types";

type Layout = readonly [scale: number, left: number, top: number];

const LAYOUTS: Partial<Record<Hades2SizeKey, Layout>> = {
  "2x3": [0.617, 0, -22],
  "4x2": [0.56, 0, 0],
  "3x2": [0.56, 0, 0],
  "1x1": [0.3, 0, 0],
};
const DEFAULT_LAYOUT: Layout = [0.56, 0, 0];
const SCENE_WIDTH = 920;
const SCENE_ORIGIN = 300;
const SCENE_CROP = { left: 10, right: 23 };
const SCENE_SEEN = SCENE_WIDTH - SCENE_CROP.left - SCENE_CROP.right;
const RIBBON = { x: 310, y: 378, w: 884, textY: 452, textH: 98, timeY: 556 };
const CODEX = { y: 310, w: 295, h: 394, anchorX: 148, anchorY: 197 };
const MAX_BOONS = 40;
const TIP_BOONS = 12;
const BOON_GAP = 4;
const BIOME_PATTERN = /^([A-Z])_/;

const biomeLetter = (night: Hades2Night | null) =>
  BIOME_PATTERN.exec(night?.end ?? "")?.[1] ?? DEFAULT_BIOME_LETTER;

const biomeName = (text: Hades2View["text"], letter: string) =>
  text.G(`Location_Biome${letter}`) ||
  text.G(`Location_Biome${DEFAULT_BIOME_LETTER}`) ||
  text.L("underworld");

const placeName = (view: Hades2View, night: Hades2Night) => {
  const { text } = view;
  if (night.cleared) return text.G("RunHistoryScreen_Cleared");
  return text.L("failedIn", { p: biomeName(text, biomeLetter(night)) });
};

const label = (view: Hades2View) => {
  const { data, text } = view;
  const night = data.last;
  if (!night) return text.L("none");
  return `${text.L("night", { n: text.N(data.profile.runs) })}: ${placeName(view, night)}, ${text.time(night.time)}`;
};

interface CodexCardProps {
  image: string | undefined;
  x: number;
  angle: number;
  name: string;
  sub: string;
  place: (x: number) => number;
  scale: number;
  top: number;
}

function CodexCard({
  image,
  x,
  angle,
  name,
  sub,
  place,
  scale,
  top,
}: Readonly<CodexCardProps>) {
  const style: CSSProperties = {
    left: place(x) - CODEX.anchorX * scale,
    top: top - CODEX.anchorY * scale,
    width: CODEX.w * scale,
    height: CODEX.h * scale,
  };
  const tilt = { transform: `rotate(${angle}deg)` };
  return (
    <Hx2Tip
      as="div"
      className="rhc a"
      style={style}
      name={name}
      sub={sub}
      color={TIP_FAIL_COLOR}
    >
      {image ? (
        <img src={image} alt="" style={tilt} />
      ) : (
        <span className="rhph" style={tilt}>
          ?
        </span>
      )}
    </Hx2Tip>
  );
}

function render(view: Hades2View) {
  const { data, size, text, reduced } = view;
  const night = data.last;
  const [baseScale, baseLeft, baseTop] = LAYOUTS[size] ?? DEFAULT_LAYOUT;
  const { width, height } = view;
  const stretched = size === "2x3" || size === "1x1";
  const scale = stretched ? Math.max(baseScale, width / SCENE_SEEN) : baseScale;
  const ox = baseLeft - SCENE_CROP.left * scale;
  const anchor = size === "1x1" ? RIBBON.textY + RIBBON.textH : RIBBON.y;
  const oy = baseTop - (scale - baseScale) * anchor;
  const X = (x: number) => ox + (x - SCENE_ORIGIN) * scale;
  const Y = (y: number) => oy + y * scale;
  const route = night?.route ?? "underworld";
  const state = `${route}${night?.cleared ? "" : "_fail"}`;
  const scene = (
    <Hx2Video
      className="rhv"
      src={view.src(`rh/${state}.mp4`, `rh/${route}.mp4`)}
      poster={view.src(`rh/${state}.jpg`, `rh/${route}.jpg`)}
      reduced={reduced}
      style={{
        left: ox,
        top: oy,
        width: SCENE_WIDTH * scale,
        clipPath: `inset(0 ${(SCENE_CROP.right / SCENE_WIDTH) * 100}% 0 ${(SCENE_CROP.left / SCENE_WIDTH) * 100}%)`,
      }}
    />
  );
  const fail = !night?.cleared;
  const small = size === "1x1";
  const ribbonStyle: CSSProperties = {
    left: X(RIBBON.x),
    top: Y(RIBBON.y),
    width: RIBBON.w * scale,
  };
  const resultStyle: CSSProperties = {
    left: X(RIBBON.x),
    top: Y(RIBBON.textY),
    width: RIBBON.w * scale,
    height: RIBBON.textH * scale,
    fontSize: small ? 14 : Math.round(30 * scale * 1.25),
  };
  const ribbon = (
    <Hx2Img
      className="rhr a"
      src={view.src(`rh/ribbon_${fail ? "fail" : "ok"}.webp`)}
      style={ribbonStyle}
    />
  );
  if (!night) {
    return (
      <>
        {scene}
        {ribbon}
        <div className="rhres a" style={resultStyle}>
          {text.L("none")}
        </div>
      </>
    );
  }

  const letter = biomeLetter(night);
  const killer = night.killedBy ? text.T("enemy", night.killedBy) : "?";
  const codexTop = Math.max(Y(CODEX.y), CODEX.anchorY * scale);
  const codex = fail ? (
    <>
      <CodexCard
        image={
          night.killedBy
            ? view.src(`rh/CodexPortrait_${night.killedBy}.webp`)
            : undefined
        }
        x={640}
        angle={-15}
        name={killer ?? "?"}
        sub={text.L("struckDown")}
        place={X}
        scale={scale}
        top={codexTop}
      />
      <CodexCard
        image={view.src(
          `rh/CodexPortrait_Biome${BIOME_BY_LETTER[letter] ?? ""}.webp`
        )}
        x={875}
        angle={15}
        name={biomeName(text, letter)}
        sub={text.L("fellAt")}
        place={X}
        scale={scale}
        top={codexTop}
      />
    </>
  ) : null;
  const result = (
    <div className="rhres" style={resultStyle}>
      {placeName(view, night)}
    </div>
  );
  if (small) {
    const weapon = text.T("weapon", night.weapon) ?? night.weapon;
    const aspect = night.aspect ? text.T("boon", night.aspect) : null;
    const shown = night.boons.slice(0, TIP_BOONS);
    const rest = night.boons.length - shown.length;
    const names = shown.map((boon) => text.T("boon", boon.id) ?? boon.id);
    const picks = names.join(", ") + (rest > 0 ? ` +${rest}` : "");
    return (
      <>
        {scene}
        {codex}
        {ribbon}
        {result}
        <Hx2Tip
          as="div"
          className="tipcover"
          name={aspect ? `${aspect} · ${weapon}` : weapon}
          sub={text.time(night.time)}
          body={picks || null}
          color={TIP_GOLD_COLOR}
        />
      </>
    );
  }

  const tall = size === "2x3";
  const sceneEnd = X(SCENE_ORIGIN + SCENE_WIDTH - SCENE_CROP.right);
  const box = tall
    ? {
        left: X(362),
        top: Y(612),
        width: X(1158) - X(362),
        height: height - 14 - Y(612),
      }
    : {
        left: sceneEnd + 14,
        top: 28,
        width: width - sceneEnd - 14 - 30,
        height: height - 56,
      };
  const boons = night.boons.slice(0, MAX_BOONS);
  const count = boons.length + night.hammers.length + (night.aspect ? 1 : 0);
  const tile = fitGrid(count, box.width, box.height, BOON_GAP);
  return (
    <>
      {scene}
      {codex}
      {ribbon}
      {result}
      <div
        className="rht num a"
        style={{
          left: X(RIBBON.x),
          top: Y(RIBBON.timeY),
          width: RIBBON.w * scale,
          fontSize: Math.round(24 * scale * 1.3),
        }}
      >
        {text.time(night.time)}
      </div>
      {tall ? null : (
        <div
          className="panel a"
          style={{ left: sceneEnd + 2, top: 14, right: 14, bottom: 14 }}
        >
          <Hx2Img src={view.src("ui/panel_swirl.webp")} />
        </div>
      )}
      <div
        className="boons"
        style={{
          ...box,
          gridTemplateColumns: `repeat(auto-fill,${tile}px)`,
        }}
      >
        {night.aspect ? (
          <BoonTile
            view={view}
            id={night.aspect}
            size={tile}
            rarity="Legendary"
            name={text.T("boon", night.aspect) ?? night.aspect}
            sub={text.T("weapon", night.weapon) ?? undefined}
            body={text.T("boon", night.aspect, "d")}
            color={TIP_GOLD_COLOR}
          />
        ) : null}
        {boons.map((boon) => (
          <BoonTile
            key={boon.id}
            view={view}
            id={boon.id}
            size={tile}
            rarity={boon.r}
            name={text.T("boon", boon.id) ?? boon.id}
            sub={text.rarity(boon.r)}
            body={text.T("boon", boon.id, "d")}
            color={RARITY_COLOR[boon.r]}
          />
        ))}
        {night.hammers.map((id) => (
          <BoonTile
            key={id}
            view={view}
            id={id}
            size={tile}
            rarity="Common"
            name={text.T("boon", id) ?? id}
            sub={text.L("hammer")}
            body={text.T("boon", id, "d")}
            color={TIP_GOLD_COLOR}
          />
        ))}
      </div>
    </>
  );
}

export function HxLastNightWidget(props: Readonly<WidgetProps>) {
  return (
    <Hades2Widget
      {...props}
      type="g_hades2_last_night"
      label={label}
      render={render}
    />
  );
}
