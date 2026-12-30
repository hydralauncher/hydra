import { Fragment } from "react";
import {
  Art,
  At,
  clock,
  itemName,
  playHours,
  rarityColor,
  Room,
  Sheet,
  Slot,
  Text,
  Tip,
  useTerraria,
} from "./terraria-parts";
import type {
  Character,
  Equipment,
  Item,
  TerrariaData,
} from "./terraria-types";

export interface CardProps {
  data: TerrariaData;
  size: string;
  natural: [number, number];
}

type CharacterCard = CardProps & { character: Character };

function Vitals({
  character,
  gap = 14,
}: Readonly<{ character: Character; gap?: number }>) {
  const { lang } = useTerraria();
  return (
    <>
      <Art id="heart" width={22} height={22} />
      <span className="tr__t">
        {character.life}
        {lang.ui.hp}
      </span>
      <span style={{ width: gap }} />
      <Art id="mana" width={22} height={24} />
      <span className="tr__t">
        {character.mana}
        {lang.ui.mp}
      </span>
    </>
  );
}

function Strip({
  x,
  y,
  width,
  center,
  children,
}: Readonly<{
  x: number;
  y: number;
  width: number;
  center?: string;
  children?: React.ReactNode;
}>) {
  return (
    <At x={x} y={y} width={width} className="tr__strip">
      {center === undefined ? (
        children
      ) : (
        <span className="tr__t" style={{ margin: "auto" }}>
          {center}
        </span>
      )}
    </At>
  );
}

export function CharacterRow({
  character,
  size,
  natural,
}: Readonly<CharacterCard>) {
  const { lang } = useTerraria();
  if (size === "1x1") {
    return (
      <>
        <Room kind="small" />
        <Text x={132} y={54} width={136} size={26} big>
          {character.name}
        </Text>
        <At x={132} y={92} className="tr__line">
          <Art id="heart" width={22} height={22} />
          <span className="tr__t">
            {character.life}
            {lang.ui.hp}
          </span>
        </At>
        <At x={132} y={120} className="tr__line">
          <Art id="mana" width={22} height={24} />
          <span className="tr__t">
            {character.mana}
            {lang.ui.mp}
          </span>
        </At>
      </>
    );
  }
  const rest = natural[0] - 182;
  const big = size === "3x1";
  const difficulty = lang.ui[character.difficulty] ?? character.difficulty;
  const half = (rest - 12) / 2;
  return (
    <>
      <At x={14} y={14} width={140} height={140} className="tr__portrait">
        <Room kind="portrait" />
      </At>
      <Text x={172} y={28} width={rest - 10} size={32} big>
        {character.name}
      </Text>
      <At x={172} y={72} width={rest - 4} className="tr__dv" />
      {big ? (
        <>
          <Strip x={172} y={92} width={330}>
            <Vitals character={character} />
          </Strip>
          <Strip x={512} y={92} width={160} center={difficulty} />
          <Strip
            x={682}
            y={92}
            width={160}
            center={clock(character.playtimeSeconds)}
          />
        </>
      ) : (
        <>
          <Strip x={172} y={86} width={rest - 4}>
            <Art id="heart" width={22} height={22} />
            <span className="tr__t">
              {character.life}
              {lang.ui.hp}
            </span>
            <span style={{ flex: 1 }} />
            <Art id="mana" width={22} height={24} />
            <span className="tr__t">
              {character.mana}
              {lang.ui.mp}
            </span>
            <span style={{ flex: 0.4 }} />
          </Strip>
          <Strip x={172} y={122} width={half} center={difficulty} />
          <Strip
            x={172 + half + 8}
            y={122}
            width={half}
            center={clock(character.playtimeSeconds)}
          />
        </>
      )}
    </>
  );
}

const ARMOR_ICONS = ["head", "body", "legs"];
const VANITY_ICONS = ["vhead", "vbody", "vlegs"];
const MISC_ICONS = ["pet", "light", "cart", "mount", "hook"];

