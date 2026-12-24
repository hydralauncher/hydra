import { isRecord } from "../slot-game/slot-section";
import { count, orNull, readIds } from "./dave-data";
import { fitGrid } from "./dave-layout";
import { Picture } from "../slot-game/stats-parts";
import {
  Backdrop,
  Frames,
  Label,
  Line,
  Meter,
  PixelIcon,
  SheetCell,
  Tally,
} from "./dave-parts";
import { daveWidget } from "./dave-widget";

const EXPENSES_DELAY_SECONDS = 0.2;
const BANCHO_LOOP_SECONDS = 1.2;
const TOP_GRADE = 5;
const STAFF_CELL = { w: 96, h: 91 };
const STAFF_HEAD_PX = 108;
const DISH = { w: 116, gap: 10 };

export const DaveProfitWidget = daveWidget({
  type: "g_dave_profit",
  read: (data) => {
    const days = count(data.businessDays);
    const sales = count(data.sales);
    const expenses = count(data.expenses);
    return days && sales
      ? { days, sales, expenses, profit: sales - expenses }
      : null;
  },
  summary: ({ profit, days, sales, expenses }, { t, number }) =>
    [
      t("widget_dave_profit_summary", {
        count: days,
        profit: number(profit),
        days: number(days),
      }),
      `${t("widget_dave_sales")}: ${number(sales)}.`,
      `${t("widget_dave_expenses")}: ${number(expenses)}.`,
      `${t("widget_dave_per_night")}: ${number(Math.round(profit / days))}.`,
    ].join(" "),
  render: ({ days, sales, expenses, profit }, view) => {
    const { t, number } = view.text;
    const width = view.box.w - 56;
    const most = Math.max(sales, expenses);
    return (
      <>
        <Backdrop view={view} id="ui/paper" className="dave-stretch" />
        <div className="dave-profit">
          <Label width={width} size={28}>
            {t("widget_dave_profit_title")}
          </Label>
          <Line
            width={width}
            size={104}
            className={profit < 0 ? "dave-profit__loss" : "dave-profit__gain"}
          >
            {number(profit)}
          </Line>
          <Line width={width} size={22}>
            {t("widget_dave_profit_days", { count: days, days: number(days) })}
          </Line>
          <hr />
          <div className="dave-profit__row dave-profit__gain">
            <Line width={width * 0.45} size={24}>
              {t("widget_dave_sales")}
            </Line>
            <Line width={width * 0.45} size={28}>
              {number(sales)}
            </Line>
            <Meter share={sales / most} />
          </div>
          <div className="dave-profit__row dave-profit__loss">
            <Line width={width * 0.45} size={24}>
              {t("widget_dave_expenses")}
            </Line>
            <Line width={width * 0.45} size={28}>
              {number(expenses)}
            </Line>
            <Meter share={expenses / most} wait={EXPENSES_DELAY_SECONDS} />
          </div>
          <div className="dave-profit__night">
            <Picture
              view={view}
              id="ui/coin"
              className="dave-pixels dave-coin"
            />
            <Line width={(width - 150) * 0.44} size={26} wraps>
              {t("widget_dave_per_night")}
            </Line>
            <Line width={(width - 150) * 0.56} size={46}>
              {number(Math.round(profit / days))}
            </Line>
          </div>
        </div>
      </>
    );
  },
});

export const DaveNightWidget = daveWidget({
  type: "g_dave_night",
  read: (data) => orNull(count(data.bestDaySales)),
  summary: (sales, { t, number }) =>
    t("widget_dave_night_summary", { sales: number(sales) }),
  render: (sales, view) => {
    const { box, isWide, text } = view;
    const width = box.w - (isWide ? 200 : 128) - 24;
    return (
      <>
        <Backdrop view={view} id="ui/night" />
        <div className="dave-night">
          <Label width={width} size={26}>
            {text.t("widget_dave_best_night")}
          </Label>
          <div className="dave-night__sales">
            <Picture
              view={view}
              id="ui/coin"
              className="dave-pixels dave-coin"
            />
            <Line width={width - 84} size={76} className="dave-hero">
              {text.number(sales)}
            </Line>
          </div>
          <Line
            width={width}
            size={isWide ? 19 : 16}
            wraps={!isWide}
            className="dave-night__note"
          >
            {text.t("widget_dave_night_note")}
          </Line>
        </div>
        <Frames
          view={view}
          id="sheet/bancho"
          count={3}
          scale={isWide ? 2 : 1.5}
          seconds={BANCHO_LOOP_SECONDS}
          className="dave-night__bancho"
        />
      </>
    );
  },
});

export const DaveRankWidget = daveWidget({
  type: "g_dave_rank",
  read: (data) => {
    const { grade } = data;
    return typeof grade === "number" && grade >= 0
      ? {
          grade: Math.min(Math.floor(grade), TOP_GRADE),
          followers: orNull(count(data.followers)),
        }
      : null;
  },
  summary: ({ grade, followers }, { t, number }) =>
    [
      t("widget_dave_rank_summary", { rank: t(`widget_dave_rank_${grade}`) }),
      followers &&
        t("widget_dave_followers_summary", { followers: number(followers) }),
    ]
      .filter(Boolean)
      .join(" "),
  render: ({ grade, followers }, view) => {
    const { box, isSmall, text } = view;
    const rank = text.t(`widget_dave_rank_${grade}`);
    const hatWidth = isSmall ? 112 : Math.min(260, box.w * 0.46);
    const width = isSmall ? 142 : box.w - hatWidth - 44;
    return (
      <>
        <Backdrop view={view} id="ui/cooksta" />
        <div className="dave-rank">
          <PixelIcon
            view={view}
            id={`ui/${isSmall ? "hat-small" : "hat"}-${grade}`}
            width={hatWidth}
            height={isSmall ? 130 : 300}
            maxScale={1}
            className="dave-rank__hat"
          />
          <div className="dave-rank__text">
            <Label width={width} size={isSmall ? 30 : 50}>
              {rank}
            </Label>
            <Line width={width} size={isSmall ? 20 : 22}>
              {text.t("widget_dave_cooksta_rank")}
            </Line>
            {!isSmall && followers && (
              <>
                <Line width={width} size={70} className="dave-rank__followers">
                  {text.number(followers)}
                </Line>
                <span className="dave-rank__like">
                  <Picture view={view} id="ui/like" />
                  <Line width={width - 34} size={22}>
                    {text.t("widget_dave_followers", { count: followers })}
                  </Line>
                </span>
              </>
            )}
          </div>
        </div>
      </>
    );
  },
});

