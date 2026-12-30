import type { CSSProperties } from "react";
import cn from "classnames";
import {
  readChoices,
  type Choice,
  FINAL_EPISODE,
  FIT_TITLE_PX,
} from "./lis-data";
import { choiceText, otherOutcomes } from "./lis-lookup";
import { choicesDesk, isTall, isWide, noteWidth } from "./lis-geometry";
import { lisWidget, useLisView, type LisView } from "./lis-widget";
import {
  Art,
  Book,
  BookStand,
  Cover,
  Empty,
  Fade,
  Leaf,
  Nav,
  Scratch,
  Tip,
  coverRow,
  spoken,
  tipProps,
  usePage,
} from "./lis-parts";

type Choices = NonNullable<ReturnType<typeof readChoices>>;

const FINAL = "E5_MAJ_1";
const SAVED_CHLOE = "SavedChloe";
const CHLOE_ART = "M_E5_7A_SaveChloe";
const TOWN_ART = "M_E5_7A_SaveTown";
const LONE_ROW_WIDTH = 230;
const LARGE_LAST_WIDTH = 480;
const CAPTIONS_WIDTH = 330;
const WIDE_CAPTIONS_WIDTH = 440;
const THUMBS_WIDTH = 120;
const SHEET_TUCK_PX = 26;
const MIN_CAPTION_ROWS = 4;
const GRID_CELLS = 6;
const FEW_MAJORS = 4;
const LIST_ROWS = { few: 4, many: 5 };
const LIST_MAJORS_ONLY = 3;

const useChoiceArt = () => {
  const { data } = useLisView();
  return (choice: Choice) => {
    if (choice.id !== FINAL) return data.cho[choice.id][0];
    return choice.outcome === SAVED_CHLOE ? CHLOE_ART : TOWN_ART;
  };
};

function Options({ choice }: Readonly<{ choice: Choice }>) {
  const { data, text } = useLisView();
  return (
    <ul className="lis-opts">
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
  const { z, w, data, text } = useLisView();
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
          className={cn("lis-lone lis-host", {
            "lis-col": w < LONE_ROW_WIDTH,
          })}
          {...tipProps(spoken(`${picked}, ${title}`, [], notes), 0)}
        >
          <Art id={art(choice)} />
          <span data-fitb="12">{picked}</span>
          <Tip title={title} notes={notes} />
        </div>
      </>
    );
  }
  const saved = choice.outcome === SAVED_CHLOE;
  return (
    <>
      <Scratch kind={3} />
      <div className={cn("lis-last", { "lis-small": w < LARGE_LAST_WIDTH })}>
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

function Majors({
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
            <ul className="lis-opts">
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
  const { z, w, t, data, text } = useLisView();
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

  const label = t("widget_lis_episode", { number: episode });
  const heading = <div className="lis-sc-t">{title}</div>;
  const nav = (
    <Nav index={index} length={episodes.length} label={label} onGo={go} />
  );

  if (z === "2x2" || !isWide(w)) {
    const wide = isWide(w);
    const few = majors.length < FEW_MAJORS;
    const listRows = few ? LIST_ROWS.few : LIST_ROWS.many;
    const cells = wide ? GRID_CELLS : listRows;
    const big = majors.slice(0, cells);
    const small =
      wide || majors.length < LIST_MAJORS_ONLY
        ? minors.slice(0, cells - big.length)
        : [];
    return (
      <>
        <Leaf />
        <Fade id={`${episode}`}>
          {heading}
          <div
            className={cn("lis-clist lis-rov", {
              "lis-c2": wide,
              "lis-few": few,
            })}
          >
            {[...big, ...small].map((choice, i) => {
              const notes = others(choice);
              return (
                <div
                  key={choice.id}
                  className="lis-host"
                  {...tipProps(spoken(picked(choice), [], notes), i)}
                >
                  <Art
                    id={art(choice)}
                    className={i < big.length ? undefined : "lis-mn"}
                  />
                  <span data-fitb="12">{picked(choice)}</span>
                  <Tip notes={notes} />
                </div>
              );
            })}
          </div>
        </Fade>
        {nav}
      </>
    );
  }

  const desk = choicesDesk(w);
  const room = noteWidth(w, desk);
  const captioned = room >= CAPTIONS_WIDTH;
  const inBook = room < THUMBS_WIDTH;
  const smallOnes = minors.map((choice, i) => {
    const notes = others(choice);
    const props = tipProps(spoken(picked(choice), [], notes), i);
    if (captioned) {
      return (
        <div key={choice.id} className="lis-host" {...props}>
          <span className="lis-pic">
            <Art id={art(choice)} />
          </span>
          <p data-fitb="11">{picked(choice)}</p>
          <Tip notes={notes} />
        </div>
      );
    }
    return (
      <span key={choice.id} className="lis-host" {...props}>
        <Art id={art(choice)} />
        <Tip title={picked(choice)} notes={notes} />
      </span>
    );
  });
  return (
    <>
      {!inBook && (
        <>
          <Leaf from={desk.width - SHEET_TUCK_PX} seed={6} />
          <Fade id={`${episode}`}>
            <div
              className={cn("lis-rov", captioned ? "lis-mcap" : "lis-mthu", {
                "lis-tight": captioned && room < WIDE_CAPTIONS_WIDTH,
              })}
              style={
                {
                  left: desk.width + (captioned ? 16 : 10),
                  "--lis-rows": Math.max(
                    MIN_CAPTION_ROWS,
                    Math.ceil(minors.length / 2)
                  ),
                } as CSSProperties
              }
            >
              {smallOnes}
            </div>
          </Fade>
        </>
      )}
      <BookStand desk={desk} tall={!inBook}>
        <Fade id={`${episode}`}>
          <Book desk={desk} seed={6} />
          {heading}
          <Majors episode={episode} majors={majors} />
          {inBook && <div className="lis-mins lis-rov">{smallOnes}</div>}
        </Fade>
        {nav}
      </BookStand>
    </>
  );
}

function ChoicesCard({
  value,
  view,
}: Readonly<{ value: Choices; view: LisView }>) {
  const { z, w, t, data, text } = view;
  const order = Object.keys(data.cho);
  const choices = value.choices
    .filter((choice) => data.cho[choice.id]?.[1].includes(choice.outcome))
    .sort((a, b) => order.indexOf(a.id) - order.indexOf(b.id));
  const lastMajor = choices.findLast((choice) => choice.kind === "major");
  const short = !isTall(z);
  if (!choices.length || (short && !lastMajor)) return <Empty />;

  const list = !short && (z === "2x2" || !isWide(w));
  const desk = choicesDesk(w);
  const room = short || list ? 0 : noteWidth(w, desk);
  let back = <Leaf />;
  let shape: "spread" | "row" | "col" = isWide(w) ? "spread" : "col";
  if (short) {
    back = <Scratch kind={3} />;
    shape = coverRow(w);
  } else if (!list) {
    back = (
      <>
        {room >= THUMBS_WIDTH && (
          <Leaf from={desk.width - SHEET_TUCK_PX} seed={6} />
        )}
        <BookStand desk={desk}>
          <Book desk={desk} seed={6} />
        </BookStand>
      </>
    );
  }
  return (
    <Cover
      back={back}
      shape={shape}
      inset={room}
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
