import { useState, type CSSProperties } from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import type { WidgetProps } from "../widget-props";
import { CupheadWidget, type CupheadView } from "./cuphead-widget";
import { CupImg, CupSprite } from "./cuphead-parts";
import { readEquip } from "./cuphead-data";
import {
  CUPHEAD_CHARMS,
  CUPHEAD_DLC_ITEMS,
  CUPHEAD_SUPERS,
  CUPHEAD_WEAPONS,
} from "./cuphead-tables";
import type { CupheadEquip } from "./cuphead-types";
import "./cuphead-equip.scss";

const SUPER_SPRITES: Readonly<Record<string, string>> = {
  energy_beam: "eq_sup_beam",
  invincibility: "eq_sup_inv",
  giant_ghost: "eq_sup_ghost",
};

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

function EquipCard(view: Readonly<CupheadView>) {
  const { t } = useTranslation("user_profile");
  const { art, text } = view;
  const equip = readEquip(view.data);
  const slots = useSlots(view, equip);
  const [selected, setSelected] = useState(0);
  const owned = new Set([...equip.weapons, ...equip.supers, ...equip.charms]);
  const equipped = new Set(slots.map((slot) => slot.key));
  const current = slots[selected];
  const weaponsTitle = t("widget_cup_weapons");

  const groups: {
    title: string;
    keys: readonly string[];
    kind: Kind;
    label: string;
  }[] = [
    {
      title: weaponsTitle,
      keys: CUPHEAD_WEAPONS,
      kind: "weapon",
      label: text.game("wA"),
    },
    {
      title: text.game("superT"),
      keys: CUPHEAD_SUPERS,
      kind: "super",
      label: text.game("super"),
    },
    {
      title: text.game("charmT"),
      keys: CUPHEAD_CHARMS,
      kind: "charm",
      label: text.game("charm"),
    },
  ];

  return (
    <div
      className="cup-equip cup-equip--card"
      style={{ backgroundImage: `url("${art.src("card_blank") ?? ""}")` }}
    >
      <div className="cup-equip-top">
        {slots.map((slot, index) => (
          <button
            key={slot.label}
            type="button"
            className={cn("cup-tw", "cup-equip-slot", {
              "cup-equip-slot--on": index === selected,
            })}
            onMouseEnter={() => setSelected(index)}
            onFocus={() => setSelected(index)}
          >
            {index === selected && (
              <CupSprite art={art} id="eq_sel" className="cup-equip-sel" />
            )}
            <span className="cup-equip-slot__icon">
              <SlotIcon view={view} slot={slot} mugman={equip.mugman} />
            </span>
            <span className="cup-equip-slot__label">{slot.label}</span>
            <ItemTip view={view} slot={slot} />
          </button>
        ))}
      </div>
      <div className="cup-equip-band">
        {current.key ? text.item(current.key, "name") : current.none}
      </div>
      <div className="cup-equip-groups">
        {groups.map((group) => {
          const count = group.keys.filter((key) => owned.has(key)).length;
          return (
            <section key={group.kind} className="cup-equip-group">
              <header>
                <b>{group.title}</b>
                <span>
                  {count}
                  <small>/{group.keys.length}</small>
                </span>
              </header>
              <div className="cup-equip-grid">
                {group.keys.map((key) => {
                  const has = owned.has(key);
                  return (
                    <button
                      key={key}
                      type="button"
                      className={cn("cup-tw", "cup-equip-item", {
                        "cup-equip-item--no": !has,
                        "cup-equip-item--on": equipped.has(key),
                        "cup-equip-item--super": group.kind === "super",
                      })}
                      style={
                        {
                          "--cup-equip-i": group.keys.indexOf(key),
                        } as CSSProperties
                      }
                    >
                      <span className="cup-equip-item__icon">
                        <CupImg art={art} id={iconId(key, equip.mugman)} />
                        {CUPHEAD_DLC_ITEMS.has(key) && <i>DLC</i>}
                      </span>
                      <span className="cup-tp">
                        <b>{text.item(key, "name")}</b>
                        {has ? (
                          <>
                            <em>{text.item(key, "subtext")}</em>
                            {body(text.item(key, "description"))}
                          </>
                        ) : (
                          <em>{text.game("locked")}</em>
                        )}
                      </span>
                    </button>
                  );
                })}
              </div>
            </section>
          );
        })}
      </div>
    </div>
  );
}

function EquipStrip(view: Readonly<CupheadView>) {
  const { text } = view;
  const equip = readEquip(view.data);
  const slots = useSlots(view, equip);
  return (
    <div className="cup-equip cup-equip--strip">
      {slots.map((slot) => (
        <button
          key={slot.label}
          type="button"
          className="cup-tw cup-equip-slot cup-equip-slot--strip"
        >
          <span className="cup-equip-slot__icon">
            <SlotIcon view={view} slot={slot} mugman={equip.mugman} />
          </span>
          <span className="cup-equip-slot__label">{slot.label}</span>
          <span className="cup-equip-slot__name">
            {slot.key ? text.item(slot.key, "name") : slot.none}
          </span>
          <ItemTip view={view} slot={slot} />
        </button>
      ))}
    </div>
  );
}

function EquipMini(view: Readonly<CupheadView>) {
  const { text } = view;
  const equip = readEquip(view.data);
  const slots = useSlots(view, equip);
  const first = slots[0];
  return (
    <div className="cup-equip cup-equip--mini">
      <button type="button" className="cup-tw cup-equip-mini">
        <span className="cup-equip-slot__icon cup-equip-mini__icon">
          <SlotIcon view={view} slot={first} mugman={equip.mugman} />
        </span>
        <span className="cup-equip-slot__label">{first.label}</span>
        <span className="cup-equip-mini__name">
          {first.key ? text.item(first.key, "name") : first.none}
        </span>
        <span className="cup-tp">
          <b>{text.game("equip")}</b>
          {slots.map((slot, index) => (
            <span key={slot.label} className="cup-equip-line">
              {index > 0 && <br />}
              {slot.label}: {slot.key ? text.item(slot.key, "name") : slot.none}
            </span>
          ))}
        </span>
      </button>
    </div>
  );
}

function CupEquipView(view: Readonly<CupheadView>) {
  const { size } = view;
  if (size.h >= 3) return <EquipCard {...view} />;
  if (size.w >= 2) return <EquipStrip {...view} />;
  return <EquipMini {...view} />;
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
