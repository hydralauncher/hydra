import { useTranslation } from "react-i18next";
import {
  readPowerUps,
  type PowerUp,
  type PowerUpsValue,
} from "./vampire-survivors-data";
import { gameName, uiText } from "./vampire-survivors-names";
import {
  Card,
  Fit,
  Panel,
  Tipped,
  type Surface,
} from "./vampire-survivors-parts";
import {
  vampireSurvivorsWidget,
  type VampireSurvivorsView,
} from "./vampire-survivors-widget";

const MIN_WIDTH = 520;
const FEW = 16;
const TALL_FROM = 500;
const TEN_RANKS = 5;
const PADDING = { x: 40, y: 82 };
const WIDE_FROM = 1000;
const MEDIUM_FROM = 700;
const WIDE_MANY = 21;
const MEDIUM_MANY = 18;

function grid(count: number, { width, height }: Surface) {
  const few = count <= FEW;
  const isTall = height >= TALL_FROM;
  let columns: number;
  if (width >= WIDE_FROM) {
    if (few) columns = 8;
    else columns = count > WIDE_MANY ? 9 : 7;
  } else if (width >= MEDIUM_FROM) {
    if (few) columns = 8;
    else columns = count > MEDIUM_MANY ? 9 : 6;
  } else if (isTall) columns = few ? 4 : 5;
  else columns = few ? 4 : 7;
  const rows = Math.ceil(count / columns);
  const gap = isTall || width >= WIDE_FROM ? 8 : 5;
  const cellWidth = Math.floor(
    (width - PADDING.x - (columns - 1) * gap) / columns
  );
  const cellHeight = Math.min(
    cellWidth * 1.12,
    Math.floor((height - PADDING.y - (rows - 1) * gap) / rows)
  );
  return {
    columns,
    gap,
    cellWidth,
    cellHeight,
    hasNames: width >= MEDIUM_FROM || isTall || few,
    isWide: cellWidth > cellHeight * 1.6,
    isRoomy: width >= MEDIUM_FROM || isTall,
  };
}

function PowerUpCell({
  view,
  power,
  index,
  layout,
}: Readonly<{
  view: VampireSurvivorsView;
  power: PowerUp;
  index: number;
  layout: ReturnType<typeof grid>;
}>) {
  const { i18n } = useTranslation("user_profile");
  const [name, description] = gameName(
    view.names,
    i18n.language,
    "power",
    power.id
  ) ?? [power.id, ""];
  const { cellWidth, cellHeight, hasNames, isWide, isRoomy } = layout;
  const check = Math.max(
    10,
    Math.min(21, Math.floor(Math.min((cellWidth - 18) / 5, cellHeight * 0.15)))
  );
  const iconMax = isWide
    ? 40
    : Math.max(
        36,
        Math.min(
          72,
          Math.floor(
            (cellHeight - 14 - (hasNames ? 24 : 0) - check * 1.6) / 12
          ) * 12
        )
      );
  const fontSize = Math.max(
    14,
    Math.min(
      isRoomy ? 24 : 18,
      (cellWidth - (isWide ? 64 : 14)) / (0.5 * [...name].length)
    )
  );
  const isTen = power.max > TEN_RANKS;
  const checkSize = isTen ? Math.max(8, Math.floor(check * 0.8)) : check;
  const iconSize = isTen && !isWide ? iconMax - checkSize : iconMax;
  const checks = (
    <span className="vs-checks" style={{ width: checkSize * 5 }}>
      {Array.from({ length: power.max }, (_, rank) => (
        <i
          key={rank}
          className={rank < power.ranks ? "vs-check vs-check--on" : "vs-check"}
          style={{ width: checkSize, height: checkSize }}
        />
      ))}
    </span>
  );
  const icon = (
    <span
      className="vs-power__icon"
      style={{
        width: iconSize,
        height: iconSize,
        borderImageWidth: `${iconSize / 6}px`,
      }}
    >
      <Fit
        view={view}
        sheet="icons"
        name={power.icon}
        width={iconSize * 0.7}
        height={iconSize * 0.7}
        max={4}
      />
    </span>
  );
  const label = hasNames ? (
    <span className="vs-cut vs-power__name" style={{ fontSize }}>
      {name}
    </span>
  ) : null;
  return (
    <Tipped
      view={view}
      title={`${name} ${power.ranks}/${power.max}`}
      text={description}
      className={
        power.ranks >= power.max
          ? "vs-power vs-power--max vs-in"
          : "vs-power vs-in"
      }
      style={{ animationDelay: `${index * 18}ms` }}
    >
      {isWide ? (
        <span className="vs-power__row">
          {icon}
          <span className="vs-power__text">
            {label}
            {checks}
          </span>
        </span>
      ) : (
        <>
          {label}
          {icon}
          {checks}
        </>
      )}
    </Tipped>
  );
}

export const VampireSurvivorsPowerUpsWidget =
  vampireSurvivorsWidget<PowerUpsValue>({
    type: "g_vampire_survivors_powerups",
    needsNames: true,
    hasControls: true,
    read: readPowerUps,
    summary: (value, text) =>
      text.t("widget_vampire_survivors_powerups_summary", {
        total: text.number(value.total),
      }),
    render: (value, view) => (
      <Card view={view} minWidth={MIN_WIDTH}>
        {(surface) => <PowerUps view={view} value={value} surface={surface} />}
      </Card>
    ),
  });

function PowerUps({
  view,
  value,
  surface,
}: Readonly<{
  view: VampireSurvivorsView;
  value: PowerUpsValue;
  surface: Surface;
}>) {
  const { i18n } = useTranslation("user_profile");
  const layout = grid(value.powers.length, surface);
  return (
    <Panel
      title={uiText(view.names, i18n.language, "power")}
      className="vs-powerups"
    >
      <div
        className="vs-grid"
        style={{
          gridTemplateColumns: `repeat(${layout.columns}, ${layout.cellWidth}px)`,
          gridAutoRows: layout.cellHeight,
          gap: layout.gap,
        }}
      >
        {value.powers.map((power, index) => (
          <PowerUpCell
            key={power.id}
            view={view}
            power={power}
            index={index}
            layout={layout}
          />
        ))}
      </div>
    </Panel>
  );
}
