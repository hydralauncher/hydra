import type { CSSProperties } from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import type { WidgetProps } from "../widget-props";
import type { GameArt } from "../slot-game/game-art";
import {
  CupheadWidget,
  cupheadArt,
  useCupheadSeen,
  type CupheadView,
} from "./cuphead-widget";
import { CupImg } from "./cuphead-parts";
import { readCoins } from "./cuphead-data";
import { CUPHEAD_RUN_AND_GUNS } from "./cuphead-tables";
import type { CupheadCoins } from "./cuphead-types";
import "./cuphead-coins.scss";

type DigitRect = readonly [number, number, number, number];

const RED_DIGITS: Readonly<Record<string, DigitRect>> = {
  0: [160, 246, 40, 37],
  1: [6, 648, 35, 36],
  2: [83, 111, 39, 37],
  3: [83, 178, 39, 37],
  4: [314, 782, 41, 36],
  5: [6, 782, 40, 36],
  6: [160, 45, 40, 36],
  7: [391, 45, 40, 36],
  8: [622, 715, 39, 36],
  9: [545, 714, 40, 37],
  10: [622, 849, 57, 37],
  11: [83, 45, 49, 36],
  12: [468, 781, 55, 37],
  13: [6, 178, 54, 37],
  14: [314, 45, 57, 36],
  15: [391, 179, 57, 36],
  16: [83, 380, 57, 36],
  17: [237, 514, 56, 36],
  18: [237, 983, 56, 36],
  19: [6, 44, 56, 37],
  20: [622, 580, 59, 38],
  21: [6, 848, 51, 37],
  22: [468, 982, 57, 37],
  23: [545, 446, 56, 37],
  24: [314, 245, 58, 37],
  25: [160, 848, 58, 37],
  26: [6, 446, 58, 37],
  27: [83, 848, 58, 37],
  28: [314, 379, 58, 37],
  29: [160, 379, 58, 37],
  30: [391, 379, 59, 38],
  31: [545, 982, 51, 37],
  32: [622, 982, 57, 37],
  33: [545, 781, 56, 37],
  34: [237, 781, 59, 37],
  35: [314, 647, 58, 37],
  36: [468, 379, 59, 37],
  37: [314, 580, 57, 37],
  38: [545, 513, 58, 37],
  39: [699, 781, 58, 37],
  40: [391, 916, 60, 37],
  41: [6, 112, 51, 36],
  42: [468, 915, 57, 37],
  43: [314, 513, 56, 37],
  44: [391, 782, 60, 36],
  45: [545, 581, 59, 36],
  46: [314, 849, 59, 36],
  47: [237, 313, 57, 36],
  48: [160, 313, 58, 36],
  49: [160, 178, 58, 37],
  50: [83, 447, 59, 37],
  51: [314, 313, 51, 36],
  52: [314, 446, 57, 37],
  53: [160, 714, 56, 37],
  54: [391, 715, 60, 36],
  55: [83, 648, 59, 36],
  56: [391, 849, 59, 36],
  57: [391, 447, 57, 36],
  58: [699, 849, 58, 36],
  59: [237, 848, 58, 37],
  60: [237, 246, 59, 37],
};

const BLUE_DIGITS: Readonly<Record<string, DigitRect>> = {
  0: [237, 179, 40, 37],
  1: [6, 514, 35, 36],
  2: [83, 781, 39, 37],
  3: [468, 312, 39, 37],
  4: [237, 447, 41, 36],
  5: [622, 648, 40, 36],
  6: [160, 514, 40, 36],
  7: [314, 916, 40, 36],
  8: [468, 514, 39, 36],
  9: [237, 580, 40, 37],
  10: [622, 782, 57, 37],
  11: [6, 916, 49, 36],
  12: [6, 245, 55, 37],
  13: [391, 982, 54, 37],
  14: [391, 581, 57, 36],
  15: [237, 380, 57, 36],
  16: [468, 715, 57, 36],
  17: [83, 715, 56, 36],
  18: [83, 581, 56, 36],
  19: [699, 982, 56, 37],
  20: [699, 915, 59, 38],
  21: [160, 580, 51, 37],
  22: [83, 513, 57, 37],
  23: [6, 379, 56, 37],
  24: [237, 714, 58, 37],
  25: [160, 915, 58, 37],
  26: [314, 178, 58, 37],
  27: [468, 647, 58, 37],
  28: [314, 111, 58, 37],
  29: [391, 312, 58, 37],
  30: [468, 446, 59, 38],
  31: [160, 781, 51, 37],
  32: [391, 513, 57, 37],
  33: [83, 312, 56, 37],
  34: [6, 714, 59, 37],
  35: [83, 915, 58, 37],
  36: [314, 714, 59, 37],
  37: [391, 647, 57, 37],
  38: [237, 44, 58, 37],
  39: [237, 647, 58, 37],
  40: [622, 916, 60, 37],
  41: [6, 581, 51, 36],
  42: [545, 647, 57, 37],
  43: [160, 446, 56, 37],
  44: [160, 648, 60, 36],
  45: [6, 983, 59, 36],
  46: [545, 849, 59, 36],
  47: [237, 916, 57, 36],
  48: [160, 112, 58, 36],
  49: [237, 111, 58, 37],
  50: [468, 849, 59, 37],
  51: [391, 112, 51, 36],
  52: [83, 982, 57, 37],
  53: [314, 982, 56, 37],
  54: [160, 983, 60, 36],
  55: [6, 313, 59, 36],
  56: [391, 246, 59, 36],
  57: [776, 983, 57, 36],
  58: [468, 581, 58, 36],
  59: [545, 915, 58, 37],
  60: [83, 246, 59, 37],
};

