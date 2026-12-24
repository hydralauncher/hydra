import { count, jitter, orNull, readIds, readTotal } from "./re7-data";
import { fitGrid, packThings, TWO_COLUMN_MIN_PX } from "./re7-layout";
import {
  Backdrop,
  Bar,
  Label,
  Line,
  Prop,
  Scratch,
  Tally,
  TALLY_GROUP,
  TALLY_GROUP_GAP_STEPS,
  Torch,
} from "./re7-parts";
import { re7Widget, type Re7View } from "./re7-widget";

/** In the order they are laid out: long guns first, small things last. */
const WEAPONS: Readonly<Record<string, string>> = {
  Shotgun_M37: "M37 Shotgun",
  Magnum: "44 MAG",
  MachineGun: "P19 Machine Gun",
  GrenadeLauncher: "Grenade Launcher",
  Handgun_M19: "M19 Handgun",
  Shotgun_DB: "M21 Shotgun",
  Handgun_Albert: "Albert-01",
  Burner: "Burner",
  Handgun_G17: "G17 Handgun",
  Handgun_MPM: "MPM Handgun",
  HandAxe: "Axe",
  Handgun_Albert_Reward: "Albert-01R",
  MiaKnife: "Survival Knife",
  Knife: "Knife",
  CircularSaw: "Circular Saw",
  LiquidBomb: "Remote Bomb",
};
const MAX_WEAPON_SCALE = 1.4;
const MAX_WEAPON_TURN_DEG = 4;

const artId = (folder: string, id: string) =>
  `${folder}/${id.replace("File_Title_", "").replaceAll("_", "-").toLowerCase()}`;

const things = (view: Re7View, ids: readonly string[]) =>
  ids.flatMap((id) => {
    const anchor = view.anchors[id];
    return anchor ? [{ id, w: anchor[2], h: anchor[3] }] : [];
  });

export const Re7ArsenalWidget = re7Widget({
  type: "g_re7_arsenal",
  hasProps: true,
  read: (data) => {
    const owned = new Set(readIds(data.ids));
    const weapons = Object.keys(WEAPONS).filter((id) => owned.has(id));
    return weapons.length ? weapons : null;
  },
  summary: (weapons, { t }) =>
    t("widget_re7_arsenal_summary", {
      total: weapons.length,
      weapons: weapons.map((id) => WEAPONS[id]).join(", "),
    }),
  render: (weapons, view) => {
    const { box, isWide } = view;
    const margin = isWide ? 20 : 12;
    const corner = isWide ? { w: 270, h: 170 } : { w: box.w, h: 128 };
    const { spots, scale } = packThings(
      things(
        view,
        weapons.map((id) => artId("weapon", id))
      ),
      { w: box.w - margin * 2, h: box.h - margin * 2, corner },
      isWide ? 14 : 8,
      MAX_WEAPON_SCALE
    );
    return (
      <>
        <Backdrop view={view} id="table/cloth" />
        {spots.map(({ id, x, y }, index) => (
          <Prop
            key={id}
            view={view}
            id={id}
            x={x + margin}
            y={y + margin}
            scale={scale}
            turn={jitter(index + 3) * MAX_WEAPON_TURN_DEG}
          />
        ))}
        <Torch x="50%" y="42%" reach={Math.max(box.w, box.h) * 0.68} fails />
        <div className="re7-corner">
          <Line width={240} size={isWide ? 150 : 96}>
            {String(weapons.length)}
          </Line>
          <Label width={isWide ? 250 : box.w - 48} size={isWide ? 34 : 26}>
            {view.text.t("widget_re7_weapons", { count: weapons.length })}
          </Label>
        </div>
      </>
    );
  },
});

const FILES_TOTAL = 32;
const PAPER = { w: 104, h: 134 };
const MAX_PAPER_SCALE = 1.5;
const MAX_PAPER_TURN_DEG = 7;
const PAPER_DRIFT_ROWS = 0.05;

