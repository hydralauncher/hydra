import type { CSSProperties, ReactNode } from "react";
import { isRecord } from "../slot-game/slot-section";
import {
  list,
  num,
  readWeapons,
  str,
  tierOf,
  type Weapon,
} from "./cyberpunk-data";
import { Frame, Img, Title, cssUrl, useCell } from "./cyberpunk-parts";
import { cyberpunkWidget, type CyberpunkView } from "./cyberpunk-widget";

const GLITCH = ["r", "c", "s1", "s2", "b"];
const CROSS_COLUMNS = 6;

const MAX_VISIBLE_MODS = 6;

export const pickWeapon = (weapons: Weapon[], chosen: unknown) =>
  weapons.find((weapon) => weapon.id === chosen) ?? weapons[0];

function WeaponBody({
  view,
  weapons,
}: Readonly<{ view: CyberpunkView; weapons: Weapon[] }>) {
  const { w, h, settings } = useCell();
  const { t } = view.text;
  const weapon = pickWeapon(weapons, settings.weapon);
  const tier = tierOf(weapon.quality);
  const hasStats = w === 3;
  const short = h === 1;
  const panel = hasStats ? view.box.w - 262 : view.box.w;
  const rows = short ? 3 : 4;
  const top = 44;
  const height = view.box.h - top - 30;
  const icon = view.names.weapons[weapon.name];
  const item = icon ? view.art.item(icon) : null;
  const widest = short ? 205 : Math.min(400, panel * 0.74);
  const ratio = item ? item.w / item.h : 2;
  const width = Math.min(widest, (short ? 92 : 200) * ratio);
  const crosses = Array.from({ length: CROSS_COLUMNS * rows }, (_, index) => ({
    x: Math.floor(index / rows),
    y: index % rows,
  }));
  const fact = (label: string, value: ReactNode) => (
    <div className="cp-fact">
      <span className="u">{label}</span>
      <b className="n">{value}</b>
    </div>
  );
  return (
    <Frame view={view} kind="v2 wp">
      <div className="abs" style={{ left: 18, top: 11, width: panel - 46 }}>
        <div className="cp-weapon-name">
          <span>{weapon.name}</span>
          {tier && (
            <span>
              {t("widget_cyberpunk_tier", { tier })}
              {"+".repeat(weapon.plus ?? 0)}
              {weapon.iconic && ` / ${t("widget_cyberpunk_iconic")}`}
            </span>
          )}
        </div>
        <div className="rl" />
      </div>
      {crosses.map(({ x, y }) => (
        <i
          key={`${x}-${y}`}
          className="abs wx"
          style={{
            left: 26 + (x * (panel - 56)) / (CROSS_COLUMNS - 1),
            top: top + 8 + (y * (height - 16)) / (rows - 1),
          }}
        />
      ))}
      {icon && item ? (
        <div
          className="abs wh"
          style={{
            left: panel / 2 - width / 2,
            top: top + height / 2 - width / ratio / 2,
            width,
            filter: "drop-shadow(0 8px 18px rgba(0,0,0,.6))",
          }}
        >
          <Img view={view} id={icon} className="gb cp-fit" alt={weapon.name} />
          {GLITCH.map((layer) => (
            <i
              key={layer}
              className={`gl g-${layer}`}
              aria-hidden="true"
              style={{ "--a": cssUrl(view, icon) } as CSSProperties}
            />
          ))}
        </div>
      ) : (
        <div
          className="abs cp-weapon-none"
          style={{ left: 0, width: panel, top: top + height / 2 - 24 }}
        >
          <b className="u">{weapon.name}</b>
        </div>
      )}
      <span
        className="abs hd"
        style={{ left: 18, bottom: short ? 8 : 22, fontSize: 13 }}
      >
        {t("widget_cyberpunk_favorite_weapon")}
      </span>
      {hasStats && (
        <div
          className="abs cp-facts"
          style={{ right: 34, top: 16, width: 218 }}
        >
          {tier && fact(t("widget_cyberpunk_quality"), `${tier} / 5`)}
          {fact(t("widget_cyberpunk_upgrades"), weapon.upgrades ?? 0)}
          {fact(
            t("widget_cyberpunk_origin"),
            weapon.crafted
              ? t("widget_cyberpunk_crafted")
              : t("widget_cyberpunk_found")
          )}
          {fact(t("widget_cyberpunk_mods"), weapon.mods.length)}
          <div className="cn cp-mods">
            {weapon.mods.slice(0, MAX_VISIBLE_MODS).map((mod, index) => (
              <span key={index}>{mod}</span>
            ))}
          </div>
        </div>
      )}
    </Frame>
  );
}

export const CyberpunkWeaponWidget = cyberpunkWidget<Weapon[]>({
  type: "g_cyberpunk_weapon",
  minWidth: (size) => (size.w === 3 ? 620 : 0),
  read: (data) => {
    const weapons = readWeapons(data.weapons);
    return weapons.length > 0 ? weapons : null;
  },
  summary: (weapons, { t }, settings) =>
    t("widget_cyberpunk_weapon_summary", {
      name: pickWeapon(weapons, settings.weapon).name,
    }),
  render: (weapons, view) => <WeaponBody view={view} weapons={weapons} />,
});

interface Gear {
  name: string;
  quality: string | null;
  quantity: number | null;
  iconic: boolean;
  mods: number;
}

interface Kit {
  weapons: Gear[];
  cyberware: (Gear | null)[];
  quick: Gear[];
}

const readGear = (value: unknown): Gear | null => {
  if (!isRecord(value)) return null;
  const name = str(value.name);
  if (!name) return null;
  return {
    name,
    quality: str(value.quality),
    quantity: num(value.quantity),
    iconic: value.iconic === true,
    mods: num(value.mods) ?? 0,
  };
};

