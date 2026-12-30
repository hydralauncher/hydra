import {
  readChoices,
  type Choice,
  FINAL_EPISODE,
  FIT_TITLE_PX,
  WIDE_BOOK,
} from "./lis-data";
import { choiceText, otherOutcomes } from "./lis-lookup";
import { lisWidget, useLisView, type LisView } from "./lis-widget";
import {
  Art,
  Book,
  Cover,
  Empty,
  Fade,
  Leaf,
  Nav,
  Scratch,
  Tip,
  spoken,
  tipProps,
  usePage,
} from "./lis-parts";

type Choices = NonNullable<ReturnType<typeof readChoices>>;

const FINAL = "E5_MAJ_1";
const SAVED_CHLOE = "SavedChloe";
const CHLOE_ART = "M_E5_7A_SaveChloe";
const TOWN_ART = "M_E5_7A_SaveTown";
const FINAL_OPTION_PX = 18;
const SQUARE_ROWS = 4;
const SQUARE_MAJORS_ONLY = 3;

const useChoiceArt = () => {
  const { data } = useLisView();
  return (choice: Choice) => {
    if (choice.id !== FINAL) return data.cho[choice.id][0];
    return choice.outcome === SAVED_CHLOE ? CHLOE_ART : TOWN_ART;
  };
};

function Options({
  choice,
  size,
}: Readonly<{ choice: Choice; size?: number }>) {
  const { data, text } = useLisView();
  return (
    <ul className="lis-opts" style={size ? { fontSize: size } : undefined}>
      {data.cho[choice.id][1].map((outcome) => (
        <li
          key={outcome}
          className={outcome === choice.outcome ? "lis-y" : undefined}
        >
          {choiceText(data, text, choice.id, outcome)}
        </li>
      ))}
    </ul>
  );
}

function useOthers() {
  const { data, text, t } = useLisView();
  return (choice: Choice) => {
    const others = otherOutcomes(data, text, choice);
    return others.length ? [`${t("widget_lis_instead")}:`, ...others] : [];
  };
}

function Last({ choice }: Readonly<{ choice: Choice }>) {
  const { z, data, text } = useLisView();
  const art = useChoiceArt();
  const others = useOthers();
  const title = text.ept[choice.episode - 1] ?? "";
  const picked = choiceText(data, text, choice.id, choice.outcome);
  if (z === "1x1") {
    const notes = others(choice);
    return (
      <>
        <Scratch kind={3} />
        <div
          className="lis-lone lis-host"
          {...tipProps(spoken(`${picked}, ${title}`, [], notes), 0)}
        >
          <Art id={art(choice)} />
          <span>{picked}</span>
          <Tip title={title} notes={notes} />
        </div>
      </>
    );
  }
  const saved = choice.outcome === SAVED_CHLOE;
  return (
    <>
      <Scratch kind={3} />
      <div className="lis-last">
        {choice.id === FINAL ? (
          <div className="lis-two">
            <Art id={CHLOE_ART} className={saved ? undefined : "lis-n"} />
            <Art id={TOWN_ART} className={saved ? "lis-n" : undefined} />
          </div>
        ) : (
          <Art id={art(choice)} />
        )}
        <div>
          <span className="lis-h" data-fit={FIT_TITLE_PX}>
            {title}
          </span>
          <Options choice={choice} />
        </div>
      </div>
    </>
  );
}

function Book4x2({
  episode,
  majors,
}: Readonly<{ episode: number; majors: Choice[] }>) {
  const { data, text } = useLisView();
  const art = useChoiceArt();
  const final = episode === FINAL_EPISODE && majors.length > 0;
  if (!final) {
    return (
      <div className="lis-cgrid">
        {majors.map((choice) => (
          <div key={choice.id} className="lis-maj">
            <Art id={art(choice)} />
            <Options choice={choice} />
          </div>
        ))}
      </div>
    );
  }
  const picked = majors.find((choice) => choice.id === FINAL);
  return (
    <div className="lis-fin">
      {data.cho[FINAL][1].map((outcome) => {
        const chosen = picked?.outcome === outcome;
        return (
          <div key={outcome}>
            <Art
              id={outcome === SAVED_CHLOE ? CHLOE_ART : TOWN_ART}
              className={chosen ? "lis-p" : "lis-p lis-off"}
            />
            <ul className="lis-opts" style={{ fontSize: FINAL_OPTION_PX }}>
              <li className={chosen ? "lis-y" : undefined}>
                {choiceText(data, text, FINAL, outcome)}
              </li>
            </ul>
          </div>
        );
      })}
    </div>
  );
}