export const Re7FilesWidget = re7Widget({
  type: "g_re7_files",
  hasProps: true,
  read: (data) => {
    const files = readIds(data.ids);
    return files.length ? files : null;
  },
  summary: (files, { t }) =>
    t("widget_re7_files_summary", {
      total: files.length,
      all: Math.max(files.length, FILES_TOTAL),
    }),
  render: (files, view) => {
    const { box, isWide, text } = view;
    const total = Math.max(files.length, FILES_TOTAL);
    const papers = files
      .map((id) => artId("file", id))
      .filter((id) => view.anchors[id]);
    const area = isWide
      ? { x: 270, y: 12, w: box.w - 290, h: box.h - 24 }
      : { x: 10, y: 130, w: box.w - 20, h: box.h - 140 };
    const { columns, rows, scale } = fitGrid(
      papers.length,
      PAPER,
      area,
      MAX_PAPER_SCALE
    );
    const step = { x: area.w / columns, y: area.h / rows };
    const of = text.t("widget_re7_of", { total });
    const label = text.t("widget_re7_files_found", { count: files.length });
    return (
      <>
        <Backdrop view={view} id="table/wood" />
        {papers.map((id, index) => {
          const row = Math.floor(index / columns);
          const inRow = row === rows - 1 ? papers.length - row * columns : 0;
          const shift = inRow ? ((columns - inRow) * step.x) / 2 : 0;
          return (
            <Prop
              key={id}
              view={view}
              id={id}
              x={area.x + shift + step.x * ((index % columns) + 0.5)}
              y={
                area.y + step.y * (row + 0.5 + jitter(index) * PAPER_DRIFT_ROWS)
              }
              scale={scale}
              turn={jitter(index + 40) * MAX_PAPER_TURN_DEG}
            />
          );
        })}
        <Torch
          x={isWide ? "60%" : "50%"}
          y={isWide ? "50%" : "66%"}
          reach={isWide ? box.w * 0.56 : box.w * 0.85}
          fails
        />
        {isWide ? (
          <div className="re7-side">
            <Scratch
              view={view}
              text={String(files.length)}
              height={170}
              width={210}
            />
            <Label width={220} size={34}>
              {of}
            </Label>
            <Label width={220} size={25} className="re7-dim">
              {label}
            </Label>
          </div>
        ) : (
          <div className="re7-head">
            <Scratch
              view={view}
              text={String(files.length)}
              height={100}
              width={150}
            />
            <div>
              <Label width={box.w - 200} size={32}>
                {of}
              </Label>
              <Label width={box.w - 200} size={24} className="re7-dim">
                {label}
              </Label>
            </div>
          </div>
        )}
      </>
    );
  },
});

const COINS_TOTAL = 18;
const MADHOUSE_COINS_TOTAL = 33;
const COIN = { w: 47, h: 41 };
const COIN_FACES = 3;
const MAX_COIN_SCALE = 1.25;
const COIN_DRIFT_PX = 2.5;

export const Re7CoinsWidget = re7Widget({
  type: "g_re7_coins",
  hasProps: true,
  read: (data) => {
    const coins = count(data.coins);
    return coins
      ? {
          coins,
          total: data.madhouse === true ? MADHOUSE_COINS_TOTAL : COINS_TOTAL,
        }
      : null;
  },
  summary: ({ coins, total }, { t }) =>
    t("widget_re7_coins_summary", { total: coins, all: total }),
  render: ({ coins, total }, view) => {
    const { box, isWide } = view;
    const area = isWide
      ? { x: 222, y: 182, w: box.w - 240, h: box.h - 196 }
      : { x: 14, y: 182, w: box.w - 28, h: box.h - 194 };
    const { columns, scale } = fitGrid(total, COIN, area, MAX_COIN_SCALE);
    const cage = isWide
      ? { x: 116, y: box.h / 2 - 6, scale: 1.08 }
      : { x: 68, y: 92, scale: 0.6 };
    const right = isWide ? 206 : 132;
    const head = box.w - right - 14;
    const step = { x: area.w / columns, y: COIN.h * scale };
    return (
      <>
        <Backdrop view={view} id="table/tabletop" />
        {Array.from({ length: total }, (_, index) => {
          const x = area.x + step.x * ((index % columns) + 0.5);
          const y = area.y + step.y * (Math.floor(index / columns) + 0.5);
          return index < coins ? (
            <Prop
              key={index}
              view={view}
              id={`item/coin${index % COIN_FACES}`}
              x={x + jitter(index) * COIN_DRIFT_PX}
              y={y + jitter(index + 60) * COIN_DRIFT_PX}
              scale={scale}
            />
          ) : (
            <span
              key={index}
              className="re7-coin-gap"
              style={{ left: x, top: y, scale }}
            />
          );
        })}
        <Prop view={view} id="item/cage" {...cage} />
        <Torch
          x={isWide ? "52%" : "50%"}
          y="52%"
          reach={Math.max(box.w, box.h) * 0.8}
        />
        <div className="re7-coins__head" style={{ left: right, width: head }}>
          <Scratch
            view={view}
            text={`${coins}/${total}`}
            height={isWide ? 112 : 88}
            width={head}
          />
          <Label width={head} size={27}>
            {view.text.t("widget_re7_antique_coins")}
          </Label>
        </div>
      </>
    );
  },
});

