import type { CSSProperties } from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import type { WidgetProps } from "../widget-props";
import { CupheadWidget, type CupheadView } from "./cuphead-widget";
import { CupImg } from "./cuphead-parts";
import { readSlotCards } from "./cuphead-data";
import { CUPHEAD_MAP_WORLD } from "./cuphead-tables";
import type { CupheadSlotCard } from "./cuphead-types";
import "./cuphead-slots.scss";

const LETTERS = ["A", "B", "C"];

interface SlotInfo {
  card: CupheadSlotCard | null;
  index: number;
  name: string;
  percent: string;
  dlc: string | null;
  isle: string;
  main: string;
}

function useSlotInfo(view: CupheadView) {
  const { text } = view;
  const percent = (value: number) =>
    `${text.number(Math.round(value * 10) / 10)}%`;
  return (card: CupheadSlotCard | null, index: number): SlotInfo => {
    const prefix = card?.mugman ? "slotM" : "slotC";
    const world = (card?.map && CUPHEAD_MAP_WORLD[card.map]) || "W1";
    return {
      card,
      index,
      name: text.game(`${prefix}${index}`),
      percent: card ? percent(card.basePercent) : "",
      dlc: card && card.dlcPercent > 0 ? percent(card.dlcPercent) : null,
      isle: text.game(world),
      main: text.game("main"),
    };
  };
}

function SlotTip({ info }: Readonly<{ info: SlotInfo }>) {
  const { t } = useTranslation("user_profile");
  const { card } = info;
  if (!card || card.empty) {
    return (
      <span className="cup-tp">
        <b>{info.name}</b>
        <em>{t("widget_cup_empty_slot")}</em>
      </span>
    );
  }
  return (
    <span className="cup-tp">
      <b>{info.name}</b>
      <em>{info.percent}</em>
      {info.isle}
      {info.dlc && (
        <>
          <br />
          DLC {info.dlc}
        </>
      )}
      {card.devil && (
        <>
          <br />
          {t("widget_cup_devil")}
        </>
      )}
    </span>
  );
}

function boxLayers(
  flags: { lit: boolean; star: boolean; mugman: boolean },
  url: (id: string) => string
) {
  const { lit, star, mugman } = flags;
  const layers: string[] = [];
  if (lit && star && !mugman) layers.push(url("sl_star_on"));
  else if (!lit && star) layers.push(url("sl_star"));
  layers.push(url(lit && !mugman ? "sl_box_on" : "sl_box"));
  return layers;
}

function slotHeading(info: SlotInfo, lit: boolean) {
  if (lit && info.dlc) return `${info.main} ${info.percent} - DLC ${info.dlc}`;
  return `${info.name} - ${info.percent}`;
}

function SlotBox({
  view,
  info,
  on,
}: Readonly<{ view: CupheadView; info: SlotInfo; on: boolean }>) {
  const { t } = useTranslation("user_profile");
  const { art } = view;
  const { card } = info;
  const empty = !card || card.empty;
  const mugman = !empty && card.mugman;
  const star = !empty && card.devil;
  const lit = on && !empty;
  const url = (id: string) => `url("${art.src(id) ?? ""}")`;
  const layers = boxLayers({ lit, star, mugman }, url);
  const style = {
    backgroundImage: layers.join(","),
    "--cup-slots-mm": mugman && lit ? url("sl_box_on_mm") : "none",
    "--cup-slots-star": mugman && lit && star ? url("sl_star_on") : "none",
  } as CSSProperties;

  const first = empty ? t("widget_cup_empty_slot") : slotHeading(info, lit);

  return (
    <button
      type="button"
      className={cn("cup-tw", "cup-slots-box", {
        "cup-slots-box--on": lit,
        "cup-slots-box--mm": mugman && lit,
      })}
      style={style}
    >
      <b>{first}</b>
      {!empty && <span>{info.isle}</span>}
      <SlotTip info={info} />
    </button>
  );
}

function SlotsSelect(view: Readonly<CupheadView>) {
  const cards = readSlotCards(view.data);
  const info = useSlotInfo(view);
  return (
    <div className="cup-slots cup-slots--select">
      <div
        className="cup-slots-sheet"
        style={{ backgroundImage: `url("${view.art.src("sl_bg") ?? ""}")` }}
      >
        {LETTERS.map((_, index) => {
          const card = cards.find((item) => item.slot === index + 1) ?? null;
          return (
            <div key={index} className="cup-slots-row">
              <SlotBox
                view={view}
                info={info(card, index)}
                on={index + 1 === view.slot}
              />
            </div>
          );
        })}
      </div>
    </div>
  );
}

function SlotsOne(view: Readonly<CupheadView>) {
  const cards = readSlotCards(view.data);
  const info = useSlotInfo(view);
  const card = cards.find((item) => item.slot === view.slot) ?? null;
  return (
    <div className="cup-slots cup-slots--one">
      <div className="cup-slots-strip">
        <SlotBox view={view} info={info(card, view.slot - 1)} on />
      </div>
    </div>
  );
}

function SlotsMini(view: Readonly<CupheadView>) {
  const cards = readSlotCards(view.data);
  const info = useSlotInfo(view);
  const card = cards.find((item) => item.slot === view.slot) ?? null;
  const slot = info(card, view.slot - 1);
  const mugman = card?.mugman === true;
  return (
    <div className="cup-slots cup-slots--mini">
      <button type="button" className="cup-tw cup-slots-mini">
        <CupImg
          art={view.art}
          id={mugman ? "face_m" : "face_c"}
          className="cup-slots-face"
        />
        <span className="cup-slots-mini__text">
          <strong>{card ? slot.percent : "–"}</strong>
          <span>{slot.name}</span>
        </span>
        <SlotTip info={slot} />
      </button>
    </div>
  );
}

function CupSlotsView(view: Readonly<CupheadView>) {
  const { size } = view;
  if (size.h >= 3) return <SlotsSelect {...view} />;
  if (size.w >= 2) return <SlotsOne {...view} />;
  return <SlotsMini {...view} />;
}

export function CupSlotsWidget(props: Readonly<WidgetProps>) {
  return (
    <CupheadWidget
      {...props}
      type="g_cup_slots"
      render={(view) => <CupSlotsView {...view} />}
    />
  );
}
