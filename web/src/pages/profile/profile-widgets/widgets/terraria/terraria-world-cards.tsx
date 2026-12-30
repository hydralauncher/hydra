import type { CSSProperties } from "react";
import {
  Art,
  At,
  Npc,
  NPC_FRAMES,
  Room,
  Sheet,
  Text,
  Tip,
  useTerraria,
} from "./terraria-parts";
import { BANNER_WALLS, VEINS } from "./terraria-room";
import type { CardProps } from "./terraria-character-cards";
import type { Banner, TerrariaData, World } from "./terraria-types";

type WorldCard = CardProps & { world: World };

const TROPHY_LAYOUT: Record<
  string,
  {
    scale: number;
    bays: [number, number][];
    rows: number[];
    counts: number[][];
    title: number;
    font: number;
  }
> = {
  "4x2": {
    scale: 2,
    bays: [
      [32, 384],
      [416, 736],
      [768, 1120],
    ],
    rows: [88, 204],
    counts: [
      [3, 3, 3],
      [3, 2, 3],
    ],
    title: 8,
    font: 26,
  },
  "2x2": {
    scale: 1.5,
    bays: [
      [20, 260],
      [308, 548],
    ],
    rows: [56, 146, 236],
    counts: [
      [3, 3],
      [3, 3],
      [3, 2],
    ],
    title: 24,
    font: 21,
  },
  "2x1": {
    scale: 1,
    bays: [
      [12, 188],
      [204, 364],
      [380, 556],
    ],
    rows: [42, 97],
    counts: [
      [3, 3, 3],
      [3, 2, 3],
    ],
    title: 20,
    font: 16,
  },
};

const BRAIN = 2;
const EATER_FRAME = 17;
const EMBERS = 10;
const EMBER_STAGGER_MS = 730;

export function Bosses({ data, size, world }: Readonly<WorldCard>) {
  const { lang, own } = useTerraria();
  const beaten = data.bosses ?? [];
  const corrupt = world.evil === "corruption";
  const { scale, bays, rows, counts, title, font } = TROPHY_LAYOUT[size];
  const side = 48 * scale;
  let boss = 0;
  return (
    <>
      <Room kind="bosses" arg={size} />
      {counts.map((line, y) =>
        line.map((count, q) => {
          const [from, to] = bays[q];
          const gap = (to - from) / count;
          return Array.from({ length: count }, (_, k) => {
            const i = boss++;
            const down = beaten[i];
            return (
              <At
                key={i}
                x={from + gap * k + (gap - side) / 2}
                y={rows[y]}
                className="tr__wl"
              >
                <Tip
                  title={i === BRAIN && corrupt ? lang.eater : lang.boss[i]}
                  body={own(down ? "yes" : "no")}
                >
                  <Sheet
                    id="trophies"
                    x={(i === BRAIN && corrupt ? EATER_FRAME : i) * 48}
                    y={0}
                    w={48}
                    h={48}
                    scale={scale}
                    className={down ? "tr__won" : "tr__lost"}
                  />
                </Tip>
              </At>
            );
          });
        })
      )}
      <Text x={0} y={title} size={font} center big={size === "4x2"}>
        {own("bosses")}: {beaten.filter(Boolean).length} / 17
      </Text>
    </>
  );
}

const bannerName = (
  banner: Banner,
  names: Record<string, string>,
  banners: Record<string, [number, string]>
) => {
  const known = banner.name ? banners[banner.name] : undefined;
  if (known) return names[known[1]] ?? banner.name ?? "";
  return banner.name?.replace(/ Banner$/, "") ?? `#${banner.banner}`;
};

function BannerArt({ banner }: Readonly<{ banner: Banner }>) {
  const { text } = useTerraria();
  const known = banner.name ? text.banners[banner.name] : undefined;
  if (!known) return <span className="tr__banner-blank">?</span>;
  return (
    <Sheet
      id="banners"
      x={known[0] * 16}
      y={0}
      w={16}
      h={48}
      scale={1.5}
      sheet={[16 * text.bannerCount, 48]}
    />
  );
}

