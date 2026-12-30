import { useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { readSurvivors, type Survivor } from "./vampire-survivors-data";
import { playTime, shortNumber } from "./vampire-survivors-format";
import { gameName, uiText } from "./vampire-survivors-names";
import {
  Card,
  Cover,
  Fit,
  Line,
  Panel,
  Sprite,
  Tipped,
  Walker,
  ONE_COLUMN_BELOW,
  SHORT_BELOW,
} from "./vampire-survivors-parts";
import {
  vampireSurvivorsWidget,
  type VampireSurvivorsView,
} from "./vampire-survivors-widget";

const FALLBACK_BACKGROUND = "background_forest";
const TALL_MIN_WIDTH = 588;
const ROW_MIN_WIDTH = 588;
const LONG_SHORT_NUMBER = 7;
const NARROW_BELOW = 560;
const LARGE_PORTRAIT = 180;
const MEDIUM_PORTRAIT = 120;
const ARM = { small: 36, medium: 44, large: 60 };

const weaponIcon = (view: VampireSurvivorsView, id: string) => {
  const weapon = view.names.characters[id]?.[0];
  return weapon ? view.names.weapons[weapon] : undefined;
};

function Portrait({
  view,
  survivor,
  width,
  height,
  max,
}: Readonly<{
  view: VampireSurvivorsView;
  survivor: Survivor;
  width: number;
  height: number;
  max: number;
}>) {
  const background =
    view.names.stages[survivor.stage ?? ""]?.[1] ?? FALLBACK_BACKGROUND;
  const weapon = weaponIcon(view, survivor.id);
  let armSize = ARM.small;
  if (width > LARGE_PORTRAIT) armSize = ARM.large;
  else if (width > MEDIUM_PORTRAIT) armSize = ARM.medium;
  return (
    <div className="vs-pane vs-portrait" style={{ width, height }}>
      <div className="vs-pane__bg">
        <Cover
          view={view}
          sheet="bgs"
          name={background}
          width={width}
          height={height}
        />
      </div>
      <Walker
        view={view}
        id={survivor.id}
        skin={survivor.skin}
        width={width - 34}
        height={height - 34}
        max={max}
      />
      {weapon && (
        <span
          className="vs-arm"
          style={{
            width: armSize,
            height: armSize,
            borderImageWidth: `${armSize / 6}px`,
          }}
        >
          <Fit
            view={view}
            sheet="icons"
            name={weapon}
            width={armSize * 0.7}
            height={armSize * 0.7}
            max={4}
          />
        </span>
      )}
    </div>
  );
}

function SurvivorCard({
  view,
  survivors,
}: Readonly<{ view: VampireSurvivorsView; survivors: Survivor[] }>) {
  const { t, i18n: locale } = useTranslation("user_profile");
  const [selected, setSelected] = useState(0);
  const { language } = locale;
  const survivor = survivors[selected] ?? survivors[0];
  const isSingle = view.box.w < ONE_COLUMN_BELOW;
  const isShort = view.box.h < SHORT_BELOW;
  const nameOf = (id: string) =>
    gameName(view.names, language, "char", id) ?? id;
  const weaponName = (id: string) => {
    const weapon = view.names.characters[id]?.[0];
    return weapon
      ? gameName(view.names, language, "weapon", weapon)
      : undefined;
  };
  const items = view.names.items;
  const rows = [
    survivor.kills
      ? [
          "ui_SkullToken",
          uiText(view.names, language, "kills"),
          view.text.number(survivor.kills),
        ]
      : null,
    survivor.minutes
      ? [
          items.OROLOGION,
          uiText(view.names, language, "survived"),
          playTime(language, survivor.minutes),
        ]
      : null,
    [
      items.TREASURE,
      t("widget_vampire_survivors_clears"),
      view.text.number(survivor.clears),
    ],
    survivor.eggs
      ? [
          items.RELIC_GOLDENEGG,
          uiText(view.names, language, "eggs"),
          view.text.number(survivor.eggs),
        ]
      : null,
  ]
    .filter((row): row is string[] => row !== null)
    .slice(0, isShort ? 3 : 4)
    .map(([icon, label, value], index) => (
      <Line
        key={label}
        view={view}
        icon={icon}
        label={label}
        value={value}
        index={index}
      />
    ));

  if (isSingle) {
    let figure: ReactNode = null;
    if (survivor.kills) {
      figure = (
        <span className="vs-row vs-gold">
          <Sprite view={view} sheet="icons" name="ui_SkullToken" />
          {shortNumber(language, survivor.kills)}
        </span>
      );
    } else if (survivor.clears) {
      figure = (
        <span className="vs-row vs-gold">
          <Sprite view={view} sheet="icons" name={items.TREASURE} />×
          {view.text.number(survivor.clears)}
        </span>
      );
    }
    return (
      <Panel className="vs-survivor vs-survivor--single">
        <Portrait
          view={view}
          survivor={survivor}
          width={104}
          height={132}
          max={3}
        />
        <div className="vs-survivor__side">
          <span className="vs-wrap">{nameOf(survivor.id)}</span>
          {figure}
        </div>
      </Panel>
    );
  }

  if (isShort) {
    return (
      <Panel className="vs-survivor vs-survivor--row">
        <Portrait
          view={view}
          survivor={survivor}
          width={140}
          height={140}
          max={3}
        />
        <div className="vs-survivor__col">
          <span className="vs-cut">{nameOf(survivor.id)}</span>
          <div className="vs-rows">{rows}</div>
        </div>
      </Panel>
    );
  }

  return (
    <Panel className="vs-survivor vs-survivor--tall">
      <div className="vs-survivor__top">
        <Portrait
          view={view}
          survivor={survivor}
          width={196}
          height={216}
          max={4}
        />
        <div className="vs-survivor__col">
          <span className="vs-survivor__name">{nameOf(survivor.id)}</span>
          {weaponName(survivor.id) && (
            <span className="vs-cut vs-dim">{weaponName(survivor.id)}</span>
          )}
          <div className="vs-rows">{rows}</div>
        </div>
      </div>
      <div className="vs-selector">
        {survivors.map((entry, index) => {
          const weapon = weaponIcon(view, entry.id);
          let count = "";
          if (entry.kills) count = shortNumber(language, entry.kills);
          else if (entry.clears) count = `×${entry.clears}`;
          return (
            <Tipped
              key={entry.id}
              view={view}
              title={nameOf(entry.id)}
              text={weaponName(entry.id)}
              className={index === selected ? "vs-chr vs-chr--on" : "vs-chr"}
              selected={index === selected}
              onClick={() => setSelected(index)}
            >
              <span className="vs-chr__who">
                <Walker
                  view={view}
                  id={entry.id}
                  skin={entry.skin}
                  width={58}
                  height={46}
                  max={1.99}
                />
              </span>
              {weapon && (
                <span className="vs-chr__weapon">
                  <Fit
                    view={view}
                    sheet="icons"
                    name={weapon}
                    width={20}
                    height={20}
                    max={1}
                  />
                </span>
              )}
              <span
                className={
                  count.length > LONG_SHORT_NUMBER
                    ? "vs-chr__count vs-chr__count--long"
                    : "vs-chr__count"
                }
              >
                {count}
              </span>
            </Tipped>
          );
        })}
      </div>
    </Panel>
  );
}

export const VampireSurvivorsSurvivorWidget = vampireSurvivorsWidget<
  Survivor[]
>({
  type: "g_vampire_survivors_survivor",
  needsNames: true,
  hasControls: true,
  read: readSurvivors,
  summary: ([first], text) =>
    text.t("widget_vampire_survivors_survivor_summary", {
      kills: text.number(first.kills),
    }),
  render: (survivors, view) => {
    let minWidth = 0;
    if (view.box.w >= ONE_COLUMN_BELOW && view.box.w < NARROW_BELOW) {
      minWidth = view.box.h < SHORT_BELOW ? ROW_MIN_WIDTH : TALL_MIN_WIDTH;
    }
    return (
      <Card view={view} minWidth={minWidth}>
        {() => <SurvivorCard view={view} survivors={survivors} />}
      </Card>
    );
  },
});
