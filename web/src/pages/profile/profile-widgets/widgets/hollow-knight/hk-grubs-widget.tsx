import { useState, type CSSProperties } from "react";
import cn from "classnames";
import type { WidgetProps } from "../widget-props";
import { HollowKnightWidget, type HkView } from "./hollow-knight-widget";
import { GRUB_TOTAL, readHkGrubs } from "./hollow-knight-data";
import "./hk-grubs.scss";

const CARD_WIDTH = 276;
const DUST_COUNT = 8;
const HAPPY_FROM = GRUB_TOTAL * 0.25;
const HOME_FROM = GRUB_TOTAL * 0.5;

interface GrubStage {
  name: string;
  sheet: string;
  vessel: string;
}

const CAPTIVE: GrubStage = {
  name: "captive",
  sheet: "game/anim/grub-captive",
  vessel: "game/ui/grub-jar",
};
const HAPPY: GrubStage = {
  name: "happy",
  sheet: "game/anim/grub-happy",
  vessel: "game/ui/grub-jar",
};
const HOME: GrubStage = {
  name: "home",
  sheet: "game/anim/grub-home",
  vessel: "game/ui/grub-pot",
};
const GRUBFATHER: GrubStage = {
  name: "father",
  sheet: "game/anim/grubfather",
  vessel: "game/ui/grubfather-pot",
};

const stageOf = (rescued: number): GrubStage => {
  if (rescued >= GRUB_TOTAL) return GRUBFATHER;
  if (rescued >= HOME_FROM) return HOME;
  if (rescued >= HAPPY_FROM) return HAPPY;
  return CAPTIVE;
};

function GrubsCard({ view }: Readonly<{ view: HkView }>) {
  const { art, artBase, data, text } = view;
  const { rescued } = readHkGrubs(data);
  const stage = stageOf(rescued);
  const [failedStage, setFailedStage] = useState<string | null>(null);
  const onArtError = () => setFailedStage(stage.name);
  const unlisted = (id: string) =>
    artBase ? `${artBase}/${id}.webp` : undefined;
  const sheet = art.src(stage.sheet) ?? unlisted(stage.sheet);
  const vessel = art.src(stage.vessel) ?? unlisted(stage.vessel);
  const hasArt = Boolean(sheet && vessel) && failedStage !== stage.name;

  return (
    <section
      className="hk v-card v-grubs"
      role="img"
      aria-label={text.ui(
        "Hollow Knight grubs: {0} of {1} rescued",
        rescued,
        GRUB_TOTAL
      )}
    >
      <div
        className={cn("screen vs gb-screen", { "is-plain": !hasArt })}
        style={{ "--u": `calc(100cqw / ${CARD_WIDTH})` } as CSSProperties}
      >
        <div className="haze" aria-hidden="true" />
        <div className="dust" aria-hidden="true">
          {Array.from({ length: DUST_COUNT }, (_, i) => (
            <i key={i} />
          ))}
        </div>
        {hasArt && (
          <div className={`gb-art is-${stage.name}`} aria-hidden="true">
            <img src={vessel} alt="" draggable={false} onError={onArtError} />
            <img src={sheet} alt="" hidden onError={onArtError} />
            <i
              key={stage.name}
              className="gb-sprite"
              style={{ backgroundImage: `url(${JSON.stringify(sheet)})` }}
            />
          </div>
        )}
        <div className="gb-body">
          <h2>{text.ui("Grubs")}</h2>
          <p>
            {rescued}
            <small> / {GRUB_TOTAL}</small>
          </p>
        </div>
      </div>
    </section>
  );
}

export function HkGrubsWidget(props: Readonly<WidgetProps>) {
  return (
    <HollowKnightWidget
      {...props}
      type="g_hk_grubs"
      render={(view) => <GrubsCard view={view} />}
    />
  );
}
