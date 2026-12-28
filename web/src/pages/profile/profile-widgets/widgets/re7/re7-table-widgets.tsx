import { count, jitter, readIds, readTotal } from "./re7-data";
import { fitGrid, packThings, textEm } from "./re7-layout";
import {
  Backdrop,
  FootShade,
  Label,
  LeftShade,
  NARROW_NUMBER,
  narrowLayout,
  Prop,
  Scratch,
  Shade,
  Torch,
  Words,
} from "./re7-parts";
import { re7Widget, type Re7Layout, type Re7View } from "./re7-widget";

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
const TABLE_MARGIN = 16;
/** Too narrow for the whole label on one line. */
const LABEL_EMS = 7.6;
const NAME = { w: 240, size: 20, h: 26 };

const artId = (folder: string, id: string) =>
  `${folder}/${id.replace("File_Title_", "").replaceAll("_", "-").toLowerCase()}`;

/** A weapon that lights up and says its name under the pointer. */
function Weapon({
  view,
  id,
  x,
  y,
  scale,
}: Readonly<{
  view: Re7View;
  id: string;
  x: number;
  y: number;
  scale: number;
}>) {
  const art = artId("weapon", id);
  const [, , width, height] = view.anchors[art];
  const size = { w: width * scale, h: height * scale };
  const left = x - size.w / 2;
  const top = y - size.h / 2;
  const nameLeft = Math.min(Math.max(x - NAME.w / 2, 0), view.box.w - NAME.w);
  const nameTop = Math.min(top + size.h - 4, view.box.h - NAME.h);
  return (
    <span
      className="re7-weapon"
      style={{ left, top, width: size.w, height: size.h }}
    >
      <Prop view={view} id={art} x={size.w / 2} y={size.h / 2} scale={scale} />
      <Words
        x={nameLeft - left}
        y={nameTop - top}
        w={NAME.w}
        size={NAME.size}
        spacing={0.02}
        align="center"
        className="re7-weapon__name"
      >
        {WEAPONS[id]}
      </Words>
    </span>
  );
}

const arsenalLayout = (
  size: { w: number; h: number },
  corner: { w: number; h: number },
  number: number,
  label: number,
  gap: number
): Re7Layout<string[]> => ({
  ...size,
  text: label,
  isFluid: true,
  render: (weapons, view) => {
    const { box } = view;
    const things = weapons.flatMap((id) => {
      const anchor = view.anchors[artId("weapon", id)];
      return anchor ? [{ id, w: anchor[2], h: anchor[3] }] : [];
    });
    const { spots, scale } = packThings(
      things,
      { w: box.w - TABLE_MARGIN * 2, h: box.h - TABLE_MARGIN * 2, corner },
      gap,
      MAX_WEAPON_SCALE
    );
    const labelTop = box.h - label * 2.6 - 14;
    return (
      <>
        <Backdrop view={view} id="table/cloth" />
        {spots.map(({ id, x, y }) => (
          <Weapon
            key={id}
            view={view}
            id={id}
            x={x + TABLE_MARGIN}
            y={y + TABLE_MARGIN}
            scale={scale}
          />
        ))}
        <Torch x={50} y={42} reach={Math.max(box.w, box.h) * 0.68} isHeld />
        <Words
          x={24}
          y={labelTop - number + 2}
          w={number * 1.3}
          h={number * 0.9}
          size={number}
        >
          {String(weapons.length)}
        </Words>
        <Label
          x={26}
          y={labelTop}
          w={label * LABEL_EMS}
          size={label}
          lines={2}
          spacing={0.12}
        >
          {view.text.t("widget_re7_weapons", { count: weapons.length })}
        </Label>
      </>
    );
  },
});

export const Re7ArsenalWidget = re7Widget<string[]>({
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
  layouts: [
    arsenalLayout({ w: 860, h: 536 }, { w: 270, h: 170 }, 150, 34, 12),
    arsenalLayout({ w: 1152, h: 352 }, { w: 300, h: 200 }, 108, 30, 12),
    arsenalLayout({ w: 568, h: 352 }, { w: 190, h: 140 }, 84, 24, 8),
    arsenalLayout({ w: 320, h: 350 }, { w: 190, h: 130 }, 76, 22, 8),
  ],
});

const FILES_TOTAL = 32;
const PAPER = { w: 104, h: 134 };
const MAX_PAPER_SCALE = 1.5;
const MAX_PAPER_TURN_DEG = 7;
const PAPER_DRIFT_PX = 4;

function Papers({
  view,
  files,
  area,
}: Readonly<{
  view: Re7View;
  files: readonly string[];
  area: { x: number; y: number; w: number; h: number };
}>) {
  const papers = files
    .map((id) => artId("file", id))
    .filter((id) => view.anchors[id]);
  const { columns, rows, scale } = fitGrid(
    papers.length,
    PAPER,
    area,
    MAX_PAPER_SCALE
  );
  const step = { x: area.w / columns, y: area.h / rows };
  return papers.map((id, index) => {
    const row = Math.floor(index / columns);
    const inRow = Math.min(columns, papers.length - row * columns);
    const shift = ((columns - inRow) * step.x) / 2;
    return (
      <Prop
        key={id}
        view={view}
        id={id}
        x={area.x + shift + step.x * ((index % columns) + 0.5)}
        y={area.y + step.y * (row + 0.5) + jitter(index) * PAPER_DRIFT_PX}
        scale={scale}
        turn={jitter(index + 40) * MAX_PAPER_TURN_DEG}
      />
    );
  });
}

