import type { CSSProperties } from "react";
import type { WidgetProps } from "../widget-props";
import { COLLECTION_ROWS, SET_COLORS } from "./balatro-constants";
import {
  readCategories,
  readConsumables,
  readFlag,
  readNumber,
  readString,
} from "./balatro-data";
import { CardImg, formatScore } from "./balatro-parts";
import {
  BalatroWidget,
  CountUp,
  Panel,
  type BalatroView,
} from "./balatro-widget";

function renderCollection({ data, art, text }: BalatroView) {
  const discovered = readNumber(data, "discovered");
  const total = readNumber(data, "total");
  const percent = total ? Math.round((discovered / total) * 100) : 0;
  const rows = readCategories(data).filter((row) => COLLECTION_ROWS[row.id]);
  return (
    <Panel title={text.label("b_collection")}>
      <div className="bal-box bal-ctr" style={{ marginBottom: 8 }}>
        <span className="bal-big bal-bl">
          <CountUp value={percent} format={text.num} suffix="%" />
        </span>
        <div className="bal-lbl">
          {text.num(discovered)} / {text.num(total)}
        </div>
      </div>
      {rows.map((row) => {
        const [labelKey, icon, color] = COLLECTION_ROWS[row.id];
        const label = text.label(labelKey);
        const value = Math.min(row.discovered, row.total);
        return (
          <div key={row.id} className="bal-col">
            {icon ? (
              <img src={art.src(icon)} alt="" draggable={false} />
            ) : (
              <span />
            )}
            <span>
              {row.id === "consumables"
                ? label.charAt(0) + label.slice(1).toLowerCase()
                : label}
            </span>
            <span className="bal-bx">
              <i
                style={{
                  width: `${row.total ? (value / row.total) * 100 : 0}%`,
                  background: color,
                }}
              />
            </span>
            <span className="bal-n">
              {value}/{row.total}
            </span>
          </div>
        );
      })}
    </Panel>
  );
}

function renderCareer({ data, text }: BalatroView) {
  const wins = readNumber(data, "wins");
  const losses = readNumber(data, "losses");
  const rounds = readNumber(data, "rounds");
  const most = readString(data, "mostPlayedHand");
  const naneinf = readFlag(data, "naneinf");
  const best = readNumber(data, "bestHand");
  return (
    <Panel
      title={text.T("Career", "Carreira")}
      subtitle={text.T(
        `${wins} wins · ${losses} losses · ${text.num(rounds)} rounds`,
        `${wins} vitórias · ${losses} derrotas · ${text.num(rounds)} rodadas`
      )}
    >
      <div className="bal-sum">
        <div>
          <div className="bal-box bal-ctr" style={{ marginBottom: 6 }}>
            <div className="bal-lbl">{text.label("ph_score_hand")}</div>
            <div className="bal-big" style={{ fontSize: 40 }}>
              {naneinf ? (
                formatScore(text, best, true)
              ) : (
                <CountUp value={best} format={text.num} />
              )}
            </div>
          </div>
          <div className="bal-box bal-ctr">
            <div className="bal-lbl">{text.label("ph_score_poker_hand")}</div>
            <div className="bal-o" style={{ fontSize: 24, marginTop: 2 }}>
              {most ? text.hand(most) : "–"}
            </div>
            <div className="bal-lbl">
              ({readNumber(data, "mostPlayedCount")})
            </div>
          </div>
        </div>
        <div>
          <div className="bal-kv">
            <span>{text.T("Cards Played", "Cartas Jogadas")}</span>
            <b className="bal-bl">
              {text.num(readNumber(data, "cardsPlayed"))}
            </b>
          </div>
          <div className="bal-kv">
            <span>{text.label("ph_score_cards_discarded")}</span>
            <b className="bal-rd">
              {text.num(readNumber(data, "cardsDiscarded"))}
            </b>
          </div>
          <div className="bal-kv">
            <span>{text.label("ph_score_times_rerolled")}</span>
            <b className="bal-gr">{text.num(readNumber(data, "rerolls"))}</b>
          </div>
          <div className="bal-kv">
            <span>{text.label("ph_score_new_collection")}</span>
            <b>{text.num(readNumber(data, "discovered"))}</b>
          </div>
          <div className="bal-row">
            <div className="bal-box2 bal-ctr">
              <div className="bal-lbl">
                {text.label("ph_score_furthest_ante")}
              </div>
              <div className="bal-o" style={{ fontSize: 30 }}>
                {readNumber(data, "highestAnte")}
              </div>
            </div>
            <div className="bal-box2 bal-ctr">
              <div className="bal-lbl">
                {text.label("ph_score_furthest_round")}
              </div>
              <div className="bal-o" style={{ fontSize: 30 }}>
                {readNumber(data, "highestRound")}
              </div>
            </div>
          </div>
        </div>
      </div>
    </Panel>
  );
}

