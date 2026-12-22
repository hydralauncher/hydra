import type { CSSProperties } from "react";
import cn from "classnames";
import type { WidgetProps } from "../widget-props";
import {
  HollowKnightWidget,
  hkArt,
  useHkSeen,
  type HkView,
} from "./hollow-knight-widget";
import { readHkSlots } from "./hollow-knight-data";
import { HK_GAME_AREAS } from "./hollow-knight-game-text";
import type { HkSlotCard } from "./hollow-knight-types";

const SLOT_NUMBERS = [1, 2, 3, 4] as const;
const MAX_MASKS = 11;
const SECONDS_PER_HOUR = 3600;
const SECONDS_PER_MINUTE = 60;
const DUST_COUNT = 8;
const DUST_KEYS = Array.from({ length: DUST_COUNT }, (_, index) => index);
const STEEL_SOUL_DEAD = 2;
const SOUL_ART_SIZE: Record<string, [number, number]> = {
  one: [568, 168],
  wide: [860, 168],
};

const cardStyle = (variant: string): CSSProperties => {
  const [w, h] = SOUL_ART_SIZE[variant];
  return {
    "--u": `calc(100cqw / ${w})`,
    aspectRatio: `${w} / ${h}`,
  } as CSSProperties;
};

const areaSrc = (view: HkView, art: string) =>
  hkArt(
    view.art,
    HK_GAME_AREAS.includes(art as (typeof HK_GAME_AREAS)[number])
      ? `game/area/${art}`
      : `area/${art}`
  );

const playTime = (seconds: number) => {
  const total = Math.max(0, Math.floor(seconds));
  const hours = Math.floor(total / SECONDS_PER_HOUR);
  const minutes = Math.floor((total % SECONDS_PER_HOUR) / SECONDS_PER_MINUTE);
  return hours ? `${hours}h ${minutes}m` : `${minutes}m`;
};

function SlotRow({
  view,
  slot,
  picked,
  variant,
}: Readonly<{
  view: HkView;
  slot: HkSlotCard;
  picked: boolean;
  variant: string;
}>) {
  const seen = useHkSeen();
  const { text } = view;
  const area = text.areaName(slot.mapZone);
  const mode = slot.permadeathMode;
  const time = playTime(slot.playTimeSeconds);
  const masks = Math.min(MAX_MASKS, Math.max(0, slot.maxMasks));
  let steelNote = "";
  if (mode === STEEL_SOUL_DEAD)
    steelNote = `, ${text.ui("Steel Soul run ended")}`;
  else if (mode) steelNote = `, ${text.extra("STEEL_SOUL")}`;
  const label = `${text.ui("Save slot")} ${slot.slot}: ${area}, ${slot.completionPercent} ${text.ui("percent")}, ${time}${steelNote}`;
  const compact = variant === "one" || variant === "wide";

  const content = (
    <>
      <div
        className="ss-art"
        style={{
          backgroundImage: `url(${areaSrc(view, text.areaArt(slot.mapZone))})`,
        }}
      />
      <i className="ss-fleur l" aria-hidden="true" />
      <i className="ss-fleur r" aria-hidden="true" />
      <i className={cn("ss-bracket", { "is-show": seen })} aria-hidden="true" />
      <span className="ss-num">{slot.slot}.</span>
      {mode ? (
        <img
          className={cn("ss-frame", { broken: mode === STEEL_SOUL_DEAD })}
          src={hkArt(
            view.art,
            mode === STEEL_SOUL_DEAD
              ? "game/ui/hud-steel-soul-broken"
              : "game/ui/hud-steel-soul"
          )}
          alt=""
          draggable={false}
        />
      ) : (
        <>
          <div className="ss-orb-bg" />
          <img
            className="ss-orb"
            src={hkArt(view.art, "game/ui/hud-vessel")}
            alt=""
            draggable={false}
          />
        </>
      )}
      <div className="ss-masks">
        {Array.from({ length: masks }, (_, index) => (
          <img
            key={index}
            src={hkArt(
              view.art,
              mode ? "game/ui/hud-mask-steel" : "game/ui/hud-mask"
            )}
            alt=""
            draggable={false}
          />
        ))}
      </div>
      <div className="ss-geo">
        <img
          src={hkArt(view.art, "game/ui/hud-geo")}
          alt=""
          draggable={false}
        />
        {text.int(slot.geo)}
      </div>
      <div className="ss-area">{area}</div>
      <div className="ss-meta">
        <span className="pct">
          {!mode && slot.godseekerMode ? (
            <em>{text.extra("GODSEEKER_MODE")}</em>
          ) : null}
          <span>{slot.completionPercent}%</span>
        </span>
        <span className="time">{time}</span>
      </div>
      {compact ? (
        <span className="hk-tp">
          <b>{area}</b>
          <small>
            {slot.completionPercent}% · {time}
            {steelNote}
          </small>
        </span>
      ) : null}
    </>
  );

  const className = cn(
    "ss-slot",
    {
      "is-steel": mode > 0,
      "is-dead": mode === STEEL_SOUL_DEAD,
      "is-picked": picked,
    },
    variant === "wide" && "is-wide hk-tw",
    variant === "one" && "is-narrow hk-tw"
  );

  if (compact) {
    return (
      <div
        className={className}
        style={{ "--mn": Math.max(1, masks) } as CSSProperties}
        aria-label={label}
      >
        {content}
      </div>
    );
  }

  return (
    <div className={className} aria-label={label}>
      {content}
    </div>
  );
}

