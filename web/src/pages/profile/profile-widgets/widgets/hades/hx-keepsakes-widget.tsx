import cn from "classnames";
import type { CSSProperties } from "react";
import type { WidgetProps } from "../widget-props";
import { NAT } from "./hades-constants";
import type { HadesCompanion, HadesKeepsake } from "./hades-types";
import { HadesWidget, HxSprite, HxTip, type HadesView } from "./hades-widget";

const ART_WIDTH = 1400;
const ART_HEIGHT = 754;
const ART_TRIM = 100;
const WIDE_ART_WIDTH = 1400;
const NARROW_ART_WIDTH = 1014;
const TRIMMED_HEIGHT = 654;
const CORNICE_MARGIN = 28;
const ART_TOP_MARGIN = 5;
const ART_BOTTOM_MARGIN = 34;
const COLUMNS = 10;
const ROW_FRACTIONS = [0.258, 0.421, 0.583];
const FAV_ICON_STYLE = { opacity: 0.5 } as const;

const label = ({ sample, text }: HadesView) => {
  const { items, companions } = sample.keepsakes;
  return `${text.G("keepsakes")}: ${items.filter((item) => item.owned).length} / ${items.length}, ${text.L("companions")}: ${companions.filter((item) => item.owned).length} / ${companions.length}`;
};

interface CellProps {
  view: HadesView;
  item: HadesKeepsake | HadesCompanion;
  x: number;
  y: number;
  w: number;
  h: number;
  iconSize: number;
  companion: boolean;
}

function Cell({
  view,
  item,
  x,
  y,
  w,
  h,
  iconSize,
  companion,
}: Readonly<CellProps>) {
  const { text, I, U } = view;
  const keepsake = item as Partial<HadesKeepsake>;
  const name = item.owned
    ? (text.T("keep", item.id) ?? "")
    : text.G("undiscovered");
  const rank = text.L("rank", { a: item.rank, b: item.max });
  const npc = item.npc ? ` · ${text.T("npc", item.npc) ?? ""}` : "";
  const chambers = keepsake.chambers ?? 0;
  const plateHeight = Math.round(iconSize * 0.2);
  const sticker =
    item.owned && keepsake.upgraded ? I(`sticker:${item.id}`) : null;
  const style: CSSProperties = {
    left: x - w / 2,
    top: y - h / 2,
    width: w,
    height: h,
  };
  return (
    <HxTip
      className={cn("cell", "a", { miss: !item.owned })}
      data-hi
      name={name}
      sub={item.owned ? `${rank}${npc}` : ""}
      body={
        item.owned && chambers
          ? text.L("chambers", { n: text.N(chambers) })
          : ""
      }
      aria-label={item.owned ? `${name}, ${rank}` : name}
      style={style}
    >
      <span className="ic" style={{ width: iconSize, height: iconSize }}>
        {companion ? null : (
          <img
            className="bk"
            src={keepsake.upgraded ? I("keepShadow") : I("keepBackMenu")}
            alt=""
          />
        )}
        <img
          className="k"
          src={item.owned ? I(`keep:${item.id}`) : U("missingKeep")}
          alt=""
        />
        {sticker ? <img className="st" src={sticker} alt="" /> : null}
      </span>
      {item.owned && item.rank ? (
        <img
          className="rk"
          src={I(`rank:${Math.min(5, item.rank)}`)}
          alt=""
          style={{ height: plateHeight }}
        />
      ) : (
        <span style={{ height: plateHeight }}></span>
      )}
      <HxSprite
        name="keepHi"
        w={Math.round(w)}
        h={Math.round(h)}
        mode="hover"
        className="add hi"
        style={{ position: "absolute", left: 0, top: 0 }}
      />
    </HxTip>
  );
}

