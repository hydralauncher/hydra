import type { CSSProperties, ReactNode } from "react";
import cn from "classnames";
import type { WidgetProps } from "../widget-props";
import { COLLECTION_ROWS, SET_COLORS } from "./balatro-constants";
import {
  readCategories,
  readConsumables,
  readFlag,
  readNumber,
  readString,
} from "./balatro-data";
import {
  CardImg,
  DetailTip,
  formatScore,
  MoreBadge,
  ScoreFit,
  Stat,
  type DetailRow,
} from "./balatro-parts";
import {
  BalatroWidget,
  CountUp,
  Panel,
  type BalatroView,
} from "./balatro-widget";

const COLLECTION_PREVIEW_ROWS = 5;
const COLLECTION_STRIP_ROWS = 3;

function CollectionRows({
  view,
  limit,
}: Readonly<{ view: BalatroView; limit?: number }>) {
  const { data, art, text } = view;
  const rows = readCategories(data)
    .filter((row) => COLLECTION_ROWS[row.id])
    .slice(0, limit);
  return (
    <>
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
    </>
  );
}

function collectionDetails({ data, text }: BalatroView): DetailRow[] {
  return readCategories(data)
    .filter((row) => COLLECTION_ROWS[row.id])
    .map((row) => {
      const label = text.label(COLLECTION_ROWS[row.id][0]);
      return [
        row.id === "consumables"
          ? label.charAt(0) + label.slice(1).toLowerCase()
          : label,
        `${Math.min(row.discovered, row.total)}/${row.total}`,
      ];
    });
}

function CollectionScore({
  view,
  className,
  withTip,
}: Readonly<{ view: BalatroView; className?: string; withTip?: boolean }>) {
  const { data, text } = view;
  const discovered = readNumber(data, "discovered");
  const total = readNumber(data, "total");
  const percent = total ? Math.round((discovered / total) * 100) : 0;
  const Host = withTip ? "button" : "div";
  return (
    <Host
      type={withTip ? "button" : undefined}
      className={cn(
        "bal-box bal-ctr bal-stat",
        { "bal-tw": withTip },
        className
      )}
    >
      {withTip && (
        <DetailTip
          title={`${text.label("b_collection")}: ${percent}%`}
          rows={collectionDetails(view)}
        />
      )}
      <span className="bal-big bal-bl">
        <CountUp value={percent} format={text.num} suffix="%" />
      </span>
      <div className="bal-lbl">
        {text.num(discovered)} / {text.num(total)}
      </div>
    </Host>
  );
}

function renderCollection(view: BalatroView) {
  const { text, size } = view;
  const title = text.label("b_collection");
  if (size.w === 1) {
    return (
      <Panel variant="mini" title={title} className="bal-spread">
        <CollectionScore view={view} className="bal-fill" withTip />
      </Panel>
    );
  }
  if (size.h === 1) {
    return (
      <Panel variant="strip" title={title}>
        <div className="bal-split" style={{ gridTemplateColumns: "1fr 2fr" }}>
          <CollectionScore view={view} withTip />
          <div className="bal-stack bal-col--tight" style={{ gap: 0 }}>
            <CollectionRows view={view} limit={COLLECTION_STRIP_ROWS} />
          </div>
        </div>
      </Panel>
    );
  }
  if (size.w >= 4) {
    return (
      <Panel title={title}>
        <div className="bal-split" style={{ gridTemplateColumns: "1fr 3fr" }}>
          <CollectionScore view={view} className="bal-stat--hero" />
          <div className="bal-col-grid">
            <CollectionRows view={view} />
          </div>
        </div>
      </Panel>
    );
  }
  return (
    <Panel title={title} className="bal-spread">
      <CollectionScore view={view} withTip={size.h === 2} />
      <div className="bal-stack bal-fill bal-col-fit" style={{ gap: 0 }}>
        <CollectionRows
          view={view}
          limit={size.h === 2 ? COLLECTION_PREVIEW_ROWS : undefined}
        />
      </div>
    </Panel>
  );
}

function careerSubtitle({ data, text }: BalatroView) {
  const wins = readNumber(data, "wins");
  const losses = readNumber(data, "losses");
  const rounds = readNumber(data, "rounds");
  return text.t("widget_bal_ui_career_summary", {
    wins,
    losses,
    rounds: text.num(rounds),
  });
}