const ROUNDS = [
  { key: "machineGun", art: "item/box-machine" },
  { key: "handgun", art: "item/box-handgun" },
  { key: "shotgun", art: "item/box-shotgun" },
  { key: "magnum", art: "item/box-magnum" },
] as const;

/** Height of the tallest ammo box, and how much of its row it fills. */
const AMMO_BOX_PX = 122;
const AMMO_BOX_FILL = 0.9;

export const Re7AmmoWidget = re7Widget({
  type: "g_re7_ammo",
  hasProps: true,
  read: (data) => {
    const kinds = ROUNDS.map((kind) => ({
      ...kind,
      rounds: count(data[kind.key]),
    }))
      .filter((kind) => kind.rounds > 0)
      .sort((a, b) => b.rounds - a.rounds);
    return kinds.length
      ? { kinds, total: kinds.reduce((sum, { rounds }) => sum + rounds, 0) }
      : null;
  },
  summary: ({ kinds, total }, { t, number }) =>
    t("widget_re7_ammo_summary", {
      total: number(total),
      kinds: kinds
        .map(({ key, rounds }) => {
          const name = t(`widget_re7_rounds_${key}`);
          return `${name} ${number(rounds)}`;
        })
        .join(", "),
    }),
  render: ({ kinds, total }, view) => {
    const { box, text } = view;
    const isBeside = box.w >= TWO_COLUMN_MIN_PX;
    const area = isBeside
      ? { x: 372, y: 0, w: box.w - 372, h: box.h }
      : { x: 0, y: 122, w: box.w, h: box.h - 128 };
    const row = Math.min(area.h / kinds.length, isBeside ? 118 : 78);
    const top = area.y + (area.h - row * kinds.length) / 2;
    const boxWidth = isBeside ? 118 : 74;
    const head = isBeside ? 290 : box.w - 40;
    const lines = [
      text.t("widget_re7_rounds_1", { count: total }),
      text.t("widget_re7_rounds_2", { count: total }),
    ];
    return (
      <>
        <Backdrop view={view} id="table/metal" />
        {kinds.map(({ key, art }, index) => (
          <Prop
            key={key}
            view={view}
            id={art}
            x={area.x + boxWidth / 2 + (isBeside ? 0 : 6)}
            y={top + row * (index + 0.5)}
            scale={(row * AMMO_BOX_FILL) / AMMO_BOX_PX}
          />
        ))}
        <Torch
          x={isBeside ? "46%" : "14%"}
          y={isBeside ? "50%" : "66%"}
          reach={box.w * (isBeside ? 0.6 : 0.95)}
        />
        <div className={isBeside ? "re7-side" : "re7-head"}>
          <Scratch
            view={view}
            text={String(total)}
            height={isBeside ? 150 : 88}
            width={isBeside ? head : box.w * 0.44}
          />
          <div>
            {lines.map((line) => (
              <Label
                key={line}
                width={isBeside ? head : box.w * 0.42}
                size={isBeside ? 34 : 26}
              >
                {line}
              </Label>
            ))}
          </div>
        </div>
        {kinds.map(({ key, rounds }, index) => (
          <div
            key={key}
            className="re7-ammo__row"
            style={{
              left: area.x + boxWidth + 12,
              right: isBeside ? 30 : 16,
              top: top + row * index,
              height: row,
            }}
          >
            <div>
              <Line width={area.w * 0.5} size={isBeside ? 21 : 18}>
                {text.t(`widget_re7_rounds_${key}`)}
              </Line>
              <Bar
                share={rounds / kinds[0].rounds}
                isTop={index === 0}
                index={index}
              />
            </div>
            <Line
              width={isBeside ? 92 : 76}
              size={isBeside ? 30 : 24}
              className="re7-ammo__rounds"
            >
              {text.number(rounds)}
            </Line>
          </div>
        ))}
      </>
    );
  },
});