export function Banners({ data, size, world }: Readonly<WorldCard>) {
  const { lang, text, own, num } = useTerraria();
  const { ox, bm } = BANNER_WALLS[size];
  const columns: number[] = [];
  for (let q = 0; q < bm.length - 1; q++) {
    const from = bm[q] + 1;
    const wide = bm[q + 1] - from;
    const count = Math.floor(wide / 2);
    for (let k = 0; k < count; k++) {
      columns.push(from + (wide - count * 2) / 2 + k * 2 + 0.5);
    }
  }
  const banners = (data.banners ?? []).slice(0, columns.length * 3);
  const per = Math.min(
    columns.length,
    Math.max(Math.ceil(banners.length / 3), Math.min(banners.length, 5))
  );
  const skip = (columns.length - per) >> 1;
  return (
    <>
      <Room kind="banners" arg={size} />
      <Text x={0} y={8} size={18} center>
        {own("kills")}: {num(world.kills)}
      </Text>
      {banners.map((banner, i) => {
        const x = ox + columns[skip + (i % per)] * 24;
        const y = -8 + (2 + Math.floor(i / per) * 4) * 24 + 12;
        return (
          <div key={banner.banner}>
            <At x={x - 12} y={y} width={48} height={86} className="tr__wl">
              <Tip
                title={bannerName(banner, lang.npc, text.banners)}
                body={`${own("kills")}: ${num(banner.kills)}`}
                className="tr__bn-host"
              >
                <span className="tr__bn" style={{ "--i": i } as CSSProperties}>
                  <BannerArt banner={banner} />
                </span>
              </Tip>
            </At>
            <Text x={x - 14} y={y + 70} size={13} center style={{ width: 52 }}>
              {num(banner.kills)}
            </Text>
          </div>
        );
      })}
    </>
  );
}

const PLANTS = [2, 0, 6, 1, 4, 3, 7, 5];
const TOMBSTONE_ITEM = 321;
const SHOWN_STONES = 8;

const Night = () => <At className="tr__bk tr__night" />;

export function Graveyard({ data, size, natural }: Readonly<WorldCard>) {
  const { lang, num, own } = useTerraria();
  const count = data.tombstones ?? 0;
  if (count === 0) {
    return (
      <>
        <Room kind="vacant" arg={natural.join("_")} />
        <div className="tr__ab tr__t tr__msg">{own("notomb")}</div>
      </>
    );
  }
  const big = size === "4x2";
  const ground = big ? 288 : 304;
  const scale = big ? 2 : 3;
  const stones = big ? Math.min(count, SHOWN_STONES) : 1;
  const span = (natural[0] - 92) / stones;
  const title = `${lang.item[TOMBSTONE_ITEM]?.[0] ?? own("tombstones")} × ${num(count)}`;
  const stone = (i: number, zoom: number) => (
    <Sheet
      id="tombs"
      x={((i * 2 + (i % 3)) % 5) * 32}
      y={0}
      w={32}
      h={32}
      scale={zoom}
    />
  );
  return (
    <>
      <Night />
      <Art
        id="moon"
        width={75}
        height={75}
        className="tr__ab tr__moon"
        style={{ left: big ? 590 : 246, top: big ? 10 : 6 }}
      />
      <Room kind="graveyard" arg={size} />
      {PLANTS.map((p, i) => (
        <Sheet
          key={p}
          id="plants"
          x={p * 16}
          y={0}
          w={16}
          h={20}
          scale={scale}
          style={{
            position: "absolute",
            top: ground - 19 * scale,
            left: (i * (big ? 137 : 71) + 20) % natural[0],
            zIndex: 1,
          }}
        />
      ))}
      <Text x={big ? 36 : 70} y={big ? 30 : 60} size={big ? 26 : 18}>
        {title}
      </Text>
      {Array.from({ length: stones }, (_, i) => (
        <At
          key={i}
          x={big ? 46 + i * span + (span - 64) / 2 : 236}
          y={ground - 30 * scale}
          className="tr__wl"
        >
          {stone(i, scale)}
        </At>
      ))}
    </>
  );
}

const worldIcon = (world: World) =>
  `icon_${world.hardmode ? "hallow" : ""}${
    world.evil === "crimson" ? "crimson" : "corruption"
  }${world.forTheWorthy ? "_ftw" : ""}`;

const MODE_COLORS: Record<string, string> = {
  expert: "#ffb347",
  master: "#ff7a6b",
  journey: "#ff9ad5",
};

const created = (locale: string, ms: number) =>
  new Date(ms).toLocaleDateString(locale, {
    year: "numeric",
    month: "short",
    day: "numeric",
  });