function BestHandValue({ view }: Readonly<{ view: BalatroView }>) {
  const { data, text } = view;
  const best = readNumber(data, "bestHand");
  return readFlag(data, "naneinf") ? (
    <>{formatScore(text, best, true)}</>
  ) : (
    <ScoreFit>
      <CountUp value={best} format={text.score} />
    </ScoreFit>
  );
}

function CareerHeadline({ view }: Readonly<{ view: BalatroView }>) {
  const { data, text } = view;
  const most = readString(data, "mostPlayedHand");
  return (
    <div className="bal-stack">
      <div className="bal-box bal-ctr bal-stat bal-fill">
        <div className="bal-lbl">{text.label("ph_score_hand")}</div>
        <div className="bal-big" style={{ fontSize: 40 }}>
          <BestHandValue view={view} />
        </div>
      </div>
      <div className="bal-box bal-ctr bal-stat bal-fill">
        <div className="bal-lbl">{text.label("ph_score_poker_hand")}</div>
        <div className="bal-o" style={{ fontSize: 24, marginTop: 2 }}>
          {most ? text.hand(most) : "–"}
        </div>
        <div className="bal-lbl">({readNumber(data, "mostPlayedCount")})</div>
      </div>
    </div>
  );
}

function CareerList({ view }: Readonly<{ view: BalatroView }>) {
  const { data, text } = view;
  const rows: [string, number, string][] = [
    [
      text.t("widget_bal_ui_cards_played"),
      readNumber(data, "cardsPlayed"),
      "bal-bl",
    ],
    [
      text.label("ph_score_cards_discarded"),
      readNumber(data, "cardsDiscarded"),
      "bal-rd",
    ],
    [
      text.label("ph_score_times_rerolled"),
      readNumber(data, "rerolls"),
      "bal-gr",
    ],
    [text.label("ph_score_new_collection"), readNumber(data, "discovered"), ""],
  ];
  return (
    <div className="bal-stack bal-spread" style={{ gap: 0 }}>
      {rows.map(([label, value, tone]) => (
        <div key={label} className="bal-kv">
          <span>{label}</span>
          <b className={tone}>{text.num(value)}</b>
        </div>
      ))}
    </div>
  );
}

function careerStats(view: BalatroView) {
  const { data, text } = view;
  return {
    wins: (
      <Stat
        key="wins"
        label={text.label("k_wins")}
        value={text.num(readNumber(data, "wins"))}
        tone="bal-gr"
      />
    ),
    losses: (
      <Stat
        key="losses"
        label={text.t("widget_bal_ui_losses")}
        value={text.num(readNumber(data, "losses"))}
        tone="bal-rd"
      />
    ),
    rounds: (
      <Stat
        key="rounds"
        label={text.t("widget_bal_ui_rounds")}
        value={text.num(readNumber(data, "rounds"))}
        tone="bal-o"
      />
    ),
    hands: (
      <Stat
        key="hands"
        label={text.t("widget_bal_ui_hands_played")}
        value={text.num(readNumber(data, "handsPlayed"))}
        tone="bal-bl"
      />
    ),
    ante: (
      <Stat
        key="ante"
        label={text.label("ph_score_furthest_ante")}
        value={readNumber(data, "highestAnte")}
        tone="bal-o"
      />
    ),
    round: (
      <Stat
        key="round"
        label={text.label("ph_score_furthest_round")}
        value={readNumber(data, "highestRound")}
        tone="bal-o"
      />
    ),
  };
}

function careerDetails(view: BalatroView): DetailRow[] {
  const { data, text } = view;
  const most = readString(data, "mostPlayedHand");
  return [
    [
      text.label("ph_score_hand"),
      formatScore(
        text,
        readNumber(data, "bestHand"),
        readFlag(data, "naneinf")
      ),
    ],
    [
      text.label("ph_score_poker_hand"),
      most
        ? `${text.hand(most)} (${readNumber(data, "mostPlayedCount")})`
        : "–",
    ],
    [
      text.t("widget_bal_ui_cards_played"),
      text.num(readNumber(data, "cardsPlayed")),
      "bal-bl",
    ],
    [
      text.label("ph_score_cards_discarded"),
      text.num(readNumber(data, "cardsDiscarded")),
      "bal-rd",
    ],
    [
      text.label("ph_score_times_rerolled"),
      text.num(readNumber(data, "rerolls")),
      "bal-gr",
    ],
    [
      text.label("ph_score_new_collection"),
      text.num(readNumber(data, "discovered")),
    ],
    [text.label("ph_score_furthest_ante"), readNumber(data, "highestAnte")],
    [text.label("ph_score_furthest_round"), readNumber(data, "highestRound")],
  ];
}