const BASE_TOTAL = 40;
const DLC_TOTAL = 16;
const MAP_TOTAL = 9;
const LEVEL_TOTAL = 5;
const COIN_SLOTS = [0, 1, 2, 3, 4];

const levelCoins = (coins: CupheadCoins, key: string) =>
  Math.min(LEVEL_TOTAL, coins.levels[key] ?? 0);

interface Column {
  key: string;
  name: string;
  count: number;
}

function CoinRow({
  art,
  index,
  count,
}: Readonly<{ art: GameArt; index: number; count: number }>) {
  return (
    <>
      {COIN_SLOTS.map((slot) => (
        <span
          key={slot}
          className="cup-coins-pipbox"
          style={{ "--cup-r": index, "--cup-i": slot } as CSSProperties}
        >
          <CupImg
            art={art}
            id="coin"
            className={cn("cup-coins-pip", {
              "cup-coins-pip--on": slot < count,
            })}
          />
        </span>
      ))}
    </>
  );
}

function CoinNumber({
  art,
  value,
  mugman,
  height,
}: Readonly<{ art: GameArt; value: number; mugman: boolean; height: number }>) {
  const clamped = Math.max(0, Math.min(60, Math.trunc(value)));
  const rect = (mugman ? BLUE_DIGITS : RED_DIGITS)[String(clamped)];
  const item = art.item("coin_nums");
  const src = art.src("coin_nums");
  if (!rect || !item || !src) {
    return <span className="cup-coins-plain">{value}</span>;
  }
  const scale = height / rect[3];
  return (
    <span
      role="img"
      aria-label={`\u00d7${value}`}
      className="cup-coins-digits"
      style={{
        width: rect[2] * scale,
        height,
        backgroundImage: `url("${src}")`,
        backgroundSize: `${item.w * scale}px ${item.h * scale}px`,
        backgroundPosition: `${-rect[0] * scale}px ${-rect[1] * scale}px`,
      }}
    />
  );
}

function CoinPurse({
  view,
  coins,
}: Readonly<{ view: CupheadView; coins: CupheadCoins }>) {
  const { t } = useTranslation("user_profile");
  const seen = useCupheadSeen();
  const { art, text } = view;
  const hasDlc = coins.dlc > 0 || coins.dlcMap > 0;
  const dlcCount = coins.dlc + coins.dlcMap;
  const tutorial = Math.min(1, coins.levels.tutorial ?? 0);
  const extras = [
    {
      key: "map",
      label: t("widget_cup_coins_map"),
      value: Math.min(MAP_TOTAL, coins.baseMap),
      total: MAP_TOTAL,
    },
    {
      key: "tutorial",
      label: t("widget_cup_tutorial"),
      value: tutorial,
      total: 1,
    },
    ...(hasDlc
      ? [
          {
            key: "dlc",
            label: text.game("dlc"),
            value: Math.min(DLC_TOTAL, dlcCount),
            total: DLC_TOTAL,
          },
        ]
      : []),
  ];

  return (
    <div
      className={cn("cup-coins-purse", { "cup-coins-purse--seen": seen })}
      style={{ backgroundImage: `url("${cupheadArt(art, "card_blank")}")` }}
    >
      <div className="cup-coins-purse__head">
        <CupImg art={art} id="coin" className="cup-coins-coin" />
        <div className="cup-coins-purse__total">
          <div className="cup-coins-purse__num">
            {text.number(coins.base)}
            <small> / {BASE_TOTAL}</small>
          </div>
          <div className="cup-coins-purse__bar">
            <i
              style={{
                width: `${Math.min(1, coins.base / BASE_TOTAL) * 100}%`,
              }}
            />
          </div>
          <div className="cup-coins-label">{text.game("coins")}</div>
        </div>
      </div>
      <div className="cup-coins-purse__levels">
        {CUPHEAD_RUN_AND_GUNS.map((key, row) => {
          const count = levelCoins(coins, key);
          return (
            <div key={key} className="cup-coins-level">
              <CupImg
                art={art}
                id={`m/${key}`}
                className={cn("cup-coins-mug", {
                  "cup-coins-mug--off": count === 0,
                })}
              />
              <span className="cup-coins-level__name">{text.level(key)}</span>
              <span className="cup-coins-level__pips">
                <CoinRow art={art} index={row} count={count} />
              </span>
            </div>
          );
        })}
      </div>
      <div className="cup-coins-purse__extras">
        {extras.map((extra) => (
          <div key={extra.key} className="cup-coins-extra">
            <span>{extra.label}</span>
            <b>
              {text.number(extra.value)}
              <small>/{extra.total}</small>
            </b>
          </div>
        ))}
      </div>
      <div className="cup-coins-purse__foot">
        <span>{t("widget_cup_coins_wallet", { count: coins.money })}</span>
        <span>{t("widget_cup_coins_spent", { count: coins.spent })}</span>
      </div>
    </div>
  );
}

