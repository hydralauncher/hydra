import { useState } from "react";
import type { WidgetProps } from "../widget-props";
import { CupheadWidget, type CupheadView } from "./cuphead-widget";
import { CupImg, CupPaper, CupSprite, type PaperSlice } from "./cuphead-parts";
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
const STRIP_HEIGHT = 162;
const STRIP_SLICES: readonly PaperSlice[] = [
  { from: 0, height: 146, at: 0 },
  { from: 619, height: 44, at: 118 },
];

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
    <div
      className="cup-equip-card"
      style={{
        backgroundImage: `url("${art.src(equip.mugman ? "card_mug" : "card_cup") ?? ""}")`,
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
  );
}

function EquipStrip(view: Readonly<CupheadView>) {
  const { art } = view;
  const equip = readEquip(view.data);
  const slots = useSlots(view, equip);
  return (
    <CupPaper
      art={art}
      id="card_blank"
      height={STRIP_HEIGHT}
      slices={STRIP_SLICES}
      className="cup-equip-strip"
    >
      <div className="cup-equip-strip__row">
        {slots.map((slot) => (
          <button
            key={slot.label}
            type="button"
            className="cup-tw cup-equip-item"
          >
            <span className="cup-equip-item__icon">
              <SlotIcon view={view} slot={slot} mugman={equip.mugman} />
            </span>
            <span className="cup-label">{slot.label}</span>
            <span className="cup-equip-item__name">{slotName(view, slot)}</span>
            <ItemTip view={view} slot={slot} />
          </button>
        ))}
      </div>
    </CupPaper>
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
      backdrop={({ data, size }) => {
        if (size.h < 3) return "card_blank";
        return readEquip(data).mugman ? "card_mug" : "card_cup";
      }}
      render={(view) => <CupEquipView {...view} />}
    />
  );
}
