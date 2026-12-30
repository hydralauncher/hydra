import type { CSSProperties } from "react";
import cn from "classnames";
import { readOptionalNum, type Raw } from "../slot-game/raw-read";
import { EmptyPlate, Fit, formatNumber, Sp, useP3R } from "./p3r-kit";
import type { Word } from "./p3r-text";
import { Tile } from "./p3r-tile";
import type { P3RCardProps } from "./p3r-widget";

const BLOCK_STARTS = [1, 23, 70, 119, 173, 227];
const TOWER_STOPS = [1181, 1150, 922, 690, 480, 250, 0];
const RECORDS = [
  "highestFloor",
  "enemiesDefeated",
  "allOutAttacks",
  "advantageBattles",
  "chestsOpened",
  "shuffleArcanaCards",
  "personasFused",
] as const;
const ABYSS_COLORS = [
  ["#1f7f96", "#0b2f52"],
  ["#7a2f9e", "#33104f"],
  ["#a8842f", "#5a2314"],
  ["#28407e", "#0e1638"],
  ["#2f7a86", "#142a4a"],
  ["#8e2436", "#33091c"],
  ["#c9a75a", "#6b4a24"],
  ["#b98a3a", "#4a2316"],
  ["#a33a2a", "#2a0d18"],
];

interface Row {
  key: (typeof RECORDS)[number];
  value: number;
}

const digitHeight = (height: number, value: number) =>
  height * Math.min(1, 6 / String(value).length);

const readRows = (data: Raw): Row[] =>
  RECORDS.flatMap((key) => {
    const value = readOptionalNum(data, key);
    return value === null || value <= 0 ? [] : [{ key, value }];
  });

function Glyphs({ set, value, h }: { set: string; value: string; h: number }) {
  return (
    <>
      {Array.from(value, (char, index) => (
        <Sp key={index} id={`${set}:${char}`} h={h} />
      ))}
    </>
  );
}

function Shape({
  word,
  className,
  stretch,
}: Readonly<{ word: Word; className: string; stretch?: boolean }>) {
  return (
    <svg
      className={className}
      viewBox={`0 0 ${word[0]} ${word[1]}`}
      preserveAspectRatio={stretch ? "none" : undefined}
      aria-hidden="true"
    >
      <path d={word[2]} />
    </svg>
  );
}

function useRecords(data: Raw) {
  const view = useP3R();
  const rows = readRows(data);
  const floor = readOptionalNum(data, "highestFloor") ?? 0;
  const label = (key: string) => view.t(`widget_p3r_record_${key}`);
  const summary = rows
    .map((row) => `${label(row.key)} ${formatNumber(view, row.value)}`)
    .join(", ");
  return { rows, floor, label, summary };
}

function Abyss({ data, size }: Readonly<P3RCardProps>) {
  const view = useP3R();
  const { rows, floor, label, summary } = useRecords(data);
  const { areas, floors, word } = view.text.abyss;
  const explored = floor > 0;
  const found = areas.findIndex((area) => floor >= area[0] && floor <= area[1]);
  const index = Math.max(0, found);
  const area = explored ? areas[index] : undefined;
  const style = floors.find(
    (entry) => entry[2] > 0 && floor >= entry[0] && floor <= entry[1]
  );
  const fullName = area ? area[2][view.pt ? 1 : 0] : "";
  const name = fullName.replace(/^.+ (?=\S+$)/, "");
  const depth = area && index <= 6 ? floor - area[0] + 1 : 0;
  const colors = ABYSS_COLORS[index] ?? ABYSS_COLORS[0];
  const logo = word[view.pt ? "pt" : "en"];
  const listed = rows.filter((row) => row.key !== "highestFloor");
  const title = view.t("widget_p3r_abyss");

  return (
    <Tile
      size={size}
      name="tar7"
      fit="stretch"
      phone
      className={cn("ab7", !explored && "e7")}
      style={{ "--a1": colors[0], "--a2": colors[1] } as CSSProperties}
      summary={`${title}: ${explored ? `${name} ${depth || ""}, ${summary}` : view.t("widget_p3r_empty_tartarus")}`}
      bg={<i className="ca7" />}
    >
      <svg
        className="dg7"
        viewBox="0 0 708 348"
        preserveAspectRatio="none"
        aria-hidden="true"
      >
        <path d="M336 0H756L545 348H125Z" />
      </svg>
      <svg
        className="wd7"
        width={logo[0]}
        height={logo[1]}
        viewBox={`0 0 ${logo[0]} ${logo[1]}`}
        aria-hidden="true"
      >
        <path d={logo[2]} />
      </svg>
      {explored && (
        <>
          <div className="mp7">
            <Sp id={`mp:${style?.[2] ?? 5}`} h={216} />
            <i className="mk7 st7" />
            <Sp id="mi:dwn" h={12} className="mk7 dw7" />
            <Sp id="mi:arw" h={17} className="mk7 aw7" />
          </div>
          <div className="pa7">
            <i />
            {listed.map((row) => (
              <div key={row.key} className="rw7">
                <Fit max={150}>{label(row.key)}</Fit>
                <b>
                  <Glyphs
                    set="mb"
                    value={String(row.value)}
                    h={digitHeight(19, row.value)}
                  />
                </b>
              </div>
            ))}
          </div>
        </>
      )}
      <Sp id="mi:pin" h={78} className="pi7" />
      <div className="ti7">
        <Fit as="b" max={250}>
          {title}
        </Fit>
      </div>
      {explored ? (
        <div className="ba7">
          <small>{view.t("widget_p3r_deepest_floor")}</small>
          <Fit as="b" max={depth ? 110 : 160}>
            {name}
          </Fit>
          {depth > 0 && (
            <span>
              <Sp id="mb:B" h={14} />
              <Glyphs set="mb" value={String(depth)} h={26} />
            </span>
          )}
        </div>
      ) : (
        <EmptyPlate text={view.t("widget_p3r_empty_tartarus")} max={420} />
      )}
    </Tile>
  );
}

