import { useTranslation } from "react-i18next";
import { readStages, type StageRow } from "./vampire-survivors-data";
import { playTime } from "./vampire-survivors-format";
import { gameName, uiText } from "./vampire-survivors-names";
import {
  Card,
  Cover,
  Panel,
  Sprite,
  Tipped,
  type Surface,
  ONE_COLUMN_BELOW,
} from "./vampire-survivors-parts";
import {
  vampireSurvivorsWidget,
  type VampireSurvivorsView,
} from "./vampire-survivors-widget";

const MIN_WIDTH = 520;
const WIDE_WIDTH = 1000;
const THUMB_WIDTH = 156;

function Stat({
  view,
  stage,
}: Readonly<{ view: VampireSurvivorsView; stage: StageRow }>) {
  const { i18n } = useTranslation("user_profile");
  return (
    <>
      {stage.minutes > 0 && (
        <span className="vs-gold">
          {playTime(i18n.language, stage.minutes)}
        </span>
      )}
      <span className="vs-row vs-stat__clears">
        <Sprite
          view={view}
          sheet="icons"
          name={view.names.items.TREASURE}
          zoom={1}
        />
        ×{view.text.number(stage.clears)}
      </span>
    </>
  );
}

function TopStage({
  view,
  stage,
  surface,
}: Readonly<{
  view: VampireSurvivorsView;
  stage: StageRow;
  surface: Surface;
}>) {
  const { i18n } = useTranslation("user_profile");
  return (
    <div className="vs-top-stage">
      <Cover
        view={view}
        sheet="stages"
        name={view.names.stages[stage.id][0]}
        width={surface.width}
        height={surface.height}
        inset={5}
      />
      <div className="vs-shade">
        <div className="vs-cut">
          {gameName(view.names, i18n.language, "stage", stage.id)}
        </div>
        <div className="vs-row">
          <Stat view={view} stage={stage} />
        </div>
      </div>
    </div>
  );
}

function StageGrid({
  view,
  stages,
  surface,
}: Readonly<{
  view: VampireSurvivorsView;
  stages: StageRow[];
  surface: Surface;
}>) {
  const { t, i18n } = useTranslation("user_profile");
  const perRow = surface.width >= WIDE_WIDTH ? 6 : 3;
  const shown = stages.slice(0, perRow * 2);
  const thumb = (surface.width - 36 - (perRow - 1) * 10) / perRow;
  const zoom = Math.min(thumb / THUMB_WIDTH, 1.04);
  return (
    <Panel
      title={uiText(view.names, i18n.language, "stages")}
      className="vs-stages"
    >
      <div
        className="vs-grid vs-stages__grid"
        style={{
          gridTemplateColumns: `repeat(${Math.min(perRow, shown.length)}, ${THUMB_WIDTH * zoom}px)`,
        }}
      >
        {shown.map((stage, index) => {
          const name =
            gameName(view.names, i18n.language, "stage", stage.id) ?? stage.id;
          const detail = [
            stage.runs
              ? t("widget_vampire_survivors_runs_count", {
                  total: view.text.number(stage.runs),
                })
              : "",
            t("widget_vampire_survivors_clears_count", {
              total: view.text.number(stage.clears),
            }),
            stage.hyper ? uiText(view.names, i18n.language, "hyper") : "",
          ]
            .filter(Boolean)
            .join(" · ");
          return (
            <Tipped
              key={stage.id}
              view={view}
              title={name}
              text={detail}
              className="vs-stage vs-in"
              style={{ animationDelay: `${index * 40}ms` }}
            >
              <Sprite
                view={view}
                sheet="stages"
                name={view.names.stages[stage.id][0]}
                zoom={zoom}
              />
              <span className="vs-cut vs-stage__name">{name}</span>
              <span className="vs-row vs-stage__stat">
                <Stat view={view} stage={stage} />
              </span>
            </Tipped>
          );
        })}
      </div>
    </Panel>
  );
}

export const VampireSurvivorsStagesWidget = vampireSurvivorsWidget<StageRow[]>({
  type: "g_vampire_survivors_stages",
  needsNames: true,
  hasControls: true,
  read: readStages,
  summary: (stages, text) =>
    text.t("widget_vampire_survivors_stages_summary", {
      total: text.number(stages.length),
    }),
  render: (stages, view) => {
    const isSingle = view.box.w < ONE_COLUMN_BELOW;
    return (
      <Card view={view} minWidth={isSingle ? 0 : MIN_WIDTH}>
        {(surface) =>
          isSingle ? (
            <TopStage view={view} stage={stages[0]} surface={surface} />
          ) : (
            <StageGrid view={view} stages={stages} surface={surface} />
          )
        }
      </Card>
    );
  },
});