const filesOf = (files: readonly string[], { text }: Re7View) =>
  text.t("widget_re7_of", { total: Math.max(files.length, FILES_TOTAL) });
const filesLabel = (files: readonly string[], { text }: Re7View) =>
  text.t("widget_re7_files", { count: files.length });

const filesLayout = (
  size: { w: number; h: number },
  left: number,
  number: number,
  label: number
): Re7Layout<string[]> => ({
  ...size,
  text: label * 0.8,
  isFluid: true,
  render: (files, view) => {
    const { box } = view;
    const x = size.w * 0.035;
    const top = box.h * 0.14;
    const of = top + number + 18;
    const width = left - x - 6;
    return (
      <>
        <Backdrop view={view} id="table/wood" />
        <Papers
          view={view}
          files={files}
          area={{ x: left, y: 10, w: box.w - left - 14, h: box.h - 20 }}
        />
        <Torch x={60} y={50} reach={box.w * 0.56} isHeld />
        <Shade
          from="left"
          stops={[
            [left * 0.6, 0.92],
            [left * 1.05, 0.6],
            [left * 1.75, 0],
          ]}
        />
        <Scratch
          view={view}
          text={String(files.length)}
          x={x}
          y={top}
          w={width}
          height={number}
        />
        <Label x={x} y={of} w={width} size={label} spacing={0.12}>
          {filesOf(files, view)}
        </Label>
        <Label
          x={x}
          y={of + label * 1.4}
          w={width}
          size={label * 0.8}
          lines={2}
          spacing={0.05}
        >
          {filesLabel(files, view)}
        </Label>
      </>
    );
  },
});

export const Re7FilesWidget = re7Widget<string[]>({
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
  layouts: [
    filesLayout({ w: 1152, h: 352 }, 262, 152, 32),
    filesLayout({ w: 568, h: 352 }, 196, 118, 27),
    {
      w: 320,
      h: 300,
      text: 19,
      isFluid: true,
      render: (files, view) => (
        <>
          <Backdrop view={view} id="table/wood" />
          <Papers
            view={view}
            files={files}
            area={{ x: 10, y: 118, w: view.box.w - 20, h: view.box.h - 128 }}
          />
          <Torch x={50} y={66} reach={view.box.w * 0.85} isHeld />
          <TopDark />
          <Scratch
            view={view}
            text={String(files.length)}
            x={16}
            y={14}
            w={110}
            height={86}
          />
          <Label x={136} y={16} w={view.box.w - 148} size={26} spacing={0.08}>
            {filesOf(files, view)}
          </Label>
          <Label
            x={136}
            y={50}
            w={view.box.w - 148}
            size={19}
            lines={2}
            spacing={0.04}
          >
            {filesLabel(files, view)}
          </Label>
        </>
      ),
    },
  ],
});

const TopDark = () => (
  <Shade
    from="top"
    stops={[
      [80, 0.86],
      [150, 0],
    ]}
  />
);

const COINS_TOTAL = 18;
const MADHOUSE_COINS_TOTAL = 33;
const COIN = { w: 47, h: 41 };
const COIN_FACES = 3;
const MAX_COIN_SCALE = 1.25;
const COIN_DRIFT_PX = 2.5;
const COIN_AREA = { x: 222, y: 182, w: 328, h: 156 };

interface Coins {
  coins: number;
  total: number;
}

function CoinRows({ view, coins, total }: Readonly<Coins & { view: Re7View }>) {
  const { columns, scale } = fitGrid(total, COIN, COIN_AREA, MAX_COIN_SCALE);
  const step = { x: COIN_AREA.w / columns, y: COIN.h * scale };
  return Array.from({ length: total }, (_, index) => {
    const x = COIN_AREA.x + step.x * ((index % columns) + 0.5);
    const y = COIN_AREA.y + step.y * (Math.floor(index / columns) + 0.5);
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
  });
}

const coinsOf = ({ total }: Coins, { text }: Re7View) =>
  text.t("widget_re7_of", { total });
const coinsLabel = ({ coins }: Coins, { text }: Re7View) =>
  text.t("widget_re7_coins", { count: coins });

