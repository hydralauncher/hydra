import { useState, type CSSProperties } from "react";
import type { WidgetProps } from "../widget-props";
import {
  KEEPSAKE_CELL,
  NAT,
  TIP_KEEPSAKE_COLOR,
  keepsakeX,
  keepsakeY,
} from "./hades2-constants";
import { Hx2Img } from "./hades2-media";
import { cssPx } from "./hades2-parts";
import { Hx2Sprite } from "./hades2-sprite";
import { Hades2Widget, Hx2Tip, type Hades2View } from "./hades2-widget";
import type { Hades2Keepsake } from "./hades2-types";

const RACK_WIDTH = 1321;
const RACK_CROP = 40;
const RACK_HEIGHT = { shelves: (574 / 1152) * 1321, panel: 891 };
const ICON_SIZE = 82.5;
const ITEM_OFFSET = { x: KEEPSAKE_CELL.w / 2, y: 82 };
const RANK_OFFSET = { x: -3, y: 66.5 };
const LOCKED_NAME = "? ? ?";
const HIGHLIGHT_FPS = 15;
const EQUIP_IN_FPS = 20;
const EQUIP_LOOP_FPS = 10;

const countOwned = (items: readonly Hades2Keepsake[]) =>
  items.filter((item) => item.on).length;

const label = ({ data, text }: Hades2View) =>
  `${text.G("AwardMenu_Title")}: ${text.L("kept", { a: countOwned(data.keepsakes.items), b: data.keepsakes.items.length })}`;

interface Info {
  name: string;
  sub: string;
  body: string;
}

const describe = (view: Hades2View, item: Hades2Keepsake): Info => {
  const { text } = view;
  if (!item.on) {
    return { name: LOCKED_NAME, sub: text.L("locked"), body: "" };
  }
  const uses = item.uses
    ? ` · ${text.L("carried", { n: text.N(item.uses) })}`
    : "";
  return {
    name: text.T("keep", item.id) ?? item.id,
    sub: `${text.L("rank", { n: item.lv })}${uses}`,
    body: text.T("keep", item.id, "d") ?? "",
  };
};

interface CellProps {
  view: Hades2View;
  item: Hades2Keepsake;
  index: number;
  scale: { x: number; y: number };
  origin: { x: number; y: number };
  equipped: boolean;
  hot: boolean;
  onHot: (item: Hades2Keepsake | null) => void;
}

function Cell({
  view,
  item,
  index,
  scale,
  origin,
  equipped,
  hot,
  onHot,
}: Readonly<CellProps>) {
  const left0 = keepsakeX(index) - KEEPSAKE_CELL.w / 2;
  const top0 = keepsakeY(index) - ITEM_OFFSET.y;
  const art = Math.min(scale.x, scale.y);
  const at = (cx: number, cy: number, w: number, h: number): CSSProperties => ({
    left: cssPx(cx * scale.x - (w * art) / 2),
    top: cssPx(cy * scale.y - (h * art) / 2),
    width: cssPx(w * art),
    height: cssPx(h * art),
  });
  const info = describe(view, item);
  const classes = ["k", "a", item.on ? "" : "off", equipped ? "eq" : ""];
  const rank = view.icon(`ks_rank_${item.lv}`);
  const spriteSize = (w: number, h: number) => ({
    width: Math.round(w * art),
    height: Math.round(h * art),
  });
  return (
    <Hx2Tip
      className={classes.filter(Boolean).join(" ")}
      style={{
        left: origin.x + left0 * scale.x,
        top: origin.y + top0 * scale.y,
        width: KEEPSAKE_CELL.w * scale.x,
        height: KEEPSAKE_CELL.h * scale.y,
      }}
      name={info.name}
      sub={info.sub}
      body={info.body}
      color={TIP_KEEPSAKE_COLOR}
      onPointerEnter={() => onHot(item)}
      onPointerLeave={() => onHot(null)}
      onFocus={() => onHot(item)}
      onBlur={() => onHot(null)}
    >
      {hot ? (
        <span
          className="hl"
          style={at(ITEM_OFFSET.x, ITEM_OFFSET.y + 10, 125, 170)}
        >
          <Hx2Sprite
            src={view.src("ks/highlight.webp")}
            frames={20}
            cols={10}
            fps={HIGHLIGHT_FPS}
            reduced={view.reduced}
            {...spriteSize(125, 170)}
          />
        </span>
      ) : null}
      {equipped ? (
        <span
          className="eqw"
          style={at(ITEM_OFFSET.x, ITEM_OFFSET.y, 270, 272)}
        >
          <Hx2Sprite
            src={view.src("ks/eq_in.webp")}
            frames={9}
            cols={9}
            fps={EQUIP_IN_FPS}
            once
            reduced={view.reduced}
            {...spriteSize(270, 272)}
          />
          <Hx2Sprite
            src={view.src("ks/eq_loop.webp")}
            frames={20}
            cols={10}
            fps={EQUIP_LOOP_FPS}
            reduced={view.reduced}
            {...spriteSize(270, 272)}
          />
        </span>
      ) : null}
      <Hx2Img
        className="ki"
        src={view.trait(item.id)}
        style={at(ITEM_OFFSET.x, ITEM_OFFSET.y, ICON_SIZE, ICON_SIZE)}
      />
      {item.on ? (
        <Hx2Img
          className="st"
          src={rank}
          style={at(
            ITEM_OFFSET.x + RANK_OFFSET.x,
            ITEM_OFFSET.y + RANK_OFFSET.y,
            47,
            19
          )}
        />
      ) : null}
    </Hx2Tip>
  );
}

