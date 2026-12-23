import {
  useState,
  type CSSProperties,
  type PointerEvent as ReactPointerEvent,
} from "react";
import type { WidgetProps } from "../widget-props";
import {
  flatMatrix,
  mapPoint,
  quadMatrix,
  type Point,
  type Quad,
} from "./quad";
import { readCase } from "./re4-data";
import type { Re4Case, Re4CaseItem, Re4CaseSize } from "./re4-types";
import { Re4Cover, Re4Picture } from "./re4-picture";
import type { Re4Text } from "./re4-text";
import { Re4Widget, type Re4View } from "./re4-widget";

interface CaseArt {
  w: number;
  h: number;
  quad: Quad;
}

const CASES: Readonly<Record<Re4CaseSize, CaseArt>> = {
  s: {
    w: 590,
    h: 421,
    quad: [
      [69.58, 116.71],
      [519.58, 116.71],
      [534.22, 352.26],
      [54.94, 352.26],
    ],
  },
  m: {
    w: 655,
    h: 469,
    quad: [
      [79.56, 124.07],
      [574.56, 124.07],
      [593.56, 400.5],
      [60.57, 400.5],
    ],
  },
  l: {
    w: 725,
    h: 524,
    quad: [
      [92.33, 133.97],
      [632.33, 133.97],
      [656.28, 451.58],
      [68.39, 451.58],
    ],
  },
  xl: {
    w: 889,
    h: 524,
    quad: [
      [106.76, 133.97],
      [781.76, 133.97],
      [811.69, 451.58],
      [76.83, 451.58],
    ],
  },
};

const MAX_ART_SCALE = 1.2;

const COUNT_CELL_HEIGHT = 0.531;
const COUNT_GLYPH_UNITS = 15;
const COUNT_GLYPH_WIDTH = 9.77;
const COUNT_GLYPH_OVERLAP = -0.77;
const COUNT_BOX_WIDTHS = [0, 9.87, 18, 26];
const COUNT_BOX_HEIGHT = 16;
const COUNT_INSET = { x: 1, y: 2 };
const MAX_COUNT = 999;
const UNLIMITED_GLYPHS = ["dash", "dash", "dash"];

const MARK = { width: 0.62, x: 0.123, y: 0.156, aspect: 68 / 72 };

const TIP_HALF_WIDTH = 114;
const TIP_ABOVE = 10;
const TIP_BELOW = 18;

const LEVELS = [
  ["firepower", "firepower"],
  ["firingSpeed", "firing_speed"],
  ["reloadSpeed", "reload_speed"],
  ["capacity", "capacity"],
] as const;

const scaleQuad = ([a, b, c, d]: Quad, scale: number): Quad => {
  const point = ([x, y]: Point): Point => [x * scale, y * scale];
  return [point(a), point(b), point(c), point(d)];
};

const clipOf = (quad: Quad) =>
  `polygon(${quad.map(([x, y]) => `${x}px ${y}px`).join(", ")})`;

const countGlyphs = ({ count, hasUnlimitedAmmo }: Re4CaseItem) => {
  if (hasUnlimitedAmmo) return UNLIMITED_GLYPHS;
  if (count === null) return null;
  return Array.from(String(Math.min(MAX_COUNT, Math.round(count))));
};

const countText = (
  { count, hasUnlimitedAmmo, kind }: Re4CaseItem,
  { t, number }: Re4Text
) => {
  if (hasUnlimitedAmmo) return t("widget_re4_unlimited_ammo");
  if (count === null) return null;
  const value = number(count);
  if (kind === "weapon") {
    return t("widget_re4_rounds_loaded", { count, value });
  }
  if (kind === "ammo") return t("widget_re4_rounds", { count, value });
  return t("widget_re4_quantity", { value });
};

const itemKey = (item: Re4CaseItem) => `${item.column}:${item.row}:${item.id}`;

function CountBox({
  view,
  glyphs,
  corner,
  unit,
}: Readonly<{ view: Re4View; glyphs: string[]; corner: Point; unit: number }>) {
  const width = COUNT_BOX_WIDTHS[glyphs.length] * unit;
  const height = COUNT_BOX_HEIGHT * unit;
  return (
    <span
      className="re4-case__count"
      aria-hidden
      style={{
        left: corner[0] - COUNT_INSET.x * unit - width,
        top: corner[1] - COUNT_INSET.y * unit - height,
        width,
        height,
      }}
    >
      {glyphs.map((glyph, index) => (
        <img
          key={index}
          src={view.art(`case/count-${glyph}.png`)}
          alt=""
          draggable={false}
          style={{
            width: COUNT_GLYPH_WIDTH * unit,
            height: COUNT_GLYPH_UNITS * unit,
            marginLeft: index === 0 ? 0 : COUNT_GLYPH_OVERLAP * unit,
          }}
        />
      ))}
    </span>
  );
}

function ItemTip({
  view,
  item,
  style,
}: Readonly<{ view: Re4View; item: Re4CaseItem; style: CSSProperties }>) {
  const { t } = view.text;
  const { kind, levels, name } = item;
  const count = countText(item, view.text);
  return (
    <div role="tooltip" className="re4-tip" style={style}>
      <div className="re4-tip__title">
        <b>{name}</b>
        {kind && <span>{t(`widget_re4_kind_${kind}`)}</span>}
      </div>
      {count && <span className="re4-tip__line">{count}</span>}
      {levels && (
        <dl className="re4-tip__levels">
          {LEVELS.map(([key, label]) => (
            <div key={key}>
              <dt>{t(`widget_re4_level_${label}`)}</dt>
              <dd>{levels[key]}</dd>
            </div>
          ))}
        </dl>
      )}
    </div>
  );
}

