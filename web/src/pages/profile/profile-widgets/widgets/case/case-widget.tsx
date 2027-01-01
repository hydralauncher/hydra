import {
  useContext,
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import { useTip, whenClamped } from "../../tooltip/use-tip";
import { GameLink } from "../game-link";
import { useHighlight } from "../highlight-context";
import { useElementSize } from "../use-element-size";
import { WidgetEmpty } from "../widget-empty";
import type { WidgetProps } from "../widget-props";
import type { GameCase } from "./case-api";
import { planCaption } from "./case-layout";
import {
  readCaseSettings,
  scansOf,
  type CaseSettings,
} from "./case-settings-model";
import { consoleLabel, joinDetails, regionKey } from "./case-text";
import { useCaseStage } from "./use-case-stage";
import { useDotField } from "./use-dot-field";
import { useCaseLogo, useGameCase } from "./use-game-case";
import "../widget-text.scss";
import "./case-widget.scss";

const SETTLE_MS = 120;

/** The first size at once, later ones when a resize pauses. */
function useSettledSize(slot: string) {
  const [ref, size] = useElementSize<HTMLDivElement>();
  const [settled, setSettled] = useState(size);
  const isFirst = settled.width === 0;
  const last = useRef({ slot, size });

  useEffect(() => {
    const isNewSlot = last.current.slot !== slot;
    if (isNewSlot && last.current.size === size) return undefined;
    last.current = { slot, size };
    if (isFirst || isNewSlot) {
      setSettled(size);
      return undefined;
    }
    const timer = window.setTimeout(() => setSettled(size), SETTLE_MS);
    return () => window.clearTimeout(timer);
  }, [size, slot, isFirst]);

  return [ref, settled] as const;
}

interface CaseViewProps extends Omit<WidgetProps, "settings"> {
  found: GameCase;
  config: CaseSettings;
}

function CaseView({
  widgetId,
  found,
  config,
  size,
  isEditing,
}: Readonly<CaseViewProps>) {
  const { t } = useTranslation("user_profile");
  const tip = useTip();
  const highlight = useHighlight();
  const [boxRef, box] = useSettledSize(`${size.w}x${size.h}`);
  const scans = scansOf(found, config.region);
  const logo = useCaseLogo(config.caption === "logo" ? scans.logo : null);
  const plan = planCaption({
    size,
    width: box.width,
    height: box.height,
    title: found.title,
    logo: logo ?? null,
    caption: config.caption,
    details: config.details,
  });
  const { dotsRef, fieldRef } = useDotField(
    config.background,
    highlight,
    box.width,
    box.height
  );
  const caseHeight = Math.max(0, plan.caseHeight);
  const { canvasRef, status, handlers } = useCaseStage({
    id: widgetId,
    found,
    scans,
    config,
    width: box.width,
    height: caseHeight,
    isEditing,
    onLand: (power) =>
      fieldRef.current?.shock(box.width / 2, caseHeight / 2, power),
  });

  const label = t("widget_case_label", { title: found.title });
  const region = regionKey(scans.region);
  const details = joinDetails([
    consoleLabel(found.platform),
    region && t(region),
    found.releaseYear,
  ]);

  const point = (event: ReactPointerEvent) => {
    const rect = event.currentTarget.getBoundingClientRect();
    fieldRef.current?.point(
      event.clientX - rect.left,
      event.clientY - rect.top
    );
  };

  const layer: CSSProperties = { width: box.width, height: caseHeight };
  const model = (
    <>
      <canvas ref={canvasRef} className="game-case__model" style={layer} />
      {status === "failed" && (
        <img
          className="game-case__flat"
          style={{ height: caseHeight }}
          src={scans.front}
          crossOrigin="anonymous"
          alt=""
          draggable={false}
        />
      )}
    </>
  );

  return (
    <div
      ref={boxRef}
      className={cn("game-case", `game-case--${config.background}`, {
        "game-case--ready": status === "ready",
        "game-case--drag": config.drag && !isEditing,
        "game-case--captioned": plan.captionHeight > 0,
      })}
      style={
        {
          "--case-caption": `${plan.captionHeight}px`,
          "--case-highlight": highlight,
        } as CSSProperties
      }
      aria-busy={status === "loading"}
      onPointerMove={point}
      onPointerLeave={() => fieldRef.current?.leave()}
    >
      {config.background === "art" && (
        <img
          key={scans.front}
          className="game-case__backdrop"
          src={scans.front}
          crossOrigin="anonymous"
          alt=""
          aria-hidden
          draggable={false}
        />
      )}
      <canvas
        ref={dotsRef}
        className="game-case__dots"
        style={{ width: box.width, height: box.height }}
        aria-hidden
      />
      <div className="game-case__veil" aria-hidden />

      {isEditing ? (
        <div
          className="game-case__stage"
          onPointerEnter={handlers?.enter}
          onPointerMove={handlers?.move}
          onPointerLeave={handlers?.leave}
        >
          {model}
        </div>
      ) : (
        <button
          type="button"
          className="game-case__stage"
          aria-label={label}
          onClick={handlers?.click}
          onPointerEnter={handlers?.enter}
          onPointerDown={handlers?.down}
          onPointerMove={handlers?.move}
          onPointerUp={handlers?.up}
          onPointerCancel={handlers?.up}
          onPointerLeave={handlers?.leave}
          onFocus={handlers?.focus}
          onBlur={handlers?.blur}
          onKeyDown={handlers?.key}
        >
          {model}
        </button>
      )}

      {plan.captionHeight > 0 && (
        <div className="game-case__caption">
          {plan.shows !== "none" && (
            <GameLink
              game={found}
              isEditing={isEditing}
              className="game-case__title"
            >
              {plan.shows === "logo" && plan.logo && scans.logo ? (
                <img
                  key={scans.logo}
                  src={logo?.canvas.toDataURL()}
                  width={plan.logo.width}
                  height={plan.logo.height}
                  alt={found.title}
                  draggable={false}
                />
              ) : (
                <span
                  style={{ fontSize: plan.fontSize }}
                  {...tip(whenClamped(found.title))}
                >
                  {found.title}
                </span>
              )}
            </GameLink>
          )}
          {plan.details && (
            <span className="game-case__details">{details}</span>
          )}
        </div>
      )}
    </div>
  );
}

export function CaseWidget({
  widgetId,
  settings,
  size,
  isEditing,
}: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { isMe } = useContext(userProfileContext);
  const config = readCaseSettings(settings);
  const loaded = useGameCase(widgetId, settings, config.game);
  const label = t("widget_case_name");

  if (!config.game) {
    return (
      <WidgetEmpty
        label={label}
        text={t(isMe ? "widget_case_empty_own" : "widget_case_empty")}
      />
    );
  }
  if (loaded.status === "loading") {
    return <div className="game-case game-case--dots" aria-busy />;
  }
  if (loaded.status !== "ready" || !loaded.found) {
    return <WidgetEmpty label={label} text={t("widget_case_unavailable")} />;
  }
  return (
    <CaseView
      widgetId={widgetId}
      found={loaded.found}
      config={config}
      size={size}
      isEditing={isEditing}
    />
  );
}
