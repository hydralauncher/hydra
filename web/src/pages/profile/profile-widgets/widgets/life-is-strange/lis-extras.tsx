import cn from "classnames";
import { readAlyssa, readLisa, type Choice, FIT_TITLE_PX } from "./lis-data";
import { choiceText, otherOutcomes, sceneIndex } from "./lis-lookup";
import { lisWidget, type LisView } from "./lis-widget";
import {
  Art,
  Cover,
  Scratch,
  Tip,
  coverRow,
  spoken,
  tipProps,
} from "./lis-parts";

type Alyssa = NonNullable<ReturnType<typeof readAlyssa>>;
type Lisa = NonNullable<ReturnType<typeof readLisa>>;

const HELPS: [choice: string, helped: string][] = [
  ["E1_3B_MIN_SaveAlyssa", "SaveAlyssa"],
  ["E2_1A_MIN_SaveAlyssa", "AlyssaSaved"],
  ["E3_6B_MIN_WarnAlyssa", "WarnAlyssa_EP03"],
  ["E4_8B_MIN_SaveAlyssa", "HelpedAlyssa"],
  ["E5_5C_MIN_MaxSaveAlyssa", "AlyssaSaved"],
];

const PLANTS = [
  "E1_3C_MIN_WateredPlant",
  "E2_1A_MIN_WateredPlant",
  "E3_1A_MIN_WateredPlant",
];

const DEAD = "PlantDead";
const SCENE_CODE_LENGTH = 5;
const TITLED_WIDTH = 700;
const CARD_ROW_WIDTH = 230;

const find = (choices: Choice[], id: string) =>
  choices.find((choice) => choice.id === id);

function AlyssaCard({
  value,
  view,
}: Readonly<{ value: Alyssa; view: LisView }>) {
  const { z, w, t, data, text } = view;
  const long = z === "3x1";
  const big = long && w >= TITLED_WIDTH;
  const helped = HELPS.filter(
    ([id, outcome]) => find(value.choices, id)?.outcome === outcome
  ).length;
  const sceneOf = (id: string) => {
    const code = id.slice(0, SCENE_CODE_LENGTH);
    const reached = value.scenes.find((scene) => scene.id === code);
    const at = reached
      ? sceneIndex(data, reached)
      : data.scn.findIndex((row) => row[1] === code);
    return text.sc[at] ?? "";
  };
  return (
    <Cover
      back={<Scratch kind={long ? 3 : 2} />}
      shape="row"
      title={t("widget_lis_alyssa")}
      note={t("widget_lis_spoilers_choices")}
    >
      <Scratch kind={big ? 3 : 2} />
      <div className={big ? "lis-hv" : "lis-hd"}>
        <span className="lis-h" data-fit={big ? undefined : FIT_TITLE_PX}>
          {t("widget_lis_alyssa")}
        </span>
        <b className="lis-wob">
          {helped}/{HELPS.length}
        </b>
      </div>
      <div className={cn("lis-strip lis-rov lis-helps", { "lis-titled": big })}>
        {HELPS.map(([id, outcome], i) => {
          const choice = find(value.choices, id);
          const art = data.cho[id]?.[0];
          const title = choice
            ? choiceText(data, text, id, choice.outcome)
            : t("widget_lis_not_reached");
          const episode = text.ept[i] ?? "";
          const notes = choice
            ? [big ? sceneOf(id) : `${sceneOf(id)}, ${episode}`]
            : [];
          return (
            <div
              key={id}
              className={`lis-host${choice ? "" : " lis-no"}`}
              {...tipProps(spoken(title, [], notes), i)}
            >
              <div className="lis-mi">
                {art && <Art id={art} />}
                {big && <small data-fit="12">{episode}</small>}
              </div>
              {choice?.outcome === outcome && <i className="lis-ck" />}
              {!big && <p>{i + 1}</p>}
              <Tip title={title} notes={notes} />
            </div>
          );
        })}
      </div>
    </Cover>
  );
}

function LisaCard({ value, view }: Readonly<{ value: Lisa; view: LisView }>) {
  const { z, w, t, data, text } = view;
  const made = PLANTS.flatMap((id) => find(value.choices, id) ?? []);
  const overwatered = (choice: Choice) =>
    choice.id === PLANTS[2] && choice.outcome === DEAD && value.overwatered;
  const last = made.at(-1);
  const small = z === "1x1";
  const picked = (choice: Choice) =>
    choiceText(data, text, choice.id, choice.outcome);

  const content = () => {
    if (small && last) {
      const title = text.ept[last.episode - 1] ?? "";
      const notes = overwatered(last)
        ? [t("widget_lis_overwatered")]
        : otherOutcomes(data, text, last).map((other, i) =>
            i ? other : `${t("widget_lis_instead")}: ${other}`
          );
      return (
        <>
          <Scratch kind={3} />
          <div
            className={cn("lis-l1 lis-host", {
              "lis-col": w < CARD_ROW_WIDTH,
            })}
            {...tipProps(spoken(`${picked(last)}, ${title}`, [], notes), 0)}
          >
            <div className="lis-mi">
              <Art id={data.cho[last.id][0]} />
            </div>
            <p data-fitb="12">{picked(last)}</p>
            <Tip title={title} notes={notes} />
          </div>
        </>
      );
    }
    return (
      <>
        <Scratch kind={1} />
        <div className="lis-strip lis-rov lis-plants">
          {PLANTS.map((id, i) => {
            const choice = find(value.choices, id);
            const title = text.ept[i] ?? "";
            const art = data.cho[id]?.[0];
            let notes: string[] = [];
            if (!choice) notes = [t("widget_lis_not_reached")];
            else if (overwatered(choice)) notes = [t("widget_lis_overwatered")];
            const watered =
              choice &&
              choice.outcome !== DEAD &&
              data.cho[id]?.[1][0] === choice.outcome;
            return (
              <div
                key={id}
                className={`lis-host${choice ? "" : " lis-no"}`}
                {...tipProps(
                  spoken(
                    choice ? `${picked(choice)}, ${title}` : title,
                    [],
                    notes
                  ),
                  i
                )}
              >
                <div className="lis-mi">{art && <Art id={art} />}</div>
                {watered && <i className="lis-ck" />}
                <p>
                  {choice
                    ? picked(choice)
                    : t("widget_lis_episode", { number: i + 1 })}
                </p>
                <Tip title={title} notes={notes} />
              </div>
            );
          })}
        </div>
      </>
    );
  };

  return (
    <Cover
      back={<Scratch kind={small ? 3 : 1} />}
      shape={coverRow(w)}
      className={small ? undefined : "lis-punched"}
      title={t("widget_lis_lisa")}
      note={t("widget_lis_spoilers_choices")}
    >
      {content()}
    </Cover>
  );
}

export const LisAlyssaWidget = lisWidget({
  type: "g_lis_alyssa",
  read: readAlyssa,
  render: (value, view) => <AlyssaCard value={value} view={view} />,
});

export const LisLisaWidget = lisWidget({
  type: "g_lis_lisa",
  read: readLisa,
  render: (value, view) => <LisaCard value={value} view={view} />,
});