function render(view: HadesView) {
  const { sample, size, text, I, U } = view;
  const { items, companions } = sample.keepsakes;
  const wide = size === "4x3";
  const sourceWidth = wide ? WIDE_ART_WIDTH : NARROW_ART_WIDTH;
  const artWidth = view.box.w / (1 - (2 * CORNICE_MARGIN) / sourceWidth);
  const artHeight =
    view.box.h / (1 - (ART_TOP_MARGIN + ART_BOTTOM_MARGIN) / TRIMMED_HEIGHT);
  const artLeft = (-artWidth * CORNICE_MARGIN) / sourceWidth;
  const artTop = (-artHeight * ART_TOP_MARGIN) / TRIMMED_HEIGHT;
  const sx = artWidth / sourceWidth;
  const sy = artHeight / TRIMMED_HEIGHT;
  const natural = NAT[size][0] / sourceWidth;
  const fw = (v: number) => v * ART_WIDTH * sx;
  const fx = (v: number) => artLeft + fw(v);
  const fy = (v: number) => artTop + (v * ART_HEIGHT - ART_TRIM) * sy;
  const fh = (v: number) => v * ART_HEIGHT * sy;
  const col = (i: number) => fx(0.048 + 0.063 * (i + 0.5));
  const rowY = ROW_FRACTIONS.map(fy);
  const cellW = fw(0.063);
  const cellH = fh(0.152);
  const iconSize = Math.round(0.063 * ART_WIDTH * natural * 0.8);
  const compW = fw(0.105);
  const compY = fy(0.8);
  const compSize = Math.round(0.105 * ART_WIDTH * natural * 0.66);
  const own = items.filter((item) => item.owned).length;
  const compOwn = companions.filter((item) => item.owned).length;
  const fav = items
    .filter((item) => item.owned)
    .sort((a, b) => b.chambers - a.chambers)[0];
  return (
    <>
      <img
        className="hx-abs"
        src={U(wide ? "cabinetClean" : "cabinetShelves")}
        alt=""
        style={{
          left: artLeft,
          top: artTop,
          width: artWidth,
          height: artHeight,
        }}
      />
      {items.map((item, i) => (
        <Cell
          key={item.id}
          view={view}
          item={item}
          x={col(i % COLUMNS)}
          y={rowY[Math.floor(i / COLUMNS)] ?? rowY.at(-1) ?? 0}
          w={cellW}
          h={cellH}
          iconSize={iconSize}
          companion={false}
        />
      ))}
      {companions.map((item, j) => (
        <Cell
          key={item.id}
          view={view}
          item={item}
          x={fx(0.048 + 0.105 * (j + 0.5))}
          y={compY}
          w={compW}
          h={fh(0.24)}
          iconSize={compSize}
          companion
        />
      ))}
      {wide ? (
        <div
          className="feat a"
          style={{
            left: fx(0.683),
            top: fy(0.185),
            width: fw(0.27),
            height: fh(0.74),
          }}
        >
          {fav ? (
            <>
              <div className="h f-ui">{text.L("fav")}</div>
              <img src={I(`keep:${fav.id}`)} alt="" />
              <div className="n f-ui">{text.T("keep", fav.id)}</div>
              <div className="o f-ui">
                {fav.npc ? text.T("npc", fav.npc) : ""}
              </div>
              {fav.chambers ? (
                <div className="ch f-ui num">
                  {text.L("chambers", { n: text.N(fav.chambers) })}
                </div>
              ) : null}
            </>
          ) : (
            <>
              <img src={U("missingKeep")} alt="" style={FAV_ICON_STYLE} />
              <div className="o f-ui">{text.G("undiscovered")}</div>
            </>
          )}
          <div className="tot f-ui num">
            <div>
              <span>{text.G("keepsakes")}</span>
              <span>
                {own} / {items.length}
              </span>
            </div>
            <div>
              <span>{text.L("companions")}</span>
              <span>
                {compOwn} / {companions.length}
              </span>
            </div>
          </div>
        </div>
      ) : null}
    </>
  );
}

export function HxKeepsakesWidget(props: Readonly<WidgetProps>) {
  return (
    <HadesWidget
      {...props}
      type="g_hades_keepsakes"
      label={label}
      render={render}
    />
  );
}