function renderCareerStrip({ data, text }: BalatroView) {
  const cells: [string, number, string][] = [
    [text.label("k_wins"), readNumber(data, "wins"), "bal-gr"],
    [text.T("Losses", "Derrotas"), readNumber(data, "losses"), "bal-rd"],
    [text.T("Rounds", "Rodadas"), readNumber(data, "rounds"), "bal-o"],
    [
      text.T("Hands played", "Mãos jogadas"),
      readNumber(data, "handsPlayed"),
      "bal-bl",
    ],
  ];
  return (
    <Panel
      variant="strip"
      title={text.T("Career", "Carreira")}
      color="var(--bal-red)"
    >
      <div className="bal-row">
        {cells.map(([label, value, tone]) => (
          <div key={label} className="bal-box2 bal-ctr">
            <div className="bal-lbl">{label}</div>
            <div className={`bal-big ${tone}`} style={{ fontSize: 34 }}>
              {text.num(value)}
            </div>
          </div>
        ))}
      </div>
    </Panel>
  );
}

const SIGN_FRAMES = 4;
const SIGN_FRAME_WIDTH = 226;
const SIGN_FPS = 4;

function renderShop({ data, art, text }: BalatroView) {
  const sign = art.item("ShopSignAnimation");
  const frames = sign?.frames ?? SIGN_FRAMES;
  const frameWidth = sign?.frameW ?? SIGN_FRAME_WIDTH;
  const rerolls = readNumber(data, "rerolls");
  const hasPackTotal = typeof data.packsOpened === "number";
  const packs = hasPackTotal
    ? readNumber(data, "packsOpened")
    : readNumber(data, "arcanaPacksUsed") +
      readNumber(data, "celestialPacksUsed");
  const top: [string, string, string][] = [
    [
      text.T("Earned", "Ganho"),
      `$${text.num(readNumber(data, "dollarsEarned"))}`,
      "bal-g",
    ],
    [
      text.T("Spent", "Gasto"),
      `$${text.num(readNumber(data, "dollarsSpent"))}`,
      "bal-rd",
    ],
    [
      text.T("Most money", "Maior quantia"),
      `$${readNumber(data, "mostMoney")}`,
      "bal-g",
    ],
  ];
  const shelf: [string, number, string, string, string][] = [
    [
      "c_fool",
      readNumber(data, "tarotsBought"),
      text.T("Tarots", "Tarôs"),
      text.T("Tarots bought", "Tarôs comprados"),
      "var(--bal-tarot)",
    ],
    [
      "c_pluto",
      readNumber(data, "planetsBought"),
      text.T("Planets", "Planetas"),
      text.T("Planets bought", "Planetas comprados"),
      "var(--bal-planet)",
    ],
    [
      "v_overstock_norm",
      readNumber(data, "vouchersBought"),
      text.T("Vouchers", "Cupons"),
      text.T("Vouchers bought", "Cupons comprados"),
      "#fd682b",
    ],
    [
      "p_arcana_normal_1",
      packs,
      text.T("Packs", "Pacotes"),
      hasPackTotal
        ? text.T("Packs opened", "Pacotes abertos")
        : text.T(
            "Arcana and Celestial packs opened",
            "Pacotes Arcanos e Celestiais abertos"
          ),
      "var(--bal-blue)",
    ],
    [
      "j_joker",
      readNumber(data, "jokersSold"),
      text.T("Sold", "Vendidos"),
      text.T("Jokers sold", "Curingas vendidos"),
      "var(--bal-orange)",
    ],
  ];
  return (
    <Panel>
      <div
        className="bal-sign"
        role="img"
        aria-label={text.T("Shop", "Loja")}
        style={
          sign
            ? ({
                width: frameWidth,
                height: sign.h,
                backgroundImage: `url("${art.src("ShopSignAnimation")}")`,
                backgroundSize: `${sign.w}px ${sign.h}px`,
                "--bal-sign-end": `-${sign.w}px`,
                "--bal-sign-frames": frames,
                "--bal-sign-duration": `${frames / (sign.fps ?? SIGN_FPS)}s`,
              } as CSSProperties)
            : undefined
        }
      />
      <div className="bal-money">
        {top.map(([label, value, tone]) => (
          <div key={label} className="bal-box2">
            <div className={`bal-v ${tone}`}>{value}</div>
            <div className="bal-lbl">{label}</div>
          </div>
        ))}
      </div>
      <div className="bal-reroll">
        <span>{text.label("k_reroll")}</span>
        <b>
          <CountUp value={rerolls} format={text.num} />
        </b>
      </div>
      <div className="bal-shelf">
        {shelf.map(([id, count, label, full, color]) => (
          <div key={id} className="bal-it bal-tw" tabIndex={0}>
            <span className="bal-cw">
              <span className="bal-tag">{text.num(count)}</span>
              <CardImg art={art} id={id} />
            </span>
            <span className="bal-il" style={{ color }}>
              {label}
            </span>
            <span className="bal-tp">
              <b>{full}</b>
              <i>{text.num(count)}</i>
            </span>
          </div>
        ))}
      </div>
    </Panel>
  );
}