function EmptyRow({
  view,
  number,
}: Readonly<{ view: HkView; number: number }>) {
  const seen = useHkSeen();
  const { text } = view;
  const name = text.extra("PROFILE_NEW_GAME");
  return (
    <div
      className="ss-slot is-empty"
      role="img"
      aria-label={`${text.ui("Save slot")} ${number}: ${name}`}
    >
      <i className={cn("ss-bracket", { "is-show": seen })} aria-hidden="true" />
      <span className="ss-num">{number}.</span>
      <div className="ss-new">{name}</div>
    </div>
  );
}

function SlotsCard({ view }: Readonly<{ view: HkView }>) {
  const { slots } = readHkSlots(view.data);
  const { text } = view;

  if (view.variant === "one" || view.variant === "wide") {
    const slot = slots.find((s) => s.slot === view.slot && !s.empty);
    return (
      <section
        className="hk v-card v-save-slot-one"
        aria-label={text.ui("Hollow Knight save slot")}
      >
        <div className="screen vs so-screen" style={cardStyle(view.variant)}>
          <div className="haze" aria-hidden="true" />
          <div className="dust" aria-hidden="true">
            {DUST_KEYS.map((key) => (
              <i key={key} />
            ))}
          </div>
          {slot ? (
            <SlotRow
              view={view}
              slot={slot}
              picked={false}
              variant={view.variant}
            />
          ) : (
            <EmptyRow view={view} number={view.slot} />
          )}
        </div>
      </section>
    );
  }

  return (
    <section
      className={cn("ss", { "is-short": view.variant === "short" })}
      aria-label={text.ui("Hollow Knight save slots")}
    >
      {SLOT_NUMBERS.map((number) => {
        const slot = slots.find((s) => s.slot === number && !s.empty);
        return slot ? (
          <SlotRow
            key={number}
            view={view}
            slot={slot}
            picked={slot.slot === view.slot}
            variant={view.variant}
          />
        ) : (
          <EmptyRow key={number} view={view} number={number} />
        );
      })}
    </section>
  );
}

export function HkSlotsWidget(props: Readonly<WidgetProps>) {
  return (
    <HollowKnightWidget
      {...props}
      type="g_hk_slots"
      render={(view) => <SlotsCard view={view} />}
    />
  );
}
