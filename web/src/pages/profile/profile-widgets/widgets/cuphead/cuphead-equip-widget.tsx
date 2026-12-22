import { useCallback, useState } from "react";
import cn from "classnames";
import type { WidgetProps } from "../widget-props";
import { CupheadWidget, type CupheadView } from "./cuphead-widget";
import { CupImg, CupSprite } from "./cuphead-parts";
import { CupSheet, type SheetSpec } from "./cuphead-sheet";
import {
  cropStyle,
  CupFront,
  CUPHEAD_FRONTS,
  FRONT_EDGE,
  type FrontMetrics,
} from "./cuphead-front";
import { readEquip } from "./cuphead-data";
import { CUPHEAD_SUPERS } from "./cuphead-tables";
import type { CupheadEquip } from "./cuphead-types";
import "./cuphead-equip.scss";

const SUPER_SPRITES: Readonly<Record<string, string>> = {
  energy_beam: "eq_sup_beam",
  invincibility: "eq_sup_inv",
  giant_ghost: "eq_sup_ghost",
};

const CARD_SLOTS_X = [15.7, 32.8, 50.1, 66.8, 83.8] as const;
const CARD_WIDTH = 585;
const CARD_HEIGHT = 665;
const CARD_SPEC: Omit<SheetSpec, "id"> = {
  size: [585, 665],
  crop: [11, 10, 10, 8],
  inset: [0, 0, 0, 0],
  xs: [
    [36, 51],
    [532, 547],
  ],
  grain: {
    frame: [36, 547],
    seams: [51, 532],
    rows: [44, 572],
    columns: [39, 524],
    iconsTop: 440,
    sample: [42, 405, 90, 42],
  },
  lower: {
    from: 560,
    xs: [
      [130, 200],
      [385, 455],
    ],
  },
  ys: [450, 456],
  minHeight: CARD_HEIGHT - 21,
};
const CARD_SPECS: Readonly<Record<"card_cup" | "card_mug", SheetSpec>> = {
  card_cup: { id: "card_cup", ...CARD_SPEC },
  card_mug: { id: "card_mug", ...CARD_SPEC },
};

type Front = (typeof CUPHEAD_FRONTS)["cuphead"];

type Kind = "weapon" | "super" | "charm";

interface Slot {
  label: string;
  key: string | null;
  kind: Kind;
  none: string;
}

const iconId = (key: string, mugman: boolean) => {
  if (!(CUPHEAD_SUPERS as readonly string[]).includes(key)) return `w/${key}`;
  return `w/${key}_${mugman ? "m" : "c"}`;
};

const body = (value: string) => value.replaceAll("\n", " ");

function useSlots(view: CupheadView, equip: CupheadEquip): Slot[] {
  const { text } = view;
  return [
    {
      label: text.game("wA"),
      key: equip.shotA,
      kind: "weapon",
      none: text.game("noneW"),
    },
    {
      label: text.game("wB"),
      key: equip.shotB,
      kind: "weapon",
      none: text.game("noneW"),
    },
    {
      label: text.game("super"),
      key: equip.super,
      kind: "super",
      none: text.game("noneS"),
    },
    {
      label: text.game("charm"),
      key: equip.charm,
      kind: "charm",
      none: text.game("noneC"),
    },
  ];
}

const keepNumeral = (name: string) => name.replace(/ (?=[IVX]+$)/, "\u00a0");

const slotName = ({ text }: CupheadView, slot: Slot) =>
  slot.key ? text.item(slot.key, "name") : slot.none;

function ItemTip({ view, slot }: Readonly<{ view: CupheadView; slot: Slot }>) {
  const { text } = view;
  if (!slot.key) {
    return (
      <span className="cup-tp">
        <b>{slot.none}</b>
        <em>{slot.label}</em>
      </span>
    );
  }
  return (
    <span className="cup-tp">
      <b>{text.item(slot.key, "name")}</b>
      <em>{text.item(slot.key, "subtext") || slot.label}</em>
      {body(text.item(slot.key, "description"))}
    </span>
  );
}

function SlotIcon({
  view,
  slot,
  mugman,
}: Readonly<{ view: CupheadView; slot: Slot; mugman: boolean }>) {
  const { art } = view;
  if (!slot.key) {
    return <CupSprite art={art} id="eq_empty" className="cup-equip-empty" />;
  }
  if (slot.kind === "super") {
    const sprite = SUPER_SPRITES[slot.key];
    if (sprite) {
      return <CupSprite art={art} id={sprite} className="cup-equip-super" />;
    }
  }
  return <CupImg art={art} id={iconId(slot.key, mugman)} />;
}

const LAST = CARD_SLOTS_X.length - 1;