function Rack({ view }: Readonly<{ view: Hades2View }>) {
  const { data, size, text } = view;
  const { items, equipped } = data.keepsakes;
  const [hot, setHot] = useState<Hades2Keepsake | null>(null);
  const wide = size === "4x3";
  const [natW, natH] = NAT[size];
  const scale = {
    x: view.width / RACK_WIDTH,
    y: wide
      ? ((natW / RACK_WIDTH) * view.height) / natH
      : view.height / (RACK_HEIGHT.panel - RACK_CROP),
  };
  const rackHeight = wide ? RACK_HEIGHT.shelves : RACK_HEIGHT.panel;
  const origin = { x: 0, y: -RACK_CROP * scale.y };
  const current = hot ?? items.find((item) => item.id === equipped) ?? null;
  const info = current ? describe(view, current) : null;
  let subtitle = "";
  if (current && info) {
    subtitle = hot
      ? info.sub
      : `${text.L("rank", { n: current.lv })} · ${text.L("equipped")}`;
  }
  return (
    <>
      <Hx2Img
        className="rack"
        src={view.src(wide ? "ks/rack_shelves.webp" : "ks/rack_panel.webp")}
        style={{
          width: view.width,
          height: rackHeight * scale.y,
          left: origin.x,
          top: origin.y,
        }}
      />
      {items.map((item, index) => (
        <Cell
          key={item.id}
          view={view}
          item={item}
          index={index}
          scale={scale}
          origin={origin}
          equipped={item.id === equipped}
          hot={hot?.id === item.id}
          onHot={setHot}
        />
      ))}
      {wide ? null : (
        <div
          className="panel"
          style={{
            left: origin.x + 70 * scale.x,
            width: (RACK_WIDTH - 140) * scale.x,
            top: origin.y + 640 * scale.y,
            height: 210 * scale.y,
          }}
        >
          <div className="t a">{info?.name ?? text.G("AwardMenu_Title")}</div>
          <div className="c a">{subtitle}</div>
          <div className="d a">{info?.body ?? ""}</div>
          {hot ? null : (
            <div className="n a">
              {text.L("kept", { a: countOwned(items), b: items.length })}
            </div>
          )}
        </div>
      )}
    </>
  );
}

const render = (view: Hades2View) => <Rack view={view} />;

export function HxKeepsakesWidget(props: Readonly<WidgetProps>) {
  return (
    <Hades2Widget
      {...props}
      type="g_hades2_keepsakes"
      label={label}
      render={render}
    />
  );
}