function renderCareer(view: BalatroView) {
  const { text, size } = view;
  const title = text.t("widget_bal_ui_career");
  const stats = careerStats(view);
  if (size.h === 1) {
    return (
      <Panel variant="strip" title={title} color="var(--bal-red)">
        <button type="button" className="bal-line bal-tw">
          <DetailTip title={title} rows={careerDetails(view)} />
          {stats.wins}
          {stats.losses}
          {stats.rounds}
          {stats.hands}
          {size.w >= 4 && (
            <Stat
              hero
              className="bal-line__wide"
              label={text.label("ph_score_hand")}
              value={<BestHandValue view={view} />}
            />
          )}
          {size.w >= 4 && stats.ante}
        </button>
      </Panel>
    );
  }
  if (size.w >= 3) {
    const grid =
      size.w >= 4
        ? [
            stats.wins,
            stats.losses,
            stats.rounds,
            stats.hands,
            stats.ante,
            stats.round,
          ]
        : [stats.wins, stats.losses, stats.ante, stats.round];
    return (
      <Panel title={title} subtitle={careerSubtitle(view)}>
        <div
          className="bal-split"
          style={{
            gridTemplateColumns:
              size.w >= 4 ? "1fr 1.1fr 1.7fr" : "1fr 1.1fr 1fr",
          }}
        >
          <CareerHeadline view={view} />
          <CareerList view={view} />
          <div
            className="bal-stat-grid"
            style={
              size.w >= 4
                ? { gridTemplateColumns: "repeat(3, minmax(0, 1fr))" }
                : undefined
            }
          >
            {grid}
          </div>
        </div>
      </Panel>
    );
  }
  return (
    <Panel title={title} subtitle={careerSubtitle(view)}>
      <div className="bal-split" style={{ gridTemplateColumns: "1fr 1fr" }}>
        <CareerHeadline view={view} />
        <div className="bal-stack bal-spread">
          <CareerList view={view} />
          <div className="bal-row">
            {stats.ante}
            {stats.round}
          </div>
        </div>
      </div>
    </Panel>
  );
}

const SIGN_FRAMES = 4;
const SIGN_FRAME_WIDTH = 226;
const SIGN_FPS = 4;

function ShopSign({
  view,
  withTip,
}: Readonly<{ view: BalatroView; withTip?: boolean }>) {
  const { art, text } = view;
  const sign = art.item("ShopSignAnimation");
  const frames = sign?.frames ?? SIGN_FRAMES;
  const frameWidth = sign?.frameW ?? SIGN_FRAME_WIDTH;
  const Host = withTip ? "button" : "div";
  return (
    <Host
      type={withTip ? "button" : undefined}
      className={cn("bal-sign", { "bal-tw": withTip })}
      role={withTip ? undefined : "img"}
      aria-label={text.t("widget_bal_ui_shop")}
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
    >
      {withTip && (
        <DetailTip
          title={text.t("widget_bal_ui_shop")}
          rows={shopShelf(view).map(([, count, , full]) => [
            full,
            text.num(count),
          ])}
        />
      )}
    </Host>
  );
}

function shopMoney({ data, text }: BalatroView): [string, string, string][] {
  return [
    [
      text.t("widget_bal_ui_earned"),
      `$${text.num(readNumber(data, "dollarsEarned"))}`,
      "bal-g",
    ],
    [
      text.t("widget_bal_ui_spent"),
      `$${text.num(readNumber(data, "dollarsSpent"))}`,
      "bal-rd",
    ],
    [
      text.t("widget_bal_ui_most_money"),
      `$${readNumber(data, "mostMoney")}`,
      "bal-g",
    ],
  ];
}

function ShopMoney({ view }: Readonly<{ view: BalatroView }>) {
  return (
    <div className="bal-money">
      {shopMoney(view).map(([label, value, tone]) => (
        <div key={label} className="bal-box2">
          <div className={`bal-v ${tone}`}>{value}</div>
          <div className="bal-lbl">{label}</div>
        </div>
      ))}
    </div>
  );
}

