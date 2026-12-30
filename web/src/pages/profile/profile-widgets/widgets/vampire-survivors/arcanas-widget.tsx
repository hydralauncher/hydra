import { useTranslation } from "react-i18next";
import { readArcanas, type ArcanasValue } from "./vampire-survivors-data";
import { gameName, uiText } from "./vampire-survivors-names";
import {
  Card,
  packBoxes,
  Panel,
  Sprite,
  Tipped,
  type Surface,
} from "./vampire-survivors-parts";
import {
  vampireSurvivorsWidget,
  type VampireSurvivorsView,
} from "./vampire-survivors-widget";

const MIN_WIDTH = 420;
const CARD = { width: 58, height: 82 };
const DARKANA_START = 22;

function Arcanas({
  view,
  value,
  surface,
}: Readonly<{
  view: VampireSurvivorsView;
  value: ArcanasValue;
  surface: Surface;
}>) {
  const { i18n } = useTranslation("user_profile");
  const { columns, size } = packBoxes(
    value.cards.length,
    surface.width - 36,
    surface.height - 70,
    4,
    30,
    104,
    CARD.height / CARD.width
  );
  return (
    <Panel
      title={uiText(view.names, i18n.language, "arcana")}
      className="vs-arcanas"
    >
      <div
        className="vs-grid"
        style={{
          gridTemplateColumns: `repeat(${columns}, ${size}px)`,
          gap: 4,
        }}
      >
        {value.cards.map((card, index) => {
          const [name, description] = gameName(
            view.names,
            i18n.language,
            "arcana",
            String(card.number)
          ) ?? [String(card.number), ""];
          let sprite = card.sprite;
          if (!card.isFound) {
            sprite = card.number < DARKANA_START ? "back" : "darkBack";
          }
          return (
            <Tipped
              key={card.number}
              view={view}
              title={card.isFound ? name : "?"}
              text={
                card.isFound
                  ? description
                  : uiText(view.names, i18n.language, "missing")
              }
              className="vs-in"
              style={{ animationDelay: `${index * 14}ms` }}
            >
              <Sprite
                view={view}
                sheet="arcana"
                name={sprite}
                zoom={size / CARD.width}
                className={card.isFound ? "vs-smooth" : "vs-smooth vs-missing"}
              />
            </Tipped>
          );
        })}
      </div>
    </Panel>
  );
}

export const VampireSurvivorsArcanasWidget =
  vampireSurvivorsWidget<ArcanasValue>({
    type: "g_vampire_survivors_arcanas",
    needsNames: true,
    hasControls: true,
    read: readArcanas,
    summary: (value, text) =>
      text.t("widget_vampire_survivors_arcanas_summary", {
        total: text.number(value.found),
      }),
    render: (value, view) => (
      <Card view={view} minWidth={MIN_WIDTH}>
        {(surface) => <Arcanas view={view} value={value} surface={surface} />}
      </Card>
    ),
  });