const readGearList = (value: unknown) =>
  list(value).flatMap((item) => readGear(item) ?? []);

const QUICK_ICONS = [
  { match: /maxdoc/i, icon: "cell2/maxdoc" },
  { match: /grenade/i, icon: "cell2/frag" },
];

const quickIcon = (name = "") =>
  QUICK_ICONS.find(({ match }) => match.test(name))?.icon;

const CELL_HEIGHT = 98;
const CELL_WIDTH = 109;
const WIDE_CELL_WIDTH = 328;
const MAX_DOTS = 6;

function Cell({
  view,
  gear,
  wide = false,
  zoom,
  icon,
}: Readonly<{
  view: CyberpunkView;
  gear: Gear | null;
  wide?: boolean;
  zoom: number;
  icon?: string;
}>) {
  const tier = tierOf(gear?.quality ?? null);
  const width = (wide ? WIDE_CELL_WIDTH : CELL_WIDTH) * zoom;
  const rank = tier === 5 ? "5" : "4";
  const background = wide
    ? `cell2/w${gear?.iconic ? "5i" : rank}`
    : `cell2/s${rank}`;
  return (
    <span
      className="ic"
      title={gear?.name}
      style={{
        width,
        height: CELL_HEIGHT * zoom,
        backgroundImage: cssUrl(view, background),
      }}
    >
      {icon && (
        <Img
          view={view}
          id={icon}
          alt={gear?.name}
          className={wide ? "cp-ic-wide" : "cp-ic-art"}
        />
      )}
      {gear &&
        Array.from({ length: Math.min(gear.mods, MAX_DOTS) }, (_, index) => (
          <i
            key={index}
            className="dt"
            style={{
              left: (wide ? 22 : 18) * zoom + (index % 2) * 13 * zoom,
              top: 9 * zoom + Math.floor(index / 2) * 13 * zoom,
              width: 9 * zoom,
              height: 9 * zoom,
            }}
          />
        ))}
      {gear?.quantity && gear.quantity > 1 && (
        <b
          className="n"
          style={{
            left: (wide ? 20 : 15) * zoom,
            bottom: 4 * zoom,
            fontSize: (wide ? 18 : 14) * zoom,
          }}
        >
          {gear.quantity}
        </b>
      )}
      {gear && (wide || !icon) && (
        <span
          className="u"
          style={{
            bottom: (wide ? 7 : 40) * zoom,
            fontSize: (wide ? 13 : 11) * (wide ? zoom : 1),
            color: gear.iconic ? "#e5a83a" : "#9aa3a5",
          }}
        >
          {gear.name}
        </span>
      )}
    </span>
  );
}

function LoadoutBody({
  view,
  kit,
}: Readonly<{ view: CyberpunkView; kit: Kit }>) {
  const { w } = useCell();
  const { t } = view.text;
  const wide = w === 3;
  const weaponZoom = wide ? 1 : 0.92;
  const smallZoom = wide ? 1.25 : 0.56;
  const group = (title: string, body: ReactNode) => (
    <div className="cp-col" style={{ gap: 5 }}>
      <Title>{title}</Title>
      {body}
    </div>
  );
  return (
    <Frame view={view} kind="v2 lo">
      <div
        className="pad"
        style={{
          padding: "14px 34px 16px 30px",
          flexDirection: "row",
          gap: wide ? 46 : 22,
          alignItems: "center",
        }}
      >
        {group(
          t("widget_cyberpunk_weapons"),
          <div className="cp-col" style={{ gap: 3 }}>
            {[0, 1, 2].map((index) => {
              const gear = kit.weapons[index] ?? null;
              return (
                <Cell
                  key={index}
                  view={view}
                  gear={gear}
                  wide
                  zoom={weaponZoom}
                  icon={gear ? view.names.weapons[gear.name] : undefined}
                />
              );
            })}
          </div>
        )}
        <div className="cp-col" style={{ gap: wide ? 24 : 22 }}>
          {group(
            t("widget_cyberpunk_cyberware"),
            <div className="cp-row" style={{ gap: 3 }}>
              {kit.cyberware.map((gear, index) => (
                <Cell
                  key={index}
                  view={view}
                  gear={gear}
                  zoom={smallZoom}
                  icon={gear ? view.names.implants[gear.name] : undefined}
                />
              ))}
            </div>
          )}
          {group(
            t("widget_cyberpunk_quick_access"),
            <div className="cp-row" style={{ gap: 3 }}>
              {[0, 1].map((index) => (
                <Cell
                  key={index}
                  view={view}
                  gear={kit.quick[index] ?? null}
                  zoom={smallZoom}
                  icon={quickIcon(kit.quick[index]?.name)}
                />
              ))}
            </div>
          )}
        </div>
      </div>
    </Frame>
  );
}

export const CyberpunkLoadoutWidget = cyberpunkWidget<Kit>({
  type: "g_cyberpunk_loadout",
  minWidth: (size) => (size.w === 3 ? 820 : 540),
  read: (data) => {
    const kit = {
      weapons: readGearList(data.weapons),
      cyberware: [data.deck, data.arms, data.hands].map(readGear),
      quick: readGearList(data.quick),
    };
    const empty =
      kit.weapons.length === 0 &&
      kit.quick.length === 0 &&
      kit.cyberware.every((gear) => gear === null);
    return empty ? null : kit;
  },
  summary: (kit, { t }) =>
    t("widget_cyberpunk_loadout_summary", {
      list: [...kit.weapons, ...kit.cyberware, ...kit.quick]
        .flatMap((gear) => (gear ? [gear.name] : []))
        .join(", "),
    }),
  render: (kit, view) => <LoadoutBody view={view} kit={kit} />,
});