function ShopReroll({ view }: Readonly<{ view: BalatroView }>) {
  const { data, text } = view;
  return (
    <div className="bal-reroll">
      <span>{text.label("k_reroll")}</span>
      <b>
        <CountUp value={readNumber(data, "rerolls")} format={text.num} />
      </b>
    </div>
  );
}

function shopShelf(
  view: BalatroView
): [string, number, string, string, string][] {
  const { data, text } = view;
  const hasPackTotal = typeof data.packsOpened === "number";
  const packs = hasPackTotal
    ? readNumber(data, "packsOpened")
    : readNumber(data, "arcanaPacksUsed") +
      readNumber(data, "celestialPacksUsed");
  return [
    [
      "c_fool",
      readNumber(data, "tarotsBought"),
      text.t("widget_bal_ui_tarots"),
      text.t("widget_bal_ui_tarots_bought"),
      "var(--bal-tarot)",
    ],
    [
      "c_pluto",
      readNumber(data, "planetsBought"),
      text.t("widget_bal_ui_planets"),
      text.t("widget_bal_ui_planets_bought"),
      "var(--bal-planet)",
    ],
    [
      "v_overstock_norm",
      readNumber(data, "vouchersBought"),
      text.t("widget_bal_ui_vouchers"),
      text.t("widget_bal_ui_vouchers_bought"),
      "#fd682b",
    ],
    [
      "p_arcana_normal_1",
      packs,
      text.t("widget_bal_ui_packs"),
      hasPackTotal
        ? text.t("widget_bal_ui_packs_opened")
        : text.t("widget_bal_ui_packs_used_legacy"),
      "var(--bal-blue)",
    ],
    [
      "j_joker",
      readNumber(data, "jokersSold"),
      text.t("widget_bal_ui_sold"),
      text.t("widget_bal_ui_jokers_sold"),
      "var(--bal-orange)",
    ],
  ];
}

function ShopShelf({
  view,
  className,
}: Readonly<{ view: BalatroView; className?: string }>) {
  const { art, text } = view;
  const shelf = shopShelf(view);
  return (
    <div className={cn("bal-shelf", className)}>
      {shelf.map(([id, count, label, full, color]) => (
        <button
          type="button"
          key={id}
          className="bal-it bal-tw"
          aria-label={`${full}: ${text.num(count)}`}
        >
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
        </button>
      ))}
    </div>
  );
}

function ShopMoneyList({ view }: Readonly<{ view: BalatroView }>) {
  const { data, text } = view;
  return (
    <div className="bal-stack bal-spread" style={{ gap: 0 }}>
      {shopMoney(view).map(([label, value, tone]) => (
        <div key={label} className="bal-kv">
          <span>{label}</span>
          <b className={tone}>{value}</b>
        </div>
      ))}
      <div className="bal-kv">
        <span>{text.label("k_reroll")}</span>
        <b className="bal-gr">{text.num(readNumber(data, "rerolls"))}</b>
      </div>
    </div>
  );
}

function renderShop(view: BalatroView) {
  const { size } = view;
  let body: ReactNode;
  if (size.h === 1 && size.w >= 4) {
    body = (
      <div className="bal-line" style={{ alignItems: "center" }}>
        <div style={{ flex: "none" }}>
          <ShopSign view={view} withTip />
        </div>
        {shopMoney(view).map(([label, value, tone]) => (
          <Stat key={label} label={label} value={value} tone={tone} />
        ))}
        <Stat
          label={view.text.label("k_reroll")}
          value={view.text.num(readNumber(view.data, "rerolls"))}
          tone="bal-gr"
        />
      </div>
    );
  } else if (size.h === 1) {
    body = (
      <div className="bal-line" style={{ alignItems: "center" }}>
        <div style={{ flex: "none" }}>
          <ShopSign view={view} withTip />
        </div>
        <ShopMoneyList view={view} />
      </div>
    );
  } else if (size.w >= 3) {
    body = (
      <div className="bal-split" style={{ gridTemplateColumns: "1fr 1.15fr" }}>
        <div className="bal-stack bal-spread">
          <ShopSign view={view} />
          <ShopMoney view={view} />
          <ShopReroll view={view} />
        </div>
        <ShopShelf view={view} className="bal-shelf--grid" />
      </div>
    );
  } else if (size.h === 2) {
    body = (
      <div className="bal-stack bal-fill bal-spread">
        <ShopSign view={view} withTip />
        <ShopMoney view={view} />
        <ShopReroll view={view} />
      </div>
    );
  } else {
    body = (
      <div className="bal-stack bal-fill bal-spread">
        <ShopSign view={view} />
        <ShopMoney view={view} />
        <ShopReroll view={view} />
        <ShopShelf view={view} />
      </div>
    );
  }
  return (
    <Panel variant={size.h === 1 ? "strip" : undefined} className="bal-shop">
      {body}
    </Panel>
  );
}

