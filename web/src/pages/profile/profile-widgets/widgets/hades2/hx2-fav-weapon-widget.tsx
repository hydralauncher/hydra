import type { CSSProperties, ReactNode } from "react";
import type { WidgetProps } from "../widget-props";
import { BASE_ASPECTS, NAT, TIP_GOLD_COLOR } from "./hades2-constants";
import { Hx2Img, Hx2Video } from "./hades2-media";
import { Hx2Stage } from "./hades2-parts";
import { Hades2Widget, Hx2Tip, type Hades2View } from "./hades2-widget";
import type { Hades2Arm, Hades2Aspect } from "./hades2-types";

const PANEL = { width: 691, name: 28, tagline: 70, centerX: 345.5 };
const LABEL_X = 174.5;
const VALUE_RIGHT = 510.5;
const ROW_LABEL_LIFT = 12;
const ROW_VALUE_LIFT = 14;
const FEAR_LABEL = /^(.*?)(\S+:)$/;

interface Favorite {
  arm: Hades2Arm;
  aspects: Hades2Aspect[];
  fav: Hades2Aspect | null;
}

const pickFavorite = (arms: readonly Hades2Arm[]): Favorite | null => {
  const played = arms.filter((arm) => arm.on);
  const arm =
    played.reduce<Hades2Arm | null>(
      (best, current) => (!best || current.runs > best.runs ? current : best),
      null
    ) ?? arms[0];
  if (!arm) return null;
  const aspects = [...arm.aspects].sort(
    (a, b) => Number(BASE_ASPECTS.has(b.id)) - Number(BASE_ASPECTS.has(a.id))
  );
  const fav = aspects.reduce<Hades2Aspect | null>(
    (best, current) => (!best || current.uses > best.uses ? current : best),
    null
  );
  return { arm, aspects, fav };
};

const label = ({ data, text }: Hades2View) => {
  const picked = pickFavorite(data.arms);
  if (!picked) return text.L("favWeapon");
  const aspect = picked.fav ? `, ${text.T("boon", picked.fav.id)}` : "";
  return `${text.L("favWeapon")}: ${text.T("wpn", picked.arm.id)}${aspect}`;
};

interface Geometry {
  tall: boolean;
  width: number;
  scale: number;
  left: number;
  top: number;
}

const point = (geometry: Geometry, x: number, y: number): CSSProperties => ({
  left: geometry.left + x * geometry.scale,
  top: geometry.top + y * geometry.scale,
});

interface StatRowProps {
  view: Hades2View;
  geometry: Geometry;
  y: number;
  name: string;
  value: ReactNode;
  route?: "Underworld" | "Surface";
  fear?: boolean;
}

function StatRow({
  view,
  geometry,
  y,
  name,
  value,
  route,
  fear,
}: Readonly<StatRowProps>) {
  const fontSize = (size: number) =>
    Math.round(size * geometry.scale * (geometry.tall ? 1.1 : 1.15));
  const parts = fear ? FEAR_LABEL.exec(name) : null;
  return (
    <>
      <div
        className="sl"
        style={{
          ...point(geometry, LABEL_X, y - ROW_LABEL_LIFT),
          fontSize: fontSize(17),
        }}
      >
        {route ? (
          <Hx2Img className="ri" src={view.src(`wpn/Icon-${route}.webp`)} />
        ) : null}
        {parts ? (
          <>
            {parts[1]}
            <Hx2Img className="fi" src={view.src("ui/ic_fear.webp")} />
            {parts[2]}
          </>
        ) : (
          name
        )}
      </div>
      <div
        className="sv num"
        style={{
          right:
            geometry.width - (geometry.left + VALUE_RIGHT * geometry.scale),
          top: geometry.top + (y - ROW_VALUE_LIFT) * geometry.scale,
          fontSize: fontSize(21),
        }}
      >
        {value}
      </div>
    </>
  );
}

function Stats({
  view,
  geometry,
  arm,
}: Readonly<{ view: Hades2View; geometry: Geometry; arm: Hades2Arm }>) {
  const { text } = view;
  const time = (seconds: number | null) =>
    seconds === null ? null : text.time(seconds);
  const shared = { view, geometry };
  return (
    <>
      <StatRow
        {...shared}
        y={164.5}
        name={text.G("WeaponUpgradeScreen_Kills")}
        value={arm.kills ? text.N(arm.kills) : null}
      />
      <StatRow
        {...shared}
        y={194.5}
        name={text.G("WeaponUpgradeScreen_Clears")}
        value={arm.clears}
      />
      <StatRow
        {...shared}
        y={234.5}
        name={text.G("WeaponUpgradeScreen_ClearTimeRecord_Underworld")}
        value={time(arm.fastest.underworld)}
        route="Underworld"
      />
      <StatRow
        {...shared}
        y={264.5}
        name={text.G("WeaponUpgradeScreen_ShrinePointRecord_Underworld")}
        value={arm.fear.underworld}
        route="Underworld"
        fear
      />
      <StatRow
        {...shared}
        y={304.5}
        name={text.G("WeaponUpgradeScreen_ClearTimeRecord_Underworld")}
        value={time(arm.fastest.surface)}
        route="Surface"
      />
      <StatRow
        {...shared}
        y={334.5}
        name={text.G("WeaponUpgradeScreen_ShrinePointRecord_Underworld")}
        value={arm.fear.surface}
        route="Surface"
        fear
      />
    </>
  );
}