export function EquipmentBoard({
  equipment,
  size,
}: Readonly<CardProps & { equipment: Equipment }>) {
  const { lang } = useTerraria();
  const slots = 3 + equipment.accessories.length;
  const big = size === "3x2";
  let box = slots > 8 ? 40 : 44;
  if (slots > 9) box = 36;
  if (big) box = slots > 9 ? 48 : 52;
  const gap = big ? 5 : 4;
  const x = big ? 212 : 142;
  const pad = big ? 18 : 16;
  const height = pad + 2 + box + (big ? 7 : 6);
  const top = Math.max(8, (352 - height * 4) / 2);
  const rows = [
    {
      label: lang.ui.equip,
      items: [...equipment.armor, ...equipment.accessories],
      kind: "slot_equip",
      icon: (i: number) => (i < 3 ? ARMOR_ICONS[i] : "acc"),
    },
    {
      label: lang.ui.vanity,
      items: [...equipment.vanity, ...equipment.vanityAccessories],
      kind: "slot_social",
      icon: (i: number) => (i < 3 ? VANITY_ICONS[i] : "vacc"),
    },
    {
      label: lang.ui.dye,
      items: [...equipment.dyes, ...equipment.accessoryDyes],
      kind: "slot_dye",
      icon: () => "dye",
    },
  ] as const;
  return (
    <>
      <Room kind="equipment" arg={size} />
      {rows.map((row, q) => (
        <Fragment key={row.kind}>
          <Text x={x} y={top + q * height} size={big ? 15 : 14}>
            {row.label}
          </Text>
          <At
            x={x}
            y={top + q * height + pad + 2}
            className="tr__row"
            style={{ gap }}
          >
            {row.items.map((item, i) => (
              <Fragment key={i}>
                {i === 3 && <span style={{ width: 10 - gap }} />}
                <Slot
                  item={item}
                  box={box}
                  kind={row.kind}
                  empty={row.icon(i)}
                />
              </Fragment>
            ))}
          </At>
        </Fragment>
      ))}
      {equipment.hidden.map(
        (hidden, i) =>
          hidden &&
          equipment.accessories[i] && (
            <Art
              key={i}
              id="eye_off"
              width={16}
              height={12}
              className="tr__ab"
              style={{
                left: x + (3 + i) * (box + gap) + 10 - gap + box - 11,
                top: top + pad - 3,
              }}
            />
          )
      )}
      <At
        x={x}
        y={top + 3 * height + pad + 2}
        className="tr__row"
        style={{ gap }}
      >
        {equipment.misc.map((item, i) => (
          <Slot
            key={i}
            item={item}
            box={box}
            kind="slot_equip"
            empty={MISC_ICONS[i]}
          />
        ))}
      </At>
    </>
  );
}

const hotbarKey = (i: number) => String(i === 9 ? 0 : i + 1);

export function InventoryGrid({ data }: Readonly<CardProps>) {
  const { lang } = useTerraria();
  const box = 42;
  const step = box + 3;
  return (
    <>
      <Room kind="inventory" />
      <Text x={17} y={34} size={20}>
        {lang.ui.inv}
      </Text>
      <At
        x={15}
        y={62}
        className="tr__grid"
        style={{ gridTemplateColumns: `repeat(10, ${box}px)` }}
      >
        {data.slots?.map((item, i) => (
          <Slot
            key={i}
            item={item}
            box={box}
            kind={i < 10 ? "slot_hot" : "slot"}
            hint={i < 10 ? hotbarKey(i) : undefined}
          />
        ))}
      </At>
      {[data.coins, data.ammo].map((column, q) => (
        <At
          key={q}
          x={15 + 10 * step + 5 + q * step}
          y={62}
          className="tr__grid"
        >
          {column?.map((item, i) => (
            <Slot key={i} item={item} box={box} kind="slot" />
          ))}
        </At>
      ))}
    </>
  );
}

const COINS: [number, number, string][] = [
  [74, 1_000_000, "#dcdcc6"],
  [73, 10_000, "#e0c95c"],
  [72, 100, "#b5c0c1"],
  [71, 1, "#f68a60"],
];