function CaseCard({
  view,
  content,
}: Readonly<{ view: Re4View; content: Re4Case }>) {
  const [active, setActive] = useState<string | null>(null);
  const [pointer, setPointer] = useState<Point | null>(null);
  const { art, box, text } = view;
  const { columns, items, rows, size } = content;

  const image = CASES[size];
  const scale = Math.min(box.w / image.w, box.h / image.h, MAX_ART_SCALE);
  const width = image.w * scale;
  const height = image.h * scale;
  const left = (box.w - width) / 2;
  const top = (box.h - height) / 2;
  const quad = scaleQuad(image.quad, scale);
  const topEdge = quad[1][0] - quad[0][0];
  const bottomEdge = quad[2][0] - quad[3][0];
  const cell = (topEdge + bottomEdge) / 2 / columns;
  const gridWidth = cell * columns;
  const gridHeight = cell * rows;
  const matrix = quadMatrix(gridWidth, gridHeight, quad);
  const unit = (COUNT_CELL_HEIGHT * topEdge) / columns / COUNT_GLYPH_UNITS;
  const at = (column: number, row: number) =>
    mapPoint(matrix, column * cell, row * cell);

  const boxOf = (item: Re4CaseItem): CSSProperties => {
    const { column, row } = item;
    const itemWidth = item.columns * cell;
    const itemHeight = item.rows * cell;
    return {
      width: itemWidth,
      height: itemHeight,
      transform: flatMatrix(itemWidth, itemHeight, [
        at(column, row),
        at(column + item.columns, row),
        at(column + item.columns, row + item.rows),
        at(column, row + item.rows),
      ]),
    };
  };

  const equipped = items.find((item) => item.equipped);
  const markOf = (item: Re4CaseItem): CSSProperties => {
    const [x, y] = at(item.column, item.row);
    const cellWidth = at(item.column + 1, item.row)[0] - x;
    return {
      left: x + MARK.x * cellWidth,
      top: y + MARK.y * cellWidth,
      width: MARK.width * cellWidth,
      height: MARK.width * cellWidth * MARK.aspect,
    };
  };

  const hovered = items.find((item) => itemKey(item) === active);
  const tipStyle = (item: Re4CaseItem): CSSProperties => {
    const [centerX, centerY] = at(
      item.column + item.columns / 2,
      item.row + item.rows / 2
    );
    const [x, y] = pointer ?? [left + centerX, top + centerY];
    const isLower = y > box.h / 2;
    return {
      left: Math.min(Math.max(x, TIP_HALF_WIDTH), box.w - TIP_HALF_WIDTH),
      top: isLower ? y - TIP_ABOVE : y + TIP_BELOW,
      transform: `translate(-50%, ${isLower ? "-100%" : "0"})`,
    };
  };

  const track = (event: ReactPointerEvent<HTMLDivElement>) => {
    const element = event.currentTarget;
    const rect = element.getBoundingClientRect();
    const zoom = element.offsetWidth ? rect.width / element.offsetWidth : 1;
    setPointer([
      (event.clientX - rect.left) / zoom,
      (event.clientY - rect.top) / zoom,
    ]);
  };
  const release = () => {
    setActive(null);
    setPointer(null);
  };

  return (
    <div
      className="re4-case"
      role="group"
      aria-label={text.t("widget_re4_case_summary", {
        size: size.toUpperCase(),
        columns,
        rows,
        count: items.length,
        used: content.cellsUsed,
        total: columns * rows,
      })}
      onPointerMove={track}
      onPointerLeave={release}
    >
      <Re4Cover view={view} path="case/background.webp" />
      <div className="re4-case__shade" />
      <div className="re4-case__art" style={{ left, top, width, height }}>
        <Re4Picture
          view={view}
          path={`case/case-${size}.webp`}
          width={width}
          height={height}
          className="re4-case__image"
        />
        <div className="re4-case__lining" style={{ clipPath: clipOf(quad) }} />
        {items.map((item) => {
          const key = itemKey(item);
          const count = countText(item, text);
          const name = count ? `${item.name}, ${count}` : item.name;
          return (
            <button
              key={key}
              type="button"
              className="re4-case__item"
              aria-label={name}
              onPointerEnter={() => setActive(key)}
              onPointerLeave={() => setActive(null)}
              onFocus={(event) => {
                if (!event.currentTarget.matches(":focus-visible")) return;
                setPointer(null);
                setActive(key);
              }}
              onBlur={() => setActive(null)}
              style={boxOf(item)}
            >
              {key === active && <span className="re4-case__cursor" />}
              {item.equipped && <span className="re4-case__equipped" />}
              <img
                src={art(`case/items/${item.id}-${item.orientation}.webp`)}
                alt=""
                draggable={false}
              />
            </button>
          );
        })}
        {items.map((item) => {
          const glyphs = countGlyphs(item);
          return (
            glyphs && (
              <CountBox
                key={itemKey(item)}
                view={view}
                glyphs={glyphs}
                corner={at(item.column + item.columns, item.row + item.rows)}
                unit={unit}
              />
            )
          );
        })}
        {equipped && (
          <img
            className="re4-case__mark"
            src={art("case/equipped.png")}
            alt=""
            draggable={false}
            style={markOf(equipped)}
          />
        )}
      </div>
      {hovered && (
        <ItemTip view={view} item={hovered} style={tipStyle(hovered)} />
      )}
    </div>
  );
}

const renderCase = (view: Re4View) => {
  const content = readCase(view.data);
  if (content) return <CaseCard view={view} content={content} />;
  return (
    <p className="re4-case__none">{view.text.t("widget_re4_case_none")}</p>
  );
};

export function Re4CaseWidget(props: Readonly<WidgetProps>) {
  return <Re4Widget {...props} type="g_re4_case" render={renderCase} />;
}