function Tower({ data, size }: Readonly<P3RCardProps>) {
  const view = useP3R();
  const { rows, floor, label, summary } = useRecords(data);
  const shapes = view.text.tartarus.word[view.pt ? "pt" : "en"];
  const explored = rows.length > 0;
  const block = BLOCK_STARTS.filter((start) => floor >= start).length;
  const banner = shapes[6 + block];
  const badge = block ? shapes[block - 1] : null;
  const title = view.t("widget_p3r_tartarus");

  return (
    <Tile
      size={size}
      name="tar7"
      fit="stretch"
      phone
      className={cn(!explored && "e7")}
      summary={`${title}: ${explored ? summary : view.t("widget_p3r_empty_tartarus")}`}
      bg={<i className="sk7" />}
    >
      <i className="mn7">
        <Sp id="tw:moon" h={250} />
      </i>
      <i className="c7 a">
        <Sp id="tw:cb0" h={104} />
      </i>
      <i className="c7 b">
        <Sp id="tw:cb1" h={96} />
      </i>
      <i className="fl7">
        <Sp id="tw:fl" h={300} />
      </i>
      {block < 2 && (
        <i className="tn7">
          <Sp id="tw:town" h={44} />
        </i>
      )}
      <div className="tv7">
        <div
          className="tw7"
          style={{ "--y": `${-TOWER_STOPS[block]}px` } as CSSProperties}
        >
          <Sp id="tw:s" h={2549 * 0.6} />
        </div>
        {block < 6 && <i className="fg7" />}
      </div>
      {banner && <Shape word={banner} className="vn7" stretch />}
      {explored && (
        <div className="pn7">
          <div className="pr7">
            {rows.map((row) => (
              <div key={row.key} className="rw7">
                <Fit max={124}>{label(row.key)}</Fit>
                <b>
                  <Glyphs
                    set="tf"
                    value={String(row.value)}
                    h={digitHeight(22, row.value)}
                  />
                  {row.key === "highestFloor" && (
                    <Sp id="tm:F" h={14} className="f7" />
                  )}
                </b>
              </div>
            ))}
          </div>
        </div>
      )}
      <div className="tt7">
        <Sp id="tm:icon" h={76} />
        <Fit as="b" max={176}>
          {title}
        </Fit>
      </div>
      <div className="bk7">
        {badge && (
          <>
            <Shape word={badge} className="or7 o1" />
            <span
              className={cn("bl7", view.pt && "up")}
              style={
                {
                  "--l": `${Math.round(20 + (badge[0] * 78) / badge[1])}px`,
                } as CSSProperties
              }
            >
              <Sp id="tm:block" h={26} maxW={118} />
            </span>
          </>
        )}
        <div className="br7">
          {badge && <Shape word={badge} className="or7 o2" />}
          {banner && <Shape word={banner} className="vn7 v2" stretch />}
          <span>
            <Sp id={block ? `tb:${block}` : "tb:ent"} h={31} maxW={142} />
          </span>
        </div>
      </div>
      {!explored && (
        <EmptyPlate text={view.t("widget_p3r_empty_tartarus")} max={420} />
      )}
    </Tile>
  );
}

export function TartarusCard(props: Readonly<P3RCardProps>) {
  return props.aigis ? <Abyss {...props} /> : <Tower {...props} />;
}