const splitCoins = (copper: number) => {
  let left = copper;
  return COINS.map(([id, value, color]) => {
    const count = Math.floor(left / value);
    left %= value;
    return { id, count, color };
  }).filter((coin) => coin.count > 0);
};

export function Coins({ data, size, natural }: Readonly<CardProps>) {
  const { lang, text, num, own } = useTerraria();
  const coins = splitCoins(data.copper ?? 0);
  const one = size === "1x1";
  const width =
    (natural[0] - 28) / (one ? Math.min(2, coins.length) : coins.length || 1);
  if (coins.length === 0) {
    return (
      <>
        <Room kind="vacant" arg={natural.join("_")} />
        <div className="tr__ab tr__t tr__msg">{own("nocoins")}</div>
      </>
    );
  }
  return (
    <>
      <Room kind="savings" arg={size} />
      <Text x={0} y={one ? 12 : 18} size={one ? 18 : 22} center>
        {lang.ui.coins}
      </Text>
      {coins.map((coin, k) => {
        const rect = text.rect[coin.id];
        let y = 54;
        if (one) y = coins.length > 2 ? 40 + Math.floor(k / 2) * 42 : 62;
        return (
          <At
            key={coin.id}
            x={14 + (one ? k % 2 : k) * width}
            y={y}
            width={width}
          >
            <Tip
              title={lang.item[coin.id]?.[0] ?? `#${coin.id}`}
              body={num(coin.count)}
              className="tr__coin"
            >
              {rect && (
                <Sheet
                  id="items"
                  x={rect[0]}
                  y={rect[1]}
                  w={rect[2]}
                  h={rect[3]}
                  scale={one ? 2 : 3}
                />
              )}
              <span
                className={one ? "tr__t" : "tr__t tr__t--big"}
                style={{
                  fontSize: one ? 28 : 40,
                  color: coin.color,
                  minWidth: one ? 40 : 50,
                }}
              >
                {num(coin.count)}
              </span>
            </Tip>
          </At>
        );
      })}
    </>
  );
}

export function Hotbar({ data, size, character }: Readonly<CharacterCard>) {
  const big = size === "3x1";
  const box = big ? 52 : 42;
  const gap = big ? 5 : 3;
  const x = big ? 190 : 112;
  return (
    <>
      <At className="tr__bk tr__night" />
      <Room kind="camp" arg={size} />
      <At x={x} y={30} className="tr__row" style={{ gap }}>
        {data.slots?.map((item, i) => (
          <Slot
            key={i}
            item={item}
            box={box}
            kind="slot_hot"
            hint={hotbarKey(i)}
          />
        ))}
      </At>
      <At x={x + 4} y={big ? 98 : 84} className="tr__line">
        <Vitals character={character} />
      </At>
    </>
  );
}

const CLOUDS = [
  [8, 62, 0, 150],
  [46, 46, 1, 110],
  [70, 74, 0, 190],
];
const STARS = [
  [5, 52],
  [12, 88],
  [19, 60],
  [27, 46],
  [33, 78],
  [41, 56],
  [48, 94],
  [55, 48],
  [62, 72],
  [69, 54],
  [76, 90],
  [83, 62],
  [90, 48],
  [95, 80],
];

const CLOUD_TRACK_PERCENT = 100;
const STAR_STAGGER_MS = 370;

function Sky() {
  return (
    <div className="tr__ab tr__sky">
      <div className="tr__s0" />
      <div className="tr__wg" />
      <div className="tr__sx">
        <Art id="sun" width={114} height={114} />
      </div>
      {CLOUDS.map(([x, y, n, s]) => (
        <i
          key={x}
          className="tr__cl"
          style={
            {
              top: y,
              "--d": `${(-x * s) / CLOUD_TRACK_PERCENT}s`,
              "--s": `${s}s`,
            } as React.CSSProperties
          }
        >
          <Art
            id={`cloud${n}`}
            width={n ? 88 : 128}
            height={0}
            style={{ height: "auto" }}
          />
        </i>
      ))}
      <div className="tr__hl tr__far" />
      <div className="tr__hl tr__near" />
      <div className="tr__tn" />
      <div className="tr__st">
        {STARS.map(([x, y], i) => (
          <i
            key={x}
            style={{
              left: `${x}%`,
              top: y,
              animationDelay: `${-i * STAR_STAGGER_MS}ms`,
            }}
          >
            <Art id={`star${i % 2}`} width={12} height={12} />
          </i>
        ))}
      </div>
      <div className="tr__sx tr__mx">
        <Art id="moon" width={50} height={50} />
      </div>
    </div>
  );
}