function CoinHud({
  view,
  coins,
}: Readonly<{ view: CupheadView; coins: CupheadCoins }>) {
  const { t } = useTranslation("user_profile");
  const seen = useCupheadSeen();
  const { art, text } = view;
  const tutorial = Math.min(1, coins.levels.tutorial ?? 0);
  const mapCoins = Math.min(MAP_TOTAL, coins.baseMap);
  const columns: Column[] = [
    ...CUPHEAD_RUN_AND_GUNS.map((key) => ({
      key,
      name: text.level(key),
      count: levelCoins(coins, key),
    })),
    {
      key: "map-a",
      name: t("widget_cup_coins_map"),
      count: Math.min(LEVEL_TOTAL, mapCoins),
    },
    {
      key: "map-b",
      name: `${t("widget_cup_coins_map")} · ${t("widget_cup_tutorial")}`,
      count: Math.max(0, mapCoins - LEVEL_TOTAL) + tutorial,
    },
  ];

  return (
    <div
      className={cn("cup-coins-hud", { "cup-coins-hud--seen": seen })}
      style={{ backgroundImage: `url("${cupheadArt(art, "card_pause")}")` }}
    >
      <button type="button" className="cup-tw cup-coins-hud__wallet">
        <CupImg art={art} id="coin" className="cup-coins-coin" />
        <CoinNumber
          art={art}
          value={coins.money}
          mugman={view.data.mugman === true}
          height={62}
        />
        <span className="cup-tp">
          <b>{text.game("coins")}</b>
          <em>{t("widget_cup_coins_wallet", { count: coins.money })}</em>
          {t("widget_cup_coins_spent", { count: coins.spent })}
        </span>
      </button>
      <div className="cup-coins-hud__main">
        <div className="cup-coins-hud__total">
          <span className="cup-coins-hud__num">{text.number(coins.base)}</span>
          <small>/{BASE_TOTAL}</small>
          <span className="cup-coins-label">{text.game("coins")}</span>
        </div>
        <div className="cup-coins-hud__grid">
          {columns.map((column, row) => (
            <button
              key={column.key}
              type="button"
              className="cup-tw cup-coins-hud__col"
            >
              <CoinRow art={art} index={row} count={column.count} />
              <span className="cup-tp">
                <b>{column.name}</b>
                <em>
                  {column.count}/{LEVEL_TOTAL}
                </em>
              </span>
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}

function CoinMini({
  view,
  coins,
}: Readonly<{ view: CupheadView; coins: CupheadCoins }>) {
  const { t } = useTranslation("user_profile");
  const { art, text } = view;
  const hasDlc = coins.dlc > 0 || coins.dlcMap > 0;

  return (
    <button
      type="button"
      className="cup-tw cup-coins-mini"
      style={{ backgroundImage: `url("${cupheadArt(art, "card_pause")}")` }}
    >
      <CupImg art={art} id="coin" className="cup-coins-coin" />
      <span className="cup-coins-mini__text">
        <span className="cup-coins-mini__num">
          {text.number(coins.base)}
          <small> / {BASE_TOTAL}</small>
        </span>
        <span className="cup-coins-label">{text.game("coins")}</span>
      </span>
      <span className="cup-tp">
        <b>{text.game("coins")}</b>
        <em>
          {t("widget_cup_collected", { count: coins.base, total: BASE_TOTAL })}
        </em>
        {text.game("main")}: {coins.base - coins.baseMap}
        <br />
        {t("widget_cup_coins_map")}: {coins.baseMap}
        {hasDlc && (
          <>
            <br />
            {text.game("dlc")}: {coins.dlc + coins.dlcMap}/{DLC_TOTAL}
          </>
        )}
      </span>
    </button>
  );
}

function CupCoinsView(view: Readonly<CupheadView>) {
  const coins = readCoins(view.data);
  const { w, h } = view.size;
  let body = <CoinMini view={view} coins={coins} />;
  if (h >= 4) body = <CoinPurse view={view} coins={coins} />;
  else if (w >= 2) body = <CoinHud view={view} coins={coins} />;
  return (
    <div className="cup-coins" data-size={`${w}x${h}`}>
      {body}
    </div>
  );
}

export function CupCoinsWidget(props: Readonly<WidgetProps>) {
  return (
    <CupheadWidget
      {...props}
      type="g_cup_coins"
      render={(view) => <CupCoinsView {...view} />}
    />
  );
}