const BLADE_PX = 420;
const TALLY_STEP = 19;
const MIN_TALLY = 5;

export const Re7KnifeWidget = re7Widget({
  type: "g_re7_knife",
  hasProps: true,
  read: readTotal,
  summary: (kills, { t, number }) =>
    t("widget_re7_knife_summary", { total: number(kills) }),
  render: (kills, view) => {
    const { box, isWide, text } = view;
    const figure = Math.min(box.w * 0.4, 58 * String(kills).length + 20);
    const blade = Math.min(BLADE_PX, box.w - figure - 60);
    const label = text.t("widget_re7_knife_kills", { count: kills });
    const scale = blade / (view.anchors["item/blade"]?.[2] ?? BLADE_PX);
    const tallyLeft = 40 + figure;
    const groups =
      kills + Math.floor((kills - 1) / TALLY_GROUP) * TALLY_GROUP_GAP_STEPS;
    const hasTally =
      kills >= MIN_TALLY &&
      groups * TALLY_STEP < box.w - tallyLeft - blade - 40 &&
      isWide;
    return (
      <>
        <Backdrop view={view} id="table/blood" at="70% 50%" />
        <Prop
          view={view}
          id="item/blade"
          x={box.w - blade / 2 - 24}
          y={box.h * 0.5}
          scale={scale}
        />
        <Torch x="66%" y="45%" reach={box.w * 0.62} />
        <div className="re7-strip">
          <Scratch
            view={view}
            text={String(kills)}
            height={104}
            width={figure}
            tone="blood"
          />
          <Label width={isWide ? 260 : box.w * 0.5} size={25}>
            {label}
          </Label>
        </div>
        {hasTally && (
          <div className="re7-knife__tally" style={{ left: tallyLeft }}>
            <Tally
              view={view}
              count={kills}
              height={66}
              step={TALLY_STEP}
              tone="blood"
            />
          </div>
        )}
      </>
    );
  },
});

const MAX_STEROIDS = 4;
const MAX_STEROID_TURN_DEG = 5;
const HEALTH_EDGES = 28 + 24 + 16;

export const Re7HealthWidget = re7Widget({
  type: "g_re7_health",
  hasProps: true,
  read: (data) => {
    const health = Math.round(count(data.health));
    const steroids = count(data.steroidLevel);
    return orNull(health) && steroids ? { health, steroids } : null;
  },
  summary: ({ health, steroids }, { t, number }) =>
    t("widget_re7_health_summary", { health: number(health), count: steroids }),
  render: ({ health, steroids }, view) => {
    const { box, isWide, text } = view;
    const shown = Math.min(steroids, MAX_STEROIDS);
    const scale = (isWide ? 1 : 0.8) * (shown > 2 ? 0.8 : 1);
    const figure = box.w * 0.48;
    const label = box.w - figure - HEALTH_EDGES;
    const spread = { x: isWide ? 70 : 44, y: shown > 2 ? 44 : 70 };
    return (
      <>
        <Backdrop view={view} id="table/mold" />
        {Array.from({ length: shown }, (_, index) => (
          <Prop
            key={index}
            view={view}
            id="item/steroid"
            x={box.w * 0.5 + (index - (shown - 1) / 2) * spread.x}
            y={box.h - 108 + (index - (shown - 1) / 2) * spread.y}
            scale={scale}
            turn={jitter(index + 7) * MAX_STEROID_TURN_DEG}
          />
        ))}
        <Torch x="55%" y="68%" reach={Math.max(box.w, box.h) * 0.72} />
        <div className="re7-health__head">
          <Scratch
            view={view}
            text={String(health)}
            height={isWide ? 130 : 104}
            width={figure}
          />
          <div>
            <Label width={label} size={36}>
              {text.t("widget_re7_health")}
            </Label>
            <Line width={label} size={23} className="re7-dim">
              {text.t("widget_re7_steroids", { count: steroids })}
            </Line>
          </div>
        </div>
      </>
    );
  },
});