function AspectButton({
  view,
  aspect,
  size,
  center,
  active,
}: Readonly<{
  view: Hades2View;
  aspect: Hades2Aspect;
  size: number;
  center: readonly [number, number];
  active: boolean;
}>) {
  const { text } = view;
  let sub = text.L("locked");
  if (aspect.lv) {
    const uses = aspect.uses
      ? ` · ${text.L("runs", { n: text.N(aspect.uses) })}`
      : "";
    sub = `${text.L("rank", { n: aspect.lv })}${uses}`;
  }
  const classes = ["ai", "a", aspect.lv ? "" : "off", active ? "act" : ""];
  return (
    <>
      {active ? (
        <Hx2Video
          className="glow"
          src={view.src("wpn/active.webm")}
          reduced={view.reduced}
          style={{
            left: center[0] - size,
            top: center[1] - size,
            width: size * 2,
            height: size * 2,
          }}
        />
      ) : null}
      <Hx2Tip
        className={classes.filter(Boolean).join(" ")}
        style={{
          left: center[0] - size / 2,
          top: center[1] - size / 2,
          width: size,
          height: size,
        }}
        name={text.T("boon", aspect.id) ?? aspect.id}
        sub={sub}
        body={text.T("boon", aspect.id, "d")}
        color={TIP_GOLD_COLOR}
      >
        <Hx2Img src={view.trait(aspect.id)} />
      </Hx2Tip>
    </>
  );
}

function render(view: Hades2View) {
  const { data, size, text, reduced } = view;
  const picked = pickFavorite(data.arms);
  const tall = size === "2x3";
  const width = NAT[tall ? "2x3" : "2x2"][0];
  const scale = tall ? 0.72 : 0.6;
  const geometry: Geometry = {
    tall,
    width,
    scale,
    left: tall ? 190 - PANEL.centerX * scale : 172,
    top: tall ? 262 : 22,
  };
  const background = (
    <Hx2Video
      className="cover"
      src={view.src(`wpn/wpn_${size}.mp4`)}
      reduced={reduced}
    />
  );
  if (!picked) {
    return (
      <>
        {background}
        <Hx2Stage view={view}>
          <div
            className="tt a"
            style={{ left: 0, width, top: 60, fontSize: 24 }}
          >
            {text.L("favWeapon")}
          </div>
          <div
            className="tf a"
            style={{ left: 0, width, top: 100, fontSize: 16 }}
          >
            {text.L("none")}
          </div>
        </Hx2Stage>
      </>
    );
  }

  const { arm, aspects, fav } = picked;
  const kit = tall ? [190, 140, 270] : [100, 170, 250];
  const panelWidth = PANEL.width * scale;
  const iconSize = tall ? 64 : 40;
  const gap = tall ? 14 : 10;
  const center = (index: number): [number, number] =>
    tall
      ? [
          width - 26 - iconSize / 2,
          60 + iconSize / 2 + index * (iconSize + gap),
        ]
      : [112 + (index - 1.5) * (iconSize + gap), 322];
  const fontSize = (value: number) =>
    Math.round(value * scale * (tall ? 1.1 : 1.15));
  return (
    <>
      {background}
      <Hx2Stage view={view}>
        {fav ? (
          <Hx2Video
            className="kit a"
            src={view.src(`wpn/kit_${fav.id}.webm`)}
            reduced={reduced}
            style={{
              left: kit[0] - kit[2] / 2,
              top: kit[1] - kit[2] / 2,
              width: kit[2],
              height: kit[2],
            }}
          />
        ) : null}
        <Hx2Img
          className="sb a"
          src={view.src("wpn/StatsBacking.webp")}
          style={{ ...point(geometry, 0, 0), width: panelWidth }}
        />
        <div
          className="tt a"
          style={{
            left: geometry.left,
            width: panelWidth,
            top: geometry.top + PANEL.name * scale,
            fontSize: fontSize(25),
          }}
        >
          {text.T("wpn", arm.id)}
        </div>
        <div
          className="tf a"
          style={{
            left: geometry.left,
            width: panelWidth,
            top: geometry.top + PANEL.tagline * scale,
            fontSize: fontSize(17),
          }}
        >
          {text.T("wpn", arm.id, "d") ?? ""}
        </div>
        {arm.on ? <Stats view={view} geometry={geometry} arm={arm} /> : null}
        {aspects.map((aspect, index) => (
          <AspectButton
            key={aspect.id}
            view={view}
            aspect={aspect}
            size={iconSize}
            center={center(index)}
            active={aspect.id === fav?.id}
          />
        ))}
      </Hx2Stage>
    </>
  );
}

export function HxFavWeaponWidget(props: Readonly<WidgetProps>) {
  return (
    <Hades2Widget
      {...props}
      type="g_hades2_fav_weapon"
      label={label}
      render={render}
    />
  );
}