function ConsumableCard({
  view,
  id,
  count,
  set,
  named,
  note,
  more,
}: Readonly<{
  view: BalatroView;
  id: string;
  count: number;
  set: string;
  named?: boolean;
  note?: string;
  more?: ReactNode;
}>) {
  const { art, text } = view;
  return (
    <div className="bal-cn">
      <button
        type="button"
        className="bal-cn-hit bal-tw"
        aria-label={`${text.name(id)} ×${text.num(count)}`}
      >
        <span className="bal-tp">
          <b>{text.name(id)}</b>
          <span className="bal-pill" style={{ background: SET_COLORS[set] }}>
            {text.set(set)}
          </span>
          {note && <span className="bal-pl">{note}</span>}
        </span>
      </button>
      <span className="bal-cw">
        <CardImg art={art} id={id} />
        <span className="bal-x">×{count}</span>
        {more}
      </span>
      {named && <span className="bal-cname">{text.name(id)}</span>}
    </div>
  );
}

const CONSUMABLE_LIMITS: Record<string, number> = {
  "1x2": 4,
  "2x1": 5,
  "4x1": 6,
  "3x2": 6,
  "2x2": 6,
  "2x3": 6,
};

function renderConsumables(view: BalatroView) {
  const { data, text, size } = view;
  const limit = CONSUMABLE_LIMITS[`${size.w}x${size.h}`] ?? 6;
  const all = readConsumables(data);
  const top = all.slice(0, limit);
  const rest = all.slice(limit);
  const total = readNumber(data, "totalUsed");
  const title = text.t("widget_bal_ui_tarots_planets");
  const subtitle = text.t("widget_bal_ui_consumables_used", { total });
  const strip = size.h === 1;
  const named = size.w >= 3 || size.h >= 3;
  let columns = 3;
  if (size.w === 1) columns = 2;
  else if (size.w >= 3) columns = 6;
  const empty = (
    <div className="bal-ctr bal-lbl bal-fill bal-stat">
      {text.t("widget_bal_ui_none_used_yet")}
    </div>
  );
  let variant: "strip" | "mini" | undefined;
  if (strip) variant = "strip";
  else if (size.w === 1) variant = "mini";
  return (
    <Panel
      variant={variant}
      title={title}
      subtitle={strip ? undefined : subtitle}
    >
      {top.length ? (
        <div
          className={cn("bal-cons bal-fill", {
            "bal-cons--strip": strip,
            "bal-cons--grid": !strip,
            "bal-cons--named": named,
          })}
          style={strip ? undefined : ({ "--cols": columns } as CSSProperties)}
        >
          {top.map((item, index) => (
            <ConsumableCard
              key={item.id}
              view={view}
              id={item.id}
              count={item.count}
              set={item.set}
              named={named}
              note={strip ? subtitle : undefined}
              more={
                rest.length > 0 && index === top.length - 1 ? (
                  <MoreBadge
                    label={`+${rest.length}`}
                    tip={
                      <DetailTip
                        title={subtitle}
                        rows={rest.map((other) => [
                          text.name(other.id),
                          `×${text.num(other.count)}`,
                        ])}
                      />
                    }
                  />
                ) : undefined
              }
            />
          ))}
        </div>
      ) : (
        empty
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

export function BalShopWidget(props: Readonly<WidgetProps>) {
  return <BalatroWidget {...props} type="g_bal_shop" render={renderShop} />;
}

export function BalConsumablesWidget(props: Readonly<WidgetProps>) {
  return (
    <BalatroWidget {...props} type="g_bal_cons" render={renderConsumables} />
  );
}