export function WorldRow({ size, natural, world }: Readonly<WorldCard>) {
  const { lang, own, locale } = useTerraria();
  const percent = world.explored;
  const explored =
    percent === undefined
      ? ""
      : own("explored", {
          percent: percent.toLocaleString(locale, {
            maximumFractionDigits: percent < 10 ? 1 : 0,
          }),
        });
  const mode = lang.ui[world.mode] ?? world.mode;
  const hard = world.hardmode ? own("hardmode") : null;
  const sizeName = lang.ui[world.size] ?? world.size;
  const icon = worldIcon(world);
  const bar = (x: number, y: number, width: number) =>
    percent !== undefined && (
      <At x={x} y={y} width={width} height={12} className="tr__bar">
        <div style={{ width: `${Math.max(3, percent)}%` }} />
      </At>
    );
  if (size === "1x1") {
    return (
      <>
        <At x={14} y={40}>
          <Art id={icon} width={60} height={58} />
        </At>
        <Text x={86} y={44} width={176} size={22}>
          {world.name}
        </Text>
        <Text x={86} y={72} width={176} size={16}>
          {sizeName} · {hard ?? mode}
        </Text>
        <Text x={16} y={110} width={244} size={16}>
          {explored}
        </Text>
        {bar(16, 136, 244)}
      </>
    );
  }
  const x = 112;
  const rest = natural[0] - x - 20;
  const cells = [mode, hard, sizeName].filter((cell): cell is string =>
    Boolean(cell)
  );
  if (size === "3x1" && world.createdAtMs) {
    cells.push(
      (lang.ui.made ?? "{0}").replace("{0}", created(locale, world.createdAtMs))
    );
  }
  const weights = cells.map((cell) => Math.max(4, [...cell].length));
  const total = weights.reduce((sum, weight) => sum + weight, 0);
  const available = rest - 8 * (cells.length - 1);
  const widths = weights.map(
    (weight) => available * ((weight / total) * 0.6 + 0.4 / cells.length)
  );
  return (
    <>
      <At x={18} y={46}>
        <Art id={icon} width={78} height={76} />
      </At>
      <Text x={x} y={20} width={rest} size={28} big>
        {world.name}
      </Text>
      <At x={x} y={60} width={rest} className="tr__dv" />
      {cells.map((cell, i) => {
        const left = x + widths.slice(0, i).reduce((sum, w) => sum + w + 8, 0);
        return (
          <At
            key={cell}
            x={left}
            y={74}
            width={widths[i]}
            className="tr__strip tr__strip--tight"
          >
            <Text
              size={18}
              width={widths[i] - 12}
              center
              style={{
                position: "static",
                width: "100%",
                color: i === 0 ? MODE_COLORS[world.mode] : undefined,
              }}
            >
              {cell}
            </Text>
          </At>
        );
      })}
      <Text x={x} y={114} width={rest} size={16}>
        {explored}
      </Text>
      {bar(x, 138, rest)}
    </>
  );
}

const dryadReport = (
  lines: Record<string, string>,
  name: string,
  { hallow: h, corruption: c, crimson: k }: NonNullable<TerrariaData["dryad"]>
) => {
  const fill = (key: string, ...values: number[]) =>
    [name, ...values].reduce<string>(
      (line, value, i) => line.replace(`{${i}}`, String(value)),
      lines[key] ?? ""
    );
  if (!h && !c && !k) return fill("WorldStatusPure");
  let status = fill("WorldStatusHallow", h);
  if (h && c && k) status = fill("WorldStatusAll", h, c, k);
  else if (h && c) status = fill("WorldStatusHallowCorrupt", h, c);
  else if (h && k) status = fill("WorldStatusHallowCrimson", h, k);
  else if (c && k) status = fill("WorldStatusCorruptCrimson", c, k);
  else if (c) status = fill("WorldStatusCorrupt", c);
  else if (k) status = fill("WorldStatusCrimson", k);
  const evil = c + k;
  let verdict = "WorldDescriptionClose";
  if (h * 1.2 >= evil && h * 0.8 <= evil) verdict = "WorldDescriptionBalanced";
  else if (h >= evil) verdict = "WorldDescriptionFairyTale";
  else if (evil > h + 20) verdict = "WorldDescriptionGrim";
  else if (evil > 5) verdict = "WorldDescriptionWork";
  return `${status} ${lines[verdict] ?? ""}`;
};

