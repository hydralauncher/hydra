import { useState } from "react";
import {
  geometryDashWidget,
  type GeometryDashView,
} from "./geometry-dash-widget";
import {
  ICON_KINDS,
  count,
  readColors,
  records,
  type IconColors,
} from "./geometry-dash-data";
import { Backdrop, Button, Sprite, Stage, Text } from "./geometry-dash-parts";
import { Icon } from "./geometry-dash-icons";

const PER_PAGE = 36;
const DEFAULT_CUBES = [1, 2, 3, 4];
const UI_CELLS = 21;
const LOCK_CELL = 0;
const FRAME_CELL = 1;
const ARROW_CELL = 2;
const TAB_CELL = 3;

interface Kit {
  total: number;
  owned: Set<number>;
  selected: number;
  bought: number;
  chest: number;
}

interface IconKit {
  iconType: number;
  colors: IconColors;
  kinds: Kit[];
}

const uiStyle = (view: GeometryDashView, cell: number, size: number) => ({
  width: size,
  height: size,
  backgroundImage: `url(${view.art.src("iconkit_ui")})`,
  backgroundPosition: `${-cell * size}px 0`,
  backgroundSize: `${UI_CELLS * size}px ${size}px`,
});

function Card({
  kit,
  view,
}: Readonly<{ kit: IconKit; view: GeometryDashView }>) {
  const { t, number } = view.text;
  const pageOf = (kind: number) =>
    Math.floor((kit.kinds[kind].selected - 1) / PER_PAGE);
  const [shown, setShown] = useState<{ kind: number; page: number } | null>(
    null
  );
  const home = kit.iconType < ICON_KINDS.length ? kit.iconType : 0;
  const kind = shown?.kind ?? home;
  const current = kit.kinds[kind];
  const pages = Math.max(1, Math.ceil(current.total / PER_PAGE));
  const page = Math.min(shown?.page ?? pageOf(kind), pages - 1);
  const turn = (step: number) =>
    setShown({ kind, page: (page + step + pages) % pages });
  const ids = Array.from(
    {
      length: Math.max(0, Math.min(PER_PAGE, current.total - page * PER_PAGE)),
    },
    (_, index) => page * PER_PAGE + index + 1
  );
  const name = t(`widget_geometry_dash_${ICON_KINDS[kind]}`);

  return (
    <Stage
      view={view}
      width={378}
      height={243}
      onArrow={pages > 1 ? turn : undefined}
      background={
        <Backdrop view={view} image="gradient" color="rgb(147, 147, 147)" />
      }
    >
      <div className="gd-center" style={{ top: 18 }}>
        <Text view={view} px={18}>
          {name}
        </Text>
      </div>
      <div className="gd-kit__preview">
        <Icon
          view={view}
          kind={ICON_KINDS[kind]}
          id={current.selected}
          size={36}
          colors={kit.colors}
          variant="player"
          label={t("widget_geometry_dash_your_icon", {
            kind: name,
            id: current.selected,
          })}
        />
      </div>
      <Sprite
        view={view}
        name="floor"
        width={340}
        height={1.5}
        style={{ position: "absolute", left: 19, top: 80 }}
      />
      <div className="gd-kit__tabs">
        {ICON_KINDS.map((key, index) => (
          <Button
            key={key}
            label={t("widget_geometry_dash_unlocked_of", {
              kind: t(`widget_geometry_dash_${key}`),
              value: number(kit.kinds[index].owned.size),
              all: number(kit.kinds[index].total),
            })}
            pressed={index === kind}
            onClick={() => setShown({ kind: index, page: pageOf(index) })}
            style={uiStyle(
              view,
              TAB_CELL + index * 2 + (index === kind ? 0 : 1),
              21
            )}
          />
        ))}
      </div>
      <div className="gd-kit__well" />
      <div className="gd-kit__grid">
        {ids.map((id) => {
          const has = current.owned.has(id);
          const selected = id === current.selected;
          let state = "widget_geometry_dash_icon_locked";
          if (has) {
            state = selected
              ? "widget_geometry_dash_icon_selected"
              : "widget_geometry_dash_icon_unlocked";
          }
          return (
            <div key={id} role="img" aria-label={t(state, { kind: name, id })}>
              <Icon
                view={view}
                kind={ICON_KINDS[kind]}
                id={id}
                size={17}
                colors={kit.colors}
                variant={has ? "owned" : "locked"}
              />
              {!has && (
                <span
                  className="gd-kit__lock"
                  style={uiStyle(view, LOCK_CELL, 16)}
                />
              )}
              {selected && (
                <span
                  className="gd-kit__frame"
                  style={uiStyle(view, FRAME_CELL, 24)}
                />
              )}
            </div>
          );
        })}
      </div>
      {pages > 1 && (
        <>
          <Button
            label={t("widget_geometry_dash_previous_page")}
            onClick={() => turn(-1)}
            className="gd-kit__arrow"
            style={{ left: 5.5, ...uiStyle(view, ARROW_CELL, 24) }}
          />
          <Button
            label={t("widget_geometry_dash_next_page")}
            onClick={() => turn(1)}
            className="gd-kit__arrow gd-flip"
            style={{ left: 348.5, ...uiStyle(view, ARROW_CELL, 24) }}
          />
          <div className="gd-dots gd-kit__dots" aria-hidden="true">
            {Array.from({ length: pages }, (_, index) => (
              <Sprite
                key={index}
                view={view}
                name={index === page ? "dotOn" : "dotOff"}
                height={12.4}
              />
            ))}
          </div>
        </>
      )}
    </Stage>
  );
}

export const GeometryDashIconKitWidget = geometryDashWidget<IconKit>({
  type: "g_gd_icon_kit",
  needsNames: true,
  hasControls: true,
  read: (data, names) => {
    const saved = records(data.kinds);
    if (!saved.length) return null;
    return {
      iconType: count(data.iconType),
      colors: readColors(data.colors),
      kinds: ICON_KINDS.map((kind, index) => {
        const own = saved[index] ?? {};
        const selected = Math.min(
          Math.max(1, count(own.selected)),
          names.icons.kinds[kind]?.count ?? 1
        );
        const owned = new Set(
          Array.isArray(own.owned) ? own.owned.map(count).filter(Boolean) : []
        );
        for (const id of kind === "cube" ? DEFAULT_CUBES : [1]) owned.add(id);
        owned.add(selected);
        const known = names.icons.kinds[kind]?.count ?? 0;
        return {
          total: Math.min(Math.max(count(own.total) || known, selected), known),
          owned,
          selected,
          bought: count(own.bought),
          chest: count(own.chest),
        };
      }),
    };
  },
  summary: (kit, { t, number }) =>
    t("widget_geometry_dash_icon_kit_summary", {
      value: number(kit.kinds.reduce((sum, kind) => sum + kind.owned.size, 0)),
      all: number(kit.kinds.reduce((sum, kind) => sum + kind.total, 0)),
    }),
  render: (kit, view) => <Card kit={kit} view={view} />,
});