export function Playtime({ character, size }: Readonly<CharacterCard>) {
  const { locale } = useTerraria();
  const one = size === "1x1";
  const hours = playHours(locale, character.playtimeSeconds);
  return (
    <>
      <Sky />
      <Room kind="road" day className="tr__rd" />
      <Text
        x={one ? 108 : 210}
        y={one ? 62 : 48}
        width={one ? 158 : 330}
        size={one ? 28 : 44}
        big
      >
        {hours}
      </Text>
      <Text
        x={one ? 108 : 212}
        y={one ? 100 : 102}
        width={one ? 158 : 330}
        size={one ? 18 : 20}
      >
        {character.name}
      </Text>
    </>
  );
}

const WINGS = /wings$|jetpack|hoverboard|booster/i;

const totalDefense = (
  equipment: Equipment,
  rect: Record<string, unknown>,
  defense: Record<string, number>,
  prefixDefense: Record<string, number>
) => {
  const worn = [...equipment.armor, ...equipment.accessories].filter(
    (item): item is Item => item !== null
  );
  if (worn.some((item) => !rect[item.id])) return null;
  return worn.reduce(
    (sum, item) =>
      sum +
      (defense[item.id] ?? 0) +
      (item.prefix ? (prefixDefense[item.prefix] ?? 0) : 0),
    0
  );
};

export function Loadout({
  size,
  natural,
  character,
  equipment,
}: Readonly<CharacterCard & { equipment: Equipment }>) {
  const { lang, text, own } = useTerraria();
  const big = size === "3x2";
  const width = natural[0];
  const column = big ? 290 : 190;
  const box = big ? 52 : 44;
  const right = width - column - 14;
  const wings = equipment.accessories.find(
    (item) => item && WINGS.test(item.name ?? "")
  );
  const accessories = equipment.accessories.filter((item) => item !== wings);
  const small = big ? 44 : 38;
  const per = big ? 5 : 4;
  const rows = [accessories.slice(0, per), accessories.slice(per)];
  const head = box + 40;
  const y1 = 44;
  const y2 = y1 + head + 8;
  const y3 = y2 + head + 8;
  const tall = 2 * head + 8;
  const defense = totalDefense(
    equipment,
    text.rect,
    text.defense,
    text.prefixDefense
  );
  const panel = (x: number, y: number, height: number) => (
    <At x={x} y={y} width={column} height={height} className="tr__pan" />
  );
  const single = (
    item: Item | null | undefined,
    empty: string,
    label: string,
    y: number
  ) => (
    <>
      {panel(14, y, head)}
      <Text x={26} y={y + 8} width={column - 24} size={15}>
        {label}
      </Text>
      <At x={26} y={y + 29}>
        <Slot item={item} box={box} kind="slot_equip" empty={empty} />
      </At>
      <At
        x={14 + box + 20}
        y={y + 29}
        width={column - box - 30}
        height={box}
        className="tr__t tr__named"
        style={{
          fontSize: big ? 18 : 15,
          color: item ? rarityColor(text, item) : undefined,
        }}
      >
        {item ? itemName(lang, item) : "—"}
      </At>
    </>
  );
  return (
    <>
      <Room kind="loadout" arg={size} />
      <Text
        x={column + 25}
        y={big ? 316 : 314}
        width={width - 2 * column - 50}
        size={22}
        center
      >
        {character.name}
      </Text>
      {panel(14, y1, head)}
      <Text x={26} y={y1 + 8} width={column - 24} size={15}>
        {lang.ui.armor}
      </Text>
      <At x={26} y={y1 + 29} className="tr__row" style={{ gap: 4 }}>
        {equipment.armor.map((item, i) => (
          <Slot
            key={i}
            item={item}
            box={box}
            kind="slot_equip"
            empty={ARMOR_ICONS[i]}
          />
        ))}
      </At>
      {single(wings, "acc", own("wings"), y2)}
      {single(equipment.misc[3], "mount", lang.ui.mount, y3)}
      {panel(right, y1, tall)}
      <Text x={right + 12} y={y1 + 8} width={column - 24} size={15}>
        {lang.ui.accs}
      </Text>
      {rows.map((row, q) => (
        <At
          key={q}
          x={right + 12}
          y={y1 + 30 + q * (small + 4)}
          className="tr__row"
          style={{ gap: 4 }}
        >
          {row.map((item, i) => (
            <Slot
              key={i}
              item={item}
              box={small}
              kind="slot_equip"
              empty="acc"
            />
          ))}
        </At>
      ))}
      {defense !== null && (
        <>
          <At
            x={right + 12}
            y={y1 + tall - 46}
            width={column - 24}
            className="tr__dv"
          />
          <At x={right + 12} y={y1 + tall - 36} className="tr__line">
            <Art id="shield" width={24} height={28} />
            <span className="tr__t">
              {defense}
              {lang.ui.def_}
            </span>
          </At>
        </>
      )}
      {panel(right, y3, head)}
      <Text x={right + 12} y={y3 + 8} width={column - 24} size={15}>
        {own("weapon")}
      </Text>
      <At x={right + 12} y={y3 + 29}>
        <Slot item={null} box={box} kind="slot" />
      </At>
      <At
        x={right + box + 20}
        y={y3 + 29}
        height={box}
        className="tr__t tr__named"
        style={{ fontSize: big ? 18 : 15 }}
      >
        —
      </At>
    </>
  );
}