export function Dryad({ data, size, world }: Readonly<WorldCard>) {
  const { lang } = useTerraria();
  const big = size === "2x2";
  const floor = big ? 304 : 136;
  const scale = big ? 3 : 2;
  const report = data.dryad
    ? dryadReport(lang.dryad, world.name, data.dryad)
    : "";
  return (
    <>
      <At className="tr__bk tr__day" />
      <Room kind="dryad" arg={size} />
      <At x={big ? 20 : 26} y={floor - 52 * scale} className="tr__wl">
        <Npc id={20} scale={scale} />
      </At>
      <At
        x={big ? 158 : 132}
        y={big ? 62 : 30}
        width={big ? 384 : 416}
        height={big ? 160 : 86}
        className="tr__chat"
      >
        <span
          className="tr__t tr__wr"
          style={{ fontSize: big ? 22 : report.length > 120 ? 16 : 19 }}
        >
          {report}
        </span>
      </At>
    </>
  );
}

const TOWN_FOUR_FRAMES = new Set([178, 124, 54, 369, 108]);

export function Residents({ data, size, natural }: Readonly<WorldCard>) {
  const { lang } = useTerraria();
  const list = data.residents ?? [];
  const width = natural[0];
  const flat = size === "4x1";
  const many = list.length > 14;
  let scale = 2;
  if (many) scale = 1;
  else if (!flat && list.length <= 5) scale = 3;
  let rows = list.length > 5 ? 2 : 1;
  if (flat) rows = many ? 2 : 1;
  else if (many) rows = Math.min(4, Math.ceil(list.length / 8));
  const per = Math.max(1, Math.ceil(list.length / rows));
  let widest = rows > 1 ? 92 : 130;
  if (scale === 1) widest = 100;
  else if (scale === 3) widest = 180;
  const cell = Math.min((width - 12) / per, widest);
  let name = 28;
  if (scale === 1) name = 16;
  else if (scale === 3) name = 34;
  let font = 16;
  if (scale === 1) font = 13;
  else if (scale === 3) font = 20;
  let floors = rows === 2 ? [160, 320] : [320];
  if (scale === 3) floors = [304];
  else if (scale === 1) {
    floors = flat ? [72, 152] : [96, 176, 256, 336].slice(4 - rows);
  } else if (flat) floors = [136];
  return (
    <>
      <Room kind="town" arg={[size, rows, scale, flat ? 1 : 0].join("_")} />
      {floors.map((floor, r) => {
        const line = list.slice(r * per, r * per + per);
        return line.map((npc, i) => {
          const x = (width - cell * line.length) / 2 + i * cell;
          const job = lang.town[npc.id];
          return (
            <div key={`${r}-${npc.id}`}>
              <At
                x={x}
                y={floor - (TOWN_FOUR_FRAMES.has(npc.id) ? 60 : 62) * scale}
                width={cell}
                height={66 * scale}
                className="tr__wl tr__stand"
              >
                {NPC_FRAMES[npc.id] && <Npc id={npc.id} scale={scale} />}
              </At>
              <At
                x={x}
                y={floor - 58 * scale}
                width={cell}
                height={58 * scale + name}
              >
                <Tip
                  title={npc.name || job || `#${npc.id}`}
                  body={npc.name ? job : undefined}
                  className="tr__fill"
                >
                  <Text
                    size={font}
                    width={cell + (many ? 11 : -4)}
                    center
                    style={{
                      left: many ? -5 : 2,
                      right: many ? -5 : 2,
                      width: "auto",
                      bottom: 0,
                      lineHeight: `${name}px`,
                    }}
                  >
                    {npc.name || job}
                  </Text>
                </Tip>
              </At>
            </div>
          );
        });
      })}
    </>
  );
}

const ENEMIES: Record<string, [number, number, number, number]> = {
  DD2GoblinT3: [552, 58, 48, 14],
  Zombie: [3, 38, 48, 3],
  BaldZombie: [3, 38, 48, 3],
  GiantBat: [93, 44, 32, 4],
};