export const DaveStaffWidget = daveWidget({
  type: "g_dave_staff",
  needsNames: true,
  read: (data, names) => {
    const ids = readIds(data.ids);
    const staff = names.staff.map((id, column) => ({
      column,
      isLit: ids.has(id),
    }));
    const total = staff.filter((member) => member.isLit).length;
    if (!total) return null;
    return {
      total,
      staff: staff.sort((a, b) => Number(b.isLit) - Number(a.isLit)),
    };
  },
  summary: ({ total, staff }, { t }) =>
    t("widget_dave_staff_summary", { total, all: staff.length }),
  render: ({ total, staff }, view) => {
    const { box, text } = view;
    const { columns, scale } = fitGrid(
      staff.length,
      STAFF_CELL,
      { x: 14, y: 14 },
      { w: box.w - 32, h: box.h - STAFF_HEAD_PX - 20 }
    );
    const figure = text.number(total);
    const figureWidth = 54 * figure.length;
    const width = box.w - figureWidth - 60;
    return (
      <div className="dave-staff">
        <div className="dave-staff__head" style={{ height: STAFF_HEAD_PX }}>
          <Line width={figureWidth} size={92} className="dave-hero">
            {figure}
          </Line>
          <div>
            <Label width={width} size={32}>
              {text.t("widget_dave_staff_at_20")}
            </Label>
            <Line width={width} size={21} className="dave-staff__note">
              {text.t("widget_dave_of_hires", { total: staff.length })}
            </Line>
          </div>
        </div>
        <div
          className="dave-staff__grid"
          style={{ gridTemplateColumns: `repeat(${columns}, max-content)` }}
        >
          {staff.map(({ column, isLit }) => (
            <span
              key={column}
              className={isLit ? "dave-hire dave-hire--maxed" : "dave-hire"}
            >
              <SheetCell
                view={view}
                id="sheet/staff"
                columns={staff.length}
                column={column}
                isLit={isLit}
                scale={scale}
              />
            </span>
          ))}
        </div>
      </div>
    );
  },
});

export const DaveDishesWidget = daveWidget({
  type: "g_dave_dishes",
  needsNames: true,
  read: (data, names) => {
    const ids = [...readIds(data.ids)];
    if (!ids.length) return null;
    const priceOf = (id: number) => names.dishes[id]?.[1] ?? 0;
    return ids.sort((a, b) => priceOf(b) - priceOf(a));
  },
  summary: (ids, { t, number }) =>
    t("widget_dave_dishes_summary", {
      count: ids.length,
      total: number(ids.length),
    }),
  render: (ids, view) => {
    const { box, isWide, art, text } = view;
    const width = isWide ? 218 : 112;
    const room = Math.max(
      1,
      Math.floor((box.w - width - 4) / (DISH.w + DISH.gap))
    );
    return (
      <div className="dave-shelf">
        <Tally
          width={width}
          size={96}
          wraps={!isWide}
          figure={text.number(ids.length)}
          label={text.t("widget_dave_maxed_dishes", { count: ids.length })}
        />
        <div className="dave-dishes">
          {ids
            .filter((id) => art.item(`dish/${id}`))
            .slice(0, room)
            .map((id) => (
              <span
                key={id}
                className="dave-dishes__dish"
                style={{ width: DISH.w }}
              >
                <PixelIcon
                  view={view}
                  id={`dish/${id}`}
                  width={104}
                  height={88}
                />
                <span className="dave-line">
                  {text.t("widget_dave_level", { level: 10 })}
                </span>
              </span>
            ))}
        </div>
      </div>
    );
  },
});

export const DaveTasteWidget = daveWidget({
  type: "g_dave_taste",
  needsNames: true,
  read: (data, names) => {
    const taste = count(data.taste);
    const id = count(data.recipeId);
    const dish = isRecord(names.dishes) ? names.dishes[id] : undefined;
    return taste && id ? { taste, id, name: dish?.[0] ?? "" } : null;
  },
  summary: ({ taste, name }, { t, number }) =>
    t("widget_dave_taste_summary", { taste: number(taste), name }),
  render: ({ taste, id, name }, view) => (
    <div className="dave-taste">
      <div className="dave-taste__dish">
        <PixelIcon
          view={view}
          id={`dish/${id}`}
          width={118}
          height={104}
          maxScale={3}
        />
        <div>
          <Line width={118} size={60} className="dave-taste__score">
            {view.text.number(taste)}
          </Line>
          <Label width={118} size={20}>
            {view.text.t("widget_dave_best_taste")}
          </Label>
        </div>
      </div>
      <Line width={view.box.w - 24} size={19}>
        {name}
      </Line>
    </div>
  ),
});