export function GearColumn({
  character,
  equipment,
}: Readonly<CharacterCard & { equipment: Equipment }>) {
  const { lang, text } = useTerraria();
  const count = 3 + equipment.accessories.length;
  const box = Math.min(36, Math.floor((340 - (count - 1) * 2) / count));
  const x = 276 - 3 * (box + 2) - 12;
  const y = (352 - count * (box + 2)) / 2;
  const defense = totalDefense(
    equipment,
    text.rect,
    text.defense,
    text.prefixDefense
  );
  const columns = [
    {
      items: [...equipment.dyes, ...equipment.accessoryDyes],
      kind: "slot_dye",
      icon: () => "dye",
    },
    {
      items: [...equipment.vanity, ...equipment.vanityAccessories],
      kind: "slot_social",
      icon: (i: number) => (i < 3 ? VANITY_ICONS[i] : "vacc"),
    },
    {
      items: [...equipment.armor, ...equipment.accessories],
      kind: "slot_equip",
      icon: (i: number) => (i < 3 ? ARMOR_ICONS[i] : "acc"),
    },
  ] as const;
  return (
    <>
      <Room kind="gear" />
      <Text x={12} y={326} width={x - 24} size={18} center>
        {character.name}
      </Text>
      {defense !== null && (
        <At x={x / 2 - 34} y={106} width={60} height={69}>
          <Tip
            title={lang.ui.defense}
            body={`${defense}${lang.ui.def_}`}
            className="tr__shield"
          >
            <Art id="shield" width={60} height={69} />
            <span className="tr__t">{defense}</span>
          </Tip>
        </At>
      )}
      {columns.map((column, q) =>
        column.items.map((item, i) => (
          <At
            key={`${column.kind}${i}`}
            x={x + q * (box + 2)}
            y={y + i * (box + 2)}
          >
            <Slot
              item={item}
              box={box}
              kind={column.kind}
              empty={column.icon(i)}
            />
            {column.kind === "slot_equip" && i > 2 && (
              <Art
                id={equipment.hidden[i - 3] ? "eye_off" : "eye"}
                width={16}
                height={12}
                className="tr__ab tr__eye"
              />
            )}
          </At>
        ))
      )}
    </>
  );
}
