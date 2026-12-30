import { useState } from "react";
import { useTranslation } from "react-i18next";
import { readBestiary, type Enemy } from "./vampire-survivors-data";
import { shortNumber } from "./vampire-survivors-format";
import { gameName, uiText } from "./vampire-survivors-names";
import {
  Card,
  Cover,
  Fit,
  Panel,
  Sprite,
  Tipped,
  SHORT_BELOW,
} from "./vampire-survivors-parts";
import {
  vampireSurvivorsWidget,
  type VampireSurvivorsView,
} from "./vampire-survivors-widget";

const ROW_COUNT = 5;
const ROW_MIN_WIDTH = 420;
const GRID_MIN_WIDTH = 520;
const WIDE_GRID_WIDTH = 780;
const COLUMNS = { narrow: 4, wide: 8 };
const ROWS = 4;
const DETAIL_WIDTH = 236;
const FALLBACK_BACKGROUND = "background_forest";

function BestiaryRow({
  view,
  enemies,
}: Readonly<{ view: VampireSurvivorsView; enemies: Enemy[] }>) {
  const { i18n } = useTranslation("user_profile");
  return (
    <Panel className="vs-bestiary-row">
      <div className="vs-bestiary-row__grid">
        {enemies.slice(0, ROW_COUNT).map((enemy, index) => (
          <Tipped
            key={enemy.id}
            view={view}
            title={
              gameName(view.names, i18n.language, "enemy", enemy.id) ?? enemy.id
            }
            text={view.text.number(enemy.kills)}
            className="vs-frame vs-frame--lit vs-bestiary-row__cell vs-in"
            style={{ animationDelay: `${index * 45}ms` }}
          >
            <span className="vs-bestiary-row__art">
              <Fit
                view={view}
                sheet="enemies"
                name={enemy.sprite}
                width={84}
                height={80}
                max={3}
              />
            </span>
            <span className="vs-gold">
              {shortNumber(i18n.language, enemy.kills)}
            </span>
          </Tipped>
        ))}
      </div>
    </Panel>
  );
}

function BestiaryGrid({
  view,
  enemies,
  width,
}: Readonly<{
  view: VampireSurvivorsView;
  enemies: Enemy[];
  width: number;
}>) {
  const { i18n } = useTranslation("user_profile");
  const [selected, setSelected] = useState(0);
  const columns = width >= WIDE_GRID_WIDTH ? COLUMNS.wide : COLUMNS.narrow;
  const shown = enemies.slice(0, columns * ROWS);
  const enemy = shown[selected] ?? shown[0];
  const nameOf = (id: string) =>
    gameName(view.names, i18n.language, "enemy", id) ?? id;
  const background = view.names.stages[enemy.stage]?.[1] ?? FALLBACK_BACKGROUND;
  return (
    <Panel
      title={uiText(view.names, i18n.language, "bestiary")}
      className="vs-bestiary"
    >
      <div className="vs-bestiary__body">
        <div
          className="vs-bestiary__grid"
          style={{
            gridTemplate: `repeat(${ROWS}, 1fr) / repeat(${columns}, 1fr)`,
          }}
        >
          {shown.map((entry, index) => (
            <Tipped
              key={entry.id}
              view={view}
              title={nameOf(entry.id)}
              text={view.text.number(entry.kills)}
              className={
                index === selected
                  ? "vs-frame vs-frame--gold"
                  : "vs-frame vs-frame--lit"
              }
              selected={index === selected}
              onClick={() => setSelected(index)}
            >
              <Fit
                view={view}
                sheet="enemies"
                name={entry.sprite}
                width={50}
                height={50}
                max={2}
              />
            </Tipped>
          ))}
        </div>
        <div className="vs-bestiary__detail" style={{ width: DETAIL_WIDTH }}>
          <div className="vs-pane vs-bestiary__art">
            <div className="vs-pane__bg">
              <Cover
                view={view}
                sheet="bgs"
                name={background}
                width={DETAIL_WIDTH}
                height={200}
              />
            </div>
            <Fit
              view={view}
              sheet="enemies"
              name={enemy.sprite}
              width={DETAIL_WIDTH - 50}
              height={150}
              max={4}
            />
          </div>
          <span className="vs-center vs-cut">{nameOf(enemy.id)}</span>
          <span className="vs-row vs-center">
            <Sprite view={view} sheet="icons" name="ui_SkullToken" />
            <span className="vs-gold vs-big">
              {view.text.number(enemy.kills)}
            </span>
          </span>
        </div>
      </div>
    </Panel>
  );
}

export const VampireSurvivorsBestiaryWidget = vampireSurvivorsWidget<Enemy[]>({
  type: "g_vampire_survivors_bestiary",
  needsNames: true,
  hasControls: true,
  read: readBestiary,
  summary: ([first], text) =>
    text.t("widget_vampire_survivors_bestiary_summary", {
      kills: text.number(first.kills),
    }),
  render: (enemies, view) => {
    const isShort = view.box.h < SHORT_BELOW;
    return (
      <Card view={view} minWidth={isShort ? ROW_MIN_WIDTH : GRID_MIN_WIDTH}>
        {({ width }) =>
          isShort ? (
            <BestiaryRow view={view} enemies={enemies} />
          ) : (
            <BestiaryGrid view={view} enemies={enemies} width={width} />
          )
        }
      </Card>
    );
  },
});