function renderConsumables({ data, art, text }: BalatroView) {
  const top = readConsumables(data).slice(0, 6);
  const total = readNumber(data, "totalUsed");
  return (
    <Panel
      title={text.T("Tarots & Planets", "Tarôs e Planetas")}
      subtitle={text.T(
        `${total} consumables used`,
        `${total} consumíveis usados`
      )}
    >
      {top.length ? (
        <div className="bal-cons">
          {top.map((item) => (
            <div key={item.id} className="bal-cn bal-tw" tabIndex={0}>
              <span className="bal-cw">
                <CardImg art={art} id={item.id} />
                <span className="bal-x">×{item.count}</span>
              </span>
              <span className="bal-tp">
                <b>{text.name(item.id)}</b>
                <span
                  className="bal-pill"
                  style={{ background: SET_COLORS[item.set] }}
                >
                  {text.set(item.set)}
                </span>
              </span>
            </div>
          ))}
        </div>
      ) : (
        <div className="bal-ctr bal-lbl">
          {text.T("None used yet", "Nenhum usado ainda")}
        </div>
      )}
    </Panel>
  );
}

export function BalCollectionWidget(props: Readonly<WidgetProps>) {
  return (
    <BalatroWidget {...props} type="g_bal_col" render={renderCollection} />
  );
}

export function BalCareerWidget(props: Readonly<WidgetProps>) {
  return <BalatroWidget {...props} type="g_bal_sum" render={renderCareer} />;
}

export function BalCareerStripWidget(props: Readonly<WidgetProps>) {
  return (
    <BalatroWidget
      {...props}
      type="g_bal_sum_strip"
      render={renderCareerStrip}
    />
  );
}

export function BalShopWidget(props: Readonly<WidgetProps>) {
  return <BalatroWidget {...props} type="g_bal_shop" render={renderShop} />;
}

export function BalConsumablesWidget(props: Readonly<WidgetProps>) {
  return (
    <BalatroWidget {...props} type="g_bal_cons" render={renderConsumables} />
  );
}