function EquipCard(view: Readonly<CupheadView>) {
  const { art, text } = view;
  const equip = readEquip(view.data);
  const slots = useSlots(view, equip);
  const [selected, setSelected] = useState(0);
  const names = [
    ...slots.map((slot) => slotName(view, slot)),
    text.game("clist"),
  ];
  const labels = [...slots.map((slot) => slot.label), text.game("listL")];
  const select = (index: number) => ({
    onMouseEnter: () => setSelected(index),
    onFocus: () => setSelected(index),
  });

  return (
    <CupSheet
      art={art}
      spec={CARD_SPECS[equip.mugman ? "card_mug" : "card_cup"]}
    >
      {({ scale, extraX, extraY }) => (
        <div
          className="cup-equip-card"
          style={{
            width: CARD_WIDTH,
            height: CARD_HEIGHT,
            left: (extraX / 2 - CARD_SPEC.crop[3]) * scale,
            top: (extraY - CARD_SPEC.crop[0]) * scale,
            transform: `scale(${scale})`,
          }}
        >
          {slots.map((slot, index) => (
            <button
              key={slot.label}
              type="button"
              className="cup-tw cup-equip-slot"
              style={{ left: `${CARD_SLOTS_X[index]}%` }}
              aria-label={names[index]}
              {...select(index)}
            >
              <SlotIcon view={view} slot={slot} mugman={equip.mugman} />
              <ItemTip view={view} slot={slot} />
            </button>
          ))}
          <button
            type="button"
            className="cup-equip-slot"
            style={{ left: `${CARD_SLOTS_X[LAST]}%` }}
            aria-label={names[LAST]}
            {...select(LAST)}
          >
            <CupSprite art={art} id="eq_list" className="cup-equip-list" />
          </button>
          <CupSprite
            art={art}
            id="eq_sel"
            className="cup-equip-sel"
            style={{ left: `${CARD_SLOTS_X[selected]}%` }}
          />
          {labels.map((label, index) => (
            <span
              key={label}
              className="cup-equip-label"
              style={{ left: `${CARD_SLOTS_X[index]}%` }}
            >
              {label}
            </span>
          ))}
          <span className="cup-equip-band">{names[selected]}</span>
        </div>
      )}
    </CupSheet>
  );
}

const COMPACT_WIDTH = 440;
const TIGHT_WIDTH = 540;

function planStrip({ width, height }: FrontMetrics, front: Front) {
  const [x0, y0, x1, y1] = front.character.box;
  const [left, top, right, bottom] = front.title.box;
  const compact = width < COMPACT_WIDTH;
  const tight = !compact && width < TIGHT_WIDTH;
  const inner = height - FRONT_EDGE * 2;
  const tall = compact
    ? Math.min(inner, 100)
    : Math.min(inner, tight ? 122 : inner);
  const wide = (tall * (x1 - x0)) / (y1 - y0);
  const character = {
    left: compact ? FRONT_EDGE - 30 : FRONT_EDGE,
    top: height - FRONT_EDGE - tall,
    width: wide,
    height: tall,
  };
  const items = character.left + character.width + (compact ? 3 : 7);
  const end = FRONT_EDGE + 2;
  const titleHeight = compact ? 32 : 45;
  const titleWidth = (titleHeight * (right - left)) / (bottom - top);
  const title = {
    left: items + (width - end - items - titleWidth) / 2,
    top: FRONT_EDGE,
    width: titleWidth,
    height: titleHeight,
  };
  return { compact, tight, character, items, end, title };
}

function EquipStrip(view: Readonly<CupheadView>) {
  const { art } = view;
  const equip = readEquip(view.data);
  const slots = useSlots(view, equip);
  const [selected, setSelected] = useState(0);
  const front = CUPHEAD_FRONTS[equip.mugman ? "mugman" : "cuphead"];
  const plan = useCallback(
    (metrics: FrontMetrics) => planStrip(metrics, front),
    [front]
  );
  return (
    <CupFront art={art} front={front} plan={plan}>
      {(metrics) => {
        const { compact, tight, items, end, title } = plan(metrics);
        return (
          <div
            className={cn("cup-equip-row", {
              "cup-equip-row--compact": compact,
              "cup-equip-row--tight": tight,
            })}
            style={{
              left: items,
              right: end,
              top: title.top + title.height,
              bottom: FRONT_EDGE,
            }}
          >
            {slots.map((slot, index) => (
              <button
                key={slot.label}
                type="button"
                className={cn("cup-tw", "cup-equip-pick", {
                  "cup-equip-pick--on": index === selected,
                  "cup-equip-pick--none": !slot.key,
                })}
                aria-label={slotName(view, slot)}
                onMouseEnter={() => setSelected(index)}
                onFocus={() => setSelected(index)}
              >
                <span
                  className="cup-equip-pick__disc"
                  style={cropStyle(art, front, front.disc)}
                >
                  <SlotIcon view={view} slot={slot} mugman={equip.mugman} />
                  {index === selected && (
                    <CupSprite
                      art={art}
                      id="eq_sel"
                      className="cup-equip-pick__ring"
                    />
                  )}
                </span>
                <span className="cup-equip-pick__name">
                  {index === selected && (
                    <span className="cup-equip-ribbon" aria-hidden="true">
                      <i style={cropStyle(art, front, front.ribbon.left)} />
                      <i style={cropStyle(art, front, front.ribbon.middle)} />
                      <i style={cropStyle(art, front, front.ribbon.right)} />
                    </span>
                  )}
                  <b>{keepNumeral(slotName(view, slot))}</b>
                </span>
                <ItemTip view={view} slot={slot} />
              </button>
            ))}
          </div>
        );
      }}
    </CupFront>
  );
}

function CupEquipView(view: Readonly<CupheadView>) {
  return view.size.h >= 3 ? <EquipCard {...view} /> : <EquipStrip {...view} />;
}

export function CupEquipWidget(props: Readonly<WidgetProps>) {
  return (
    <CupheadWidget
      {...props}
      type="g_cup_equip"
      render={(view) => <CupEquipView {...view} />}
    />
  );
}