export function Hunted({ data, size, world }: Readonly<WorldCard>) {
  const { lang, text, num, own } = useTerraria();
  const top = data.banners?.[0];
  const known = top?.name ? text.banners[top.name] : undefined;
  const enemy = known ? ENEMIES[known[1]] : undefined;
  const one = size === "1x1";
  const center = one ? 72 : 96;
  const name = top ? bannerName(top, lang.npc, text.banners) : "";
  return (
    <>
      <Night />
      <Room kind="hunted" arg={`${size}_${enemy?.[0] ?? 3}`} />
      {enemy && (
        <At
          x={center - enemy[1]}
          y={enemy[0] === 93 ? 56 : 136 - enemy[2] * 2 + 8}
          className="tr__wl"
        >
          <Sheet
            id={`npc_${enemy[0]}`}
            x={0}
            y={0}
            w={enemy[1]}
            h={enemy[2]}
            scale={2}
          />
        </At>
      )}
      {!enemy && top && (
        <At x={center - 16} y={44} className="tr__wl">
          <span className="tr__bn tr__bn--big">
            <BannerArt banner={top} />
          </span>
        </At>
      )}
      {!top && (
        <Text x={0} y={76} size={18} center>
          {own("nokills", { world: world.name })}
        </Text>
      )}
      {top && one && (
        <>
          <Text x={124} y={48} width={144} size={20}>
            {name}
          </Text>
          <Text x={124} y={72} size={36} big>
            {num(top.kills)}
          </Text>
          <Text x={124} y={114} width={144} size={16}>
            {own("kills")}
          </Text>
        </>
      )}
      {top && !one && (
        <>
          <Text x={204} y={20} width={330} size={16}>
            {own("hunted")}
          </Text>
          <Text x={204} y={42} width={330} size={28} big>
            {name}
          </Text>
          <At x={204} y={82} className="tr__t tr__t--big tr__count">
            {num(top.kills)}
            <span className="tr__t">{own("kills")}</span>
          </At>
        </>
      )}
    </>
  );
}

const ORE_ITEMS: Record<number, number> = {
  6: 11,
  7: 12,
  8: 13,
  9: 14,
  22: 56,
  37: 116,
  58: 174,
  107: 364,
  108: 365,
  111: 366,
  166: 699,
  167: 700,
  168: 701,
  169: 702,
  204: 880,
  211: 947,
  221: 1104,
  222: 1105,
  223: 1106,
};
const SPELUNKER_ITEM = 296;

export function Ores({ data, size }: Readonly<WorldCard>) {
  const { lang, num, own } = useTerraria();
  const big = size === "4x2";
  const veins = VEINS[size];
  const ores = (data.ores ?? []).slice(0, veins.length);
  const total = (data.ores ?? []).reduce((sum, ore) => sum + ore.count, 0);
  const width = big ? 560 : 400;
  const potion = lang.item[SPELUNKER_ITEM]?.[0] ?? "Spelunker Potion";
  return (
    <>
      <Room
        kind="ores"
        arg={[size, ...ores.map((ore) => ore.id)].join("_")}
        ore
      />
      {ores.map((ore, k) => {
        const [x, y] = veins[k];
        return (
          <At
            key={ore.id}
            x={(big ? 0 : -4) + x * 32}
            y={y * 32}
            width={128}
            height={y ? 64 : 96}
          >
            <Tip
              title={lang.item[ORE_ITEMS[ore.id]]?.[0] ?? own("ore")}
              body={num(ore.count)}
              className="tr__fill"
            >
              <Text
                size={16}
                center
                style={{ left: 0, right: 0, top: y ? 18 : 36 }}
              >
                {num(ore.count)}
              </Text>
            </Tip>
          </At>
        );
      })}
      <At
        x={big ? 296 : 140}
        y={big ? 122 : 124}
        width={width}
        className="tr__center"
      >
        <div className="tr__t tr__t--big" style={{ fontSize: big ? 44 : 38 }}>
          {num(total)}
        </div>
        <div className="tr__swap">
          <span className="tr__t tr__swap-rest">{own("oreleft")}</span>
          <span className="tr__t tr__swap-hover">
            <Art id="spelunker" width={20} height={30} />
            {potion} × {num(data.spelunker ?? 0)}
          </span>
        </div>
      </At>
    </>
  );
}

const GUIDE_NPC = 22;
const SPLASH: [number, number][] = [
  [-46, -38],
  [-30, -70],
  [-12, -52],
  [2, -96],
  [18, -60],
  [34, -80],
  [50, -34],
];