export const Re7CoinsWidget = re7Widget<Coins>({
  type: "g_re7_coins",
  hasProps: true,
  read: (data) => {
    const coins = count(data.coins);
    const isMadhouse = data.madhouse === true || coins > COINS_TOTAL;
    const total = isMadhouse ? MADHOUSE_COINS_TOTAL : COINS_TOTAL;
    return coins ? { coins, total } : null;
  },
  summary: ({ coins, total }, { t }) =>
    t("widget_re7_coins_summary", { total: coins, all: total }),
  layouts: [
    {
      w: 568,
      h: 352,
      text: 23,
      render: (value, view) => (
        <>
          <Backdrop view={view} id="table/tabletop" />
          <CoinRows view={view} {...value} />
          <Prop view={view} id="item/cage" x={116} y={170} scale={1.08} />
          <Torch x={52} y={52} reach={454} />
          <Words x={236} y={14} w={140} size={116} h={116}>
            {String(value.coins)}
          </Words>
          <Label
            x={254 + textEm(String(value.coins)) * 116}
            y={64}
            w={170}
            size={42}
            spacing={0.12}
          >
            {coinsOf(value, view)}
          </Label>
          <Label
            x={206}
            y={142}
            w={350}
            size={23}
            spacing={0.05}
            align="center"
          >
            {coinsLabel(value, view)}
          </Label>
        </>
      ),
    },
    {
      w: 276,
      h: 168,
      text: 18,
      render: (value, view) => (
        <>
          <Backdrop view={view} id="table/tabletop" />
          <Prop view={view} id="item/cage" x={62} y={86} scale={0.66} />
          <Shade
            from="left"
            stops={[
              [90, 0],
              [150, 0.9],
            ]}
          />
          <Words x={130} y={24} w={78} size={68} h={74}>
            {String(value.coins)}
          </Words>
          <Label
            x={134 + textEm(String(value.coins)) * 68}
            y={54}
            w={60}
            size={21}
          >
            {coinsOf(value, view)}
          </Label>
          <Label x={130} y={112} w={142} size={18} lines={2} spacing={0.03}>
            {coinsLabel(value, view)}
          </Label>
        </>
      ),
    },
    narrowLayout(
      (view) => (
        <>
          <Backdrop view={view} id="table/tabletop" />
          <Prop view={view} id="item/cage" x={90} y={84} scale={0.7} />
        </>
      ),
      ({ coins, total }) => (
        <Words x={10} y={16} w={160} h={78} size={64} align="center">
          {`${coins}/${total}`}
        </Words>
      ),
      coinsLabel
    ),
  ],
});

const BLADE_PX = 420;

const Blade = ({
  view,
  width,
  ...place
}: Readonly<{
  view: Re7View;
  x: number;
  y: number;
  width: number;
  turn?: number;
}>) => (
  <Prop
    view={view}
    id="item/blade"
    scale={width / (view.anchors["item/blade"]?.[2] ?? BLADE_PX)}
    {...place}
  />
);

const knifeLabel = (kills: number, { text }: Re7View) =>
  text.t("widget_re7_knife", { count: kills });

export const Re7KnifeWidget = re7Widget<number>({
  type: "g_re7_knife",
  hasProps: true,
  read: readTotal,
  summary: (kills, { t, number }) =>
    t("widget_re7_knife_summary", { total: number(kills) }),
  layouts: [
    {
      w: 860,
      h: 168,
      text: 22,
      render: (kills, view) => (
        <>
          <Backdrop view={view} id="table/blood" at={[0.7, 0.5]} />
          <Blade view={view} x={626} y={84} width={BLADE_PX} />
          <Torch x={66} y={45} reach={533} />
          <LeftShade view={view} />
          <Scratch
            view={view}
            text={String(kills)}
            x={30}
            y={14}
            w={320}
            height={100}
            tone="blood"
          />
          <Label x={30} y={124} w={390} size={22} spacing={0.03}>
            {knifeLabel(kills, view)}
          </Label>
        </>
      ),
    },
    {
      w: 568,
      h: 168,
      text: 20,
      render: (kills, view) => (
        <>
          <Backdrop view={view} id="table/blood" at={[0.8, 0.5]} />
          <Blade view={view} x={388} y={80} width={330} turn={-4} />
          <Torch x={66} y={45} reach={360} />
          <LeftShade view={view} />
          <Scratch
            view={view}
            text={String(kills)}
            x={28}
            y={12}
            w={220}
            height={92}
            tone="blood"
          />
          <Label x={28} y={110} w={250} size={20} lines={2} spacing={0.04}>
            {knifeLabel(kills, view)}
          </Label>
        </>
      ),
    },
    {
      w: 276,
      h: 168,
      text: 19,
      render: (kills, view) => (
        <>
          <Backdrop view={view} id="table/blood" at={[0.6, 0.5]} />
          <Blade view={view} x={176} y={84} width={220} turn={-32} />
          <span className="re7-full re7-knife__dark" />
          <FootShade height={96} />
          <Scratch
            view={view}
            text={String(kills)}
            x={20}
            y={10}
            w={170}
            height={86}
            tone="blood"
          />
          <Label x={20} y={108} w={240} size={19} lines={2} spacing={0.03}>
            {knifeLabel(kills, view)}
          </Label>
        </>
      ),
    },
    narrowLayout(
      (view) => (
        <>
          <Backdrop view={view} id="table/blood" at={[0.6, 0.5]} />
          <Blade view={view} x={96} y={76} width={190} turn={-32} />
        </>
      ),
      (kills, view) => (
        <Scratch
          view={view}
          text={String(kills)}
          tone="blood"
          {...NARROW_NUMBER}
        />
      ),
      knifeLabel
    ),
  ],
});