function Episodes({ choices }: Readonly<{ choices: Choice[] }>) {
  const { z, t, data, text } = useLisView();
  const art = useChoiceArt();
  const others = useOthers();
  const episodes = [...new Set(choices.map((choice) => choice.episode))].sort(
    (a, b) => a - b
  );
  const [index, go] = usePage(episodes.length - 1, episodes.length);
  const episode = episodes[index];
  const mine = choices.filter((choice) => choice.episode === episode);
  const majors = mine.filter((choice) => choice.kind === "major");
  const minors = mine.filter((choice) => choice.kind !== "major");
  const picked = (choice: Choice) =>
    choiceText(data, text, choice.id, choice.outcome);
  const title = text.ept[episode - 1] ?? "";

  const row = (choice: Choice, i: number, minor: boolean) => {
    const notes = others(choice);
    return (
      <div
        key={choice.id}
        className="lis-host"
        {...tipProps(spoken(picked(choice), [], notes), i)}
      >
        <Art id={art(choice)} className={minor ? "lis-small" : undefined} />
        <span>{picked(choice)}</span>
        <Tip notes={notes} />
      </div>
    );
  };

  return (
    <>
      <Fade id={`${episode}`}>
        {z === "2x2" ? <Leaf /> : <Book {...WIDE_BOOK} seed={6} />}
        <div className="lis-sc-t">{title}</div>
        {z === "2x2" ? (
          <div
            className={`lis-clist lis-rov${majors.length < SQUARE_ROWS ? " lis-few" : ""}`}
          >
            {majors.map((choice, i) => row(choice, i, false))}
            {majors.length < SQUARE_MAJORS_ONLY &&
              minors
                .slice(0, SQUARE_ROWS - majors.length)
                .map((choice, i) => row(choice, majors.length + i, true))}
          </div>
        ) : (
          <>
            <Book4x2 episode={episode} majors={majors} />
            <div className="lis-mins lis-rov">
              {minors.map((choice, i) => {
                const notes = others(choice);
                return (
                  <span
                    key={choice.id}
                    className="lis-host"
                    {...tipProps(spoken(picked(choice), [], notes), i)}
                  >
                    <Art id={art(choice)} />
                    <Tip title={picked(choice)} notes={notes} />
                  </span>
                );
              })}
            </div>
          </>
        )}
      </Fade>
      <Nav
        index={index}
        length={episodes.length}
        label={t("widget_lis_episode", { number: episode })}
        onGo={go}
      />
    </>
  );
}

function ChoicesCard({
  value,
  view,
}: Readonly<{ value: Choices; view: LisView }>) {
  const { z, t, data, text } = view;
  const order = Object.keys(data.cho);
  const choices = value.choices
    .filter((choice) => data.cho[choice.id]?.[1].includes(choice.outcome))
    .sort((a, b) => order.indexOf(a.id) - order.indexOf(b.id));
  const lastMajor = choices.findLast((choice) => choice.kind === "major");
  const short = z === "2x1" || z === "1x1";
  if (!choices.length || (short && !lastMajor)) return <Empty />;

  let back = <Scratch kind={3} />;
  if (z === "4x2") back = <Book {...WIDE_BOOK} seed={6} />;
  if (z === "2x2") back = <Leaf />;
  return (
    <Cover
      back={back}
      title={text.cons}
      note={t("widget_lis_spoilers_choices")}
    >
      {short && lastMajor ? (
        <Last choice={lastMajor} />
      ) : (
        <Episodes choices={choices} />
      )}
    </Cover>
  );
}

export const LisChoicesWidget = lisWidget({
  type: "g_lis_choices",
  read: readChoices,
  render: (value, view) => <ChoicesCard value={value} view={view} />,
});