export function Guide({ data, size, natural, world }: Readonly<WorldCard>) {
  const { lang, own, locale, num } = useTerraria();
  const big = size === "4x2";
  const small = size === "2x1";
  const on = world.hardmode;
  const width = natural[0];
  const platform = small ? 104 : 224;
  const lava = small ? 136 : 288;
  let center = small ? 148 : 150;
  if (big) center = 316;
  const throwTo = big ? 130 : 100;
  const textWidth = small ? 300 : width - 40;
  let font = small ? 22 : 24;
  if (big) font = 32;
  const kills = data.wallKills ?? 0;
  let line = own("asleep");
  if (on && kills === 0) line = lang.ui.awoke;
  else if (on) {
    const plural = new Intl.PluralRules(locale).select(kills);
    line = own(plural === "one" ? "woke_one" : "woke_other", {
      times: num(kills),
    });
  }
  return (
    <>
      <At className="tr__bk tr__hell" />
      <Room kind="hell" arg={size} />
      {on ? (
        <>
          <At
            x={center + 18}
            y={platform - (small ? 76 : 92)}
            className="tr__wl tr__dx"
            style={{ "--x": `${throwTo}px` } as CSSProperties}
          >
            <i
              className="tr__dy"
              style={
                {
                  "--u": `${small ? 0 : -40}px`,
                  "--y": `${lava - platform + 120}px`,
                } as CSSProperties
              }
            />
          </At>
          <At
            className="tr__wl tr__wof"
            style={
              {
                "--a": `${width + 40}px`,
                "--b": "-430px",
                "--c": `${width - (small ? 150 : 170)}px`,
                top: 0,
              } as CSSProperties
            }
          >
            <i className="tr__wb" />
            {!small && <i className="tr__we" />}
            <i className="tr__wm" style={{ top: small ? -26 : 150 }} />
          </At>
        </>
      ) : (
        <At x={center - 20} y={platform - 104} className="tr__wl">
          <Npc id={GUIDE_NPC} scale={2} />
        </At>
      )}
      <At className="tr__wl tr__lava" style={{ top: lava + 4 }} />
      {on && (
        <At x={center + 28 + throwTo} y={lava + 2} className="tr__spl">
          {SPLASH.map(([a, b]) => (
            <i
              key={a}
              style={{ "--a": `${a}px`, "--b": `${b}px` } as CSSProperties}
            />
          ))}
        </At>
      )}
      {Array.from({ length: EMBERS }, (_, i) => (
        <i
          key={i}
          className="tr__ab tr__em"
          style={
            {
              left: (i * 131 + 40) % width,
              top: lava,
              "--d": `${-i * EMBER_STAGGER_MS}ms`,
              "--h": `${small ? -120 : -230}px`,
              "--k": `${((i % 3) - 1) * 30}px`,
            } as CSSProperties
          }
        />
      ))}
      <Text
        x={small ? 250 : 20}
        y={small ? 34 : big ? 44 : 46}
        width={small ? undefined : textWidth}
        size={font}
        center={!small}
        big
        className={small ? "tr__wr" : undefined}
        style={{ color: "#d3a4ff", width: textWidth }}
      >
        {line}
      </Text>
    </>
  );
}

export function Worlds({ data }: Readonly<CardProps>) {
  const { lang, own, num, locale } = useTerraria();
  return (
    <>
      <Night />
      <Room kind="title" />
      <At x={14} y={46} width={540} height={290} className="tr__panel" />
      <At x={149} y={24} width={270} height={42} className="tr__panel tr__head">
        <Text
          size={24}
          width={250}
          center
          style={{ position: "static", lineHeight: "42px" }}
        >
          {lang.ui.select}
        </Text>
      </At>
      {data.worlds?.map((world, i) => {
        const cell = (
          x: number,
          width: number,
          label: string,
          color?: string
        ) => (
          <At x={x} y={39} width={width} height={27} className="tr__strip">
            <Text
              size={16}
              width={width - 8}
              center
              style={{ position: "static", width: "100%", color }}
            >
              {label}
            </Text>
          </At>
        );
        return (
          <At
            key={`${world.name}-${i}`}
            x={28}
            y={78 + i * 84}
            width={512}
            height={76}
            className="tr__world"
          >
            <Art
              id={worldIcon(world)}
              width={60}
              height={58}
              className="tr__ab"
              style={{ left: 9, top: 9 }}
            />
            <Text x={80} y={10} width={280} size={19}>
              {world.name}
            </Text>
            <Text
              y={13}
              width={134}
              size={15}
              style={{ right: 12, textAlign: "right" }}
            >
              {own("kills")}: {num(world.kills)}
            </Text>
            {cell(
              80,
              110,
              lang.ui[world.mode] ?? world.mode,
              MODE_COLORS[world.mode]
            )}
            {cell(196, 110, lang.ui[world.size] ?? world.size)}
            {world.createdAtMs !== null &&
              cell(
                312,
                190,
                (lang.ui.made ?? "{0}").replace(
                  "{0}",
                  created(locale, world.createdAtMs)
                )
              )}
          </At>
        );
      })}
    </>
  );
}
