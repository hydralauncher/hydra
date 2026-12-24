import {
  useContext,
  useEffect,
  useMemo,
  useRef,
  useSyncExternalStore,
  type CSSProperties,
  type FocusEvent,
  type KeyboardEvent,
} from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import { useHighlight } from "./highlight-context";
import { needsInk } from "./level-gradient";
import { withoutMarks } from "./note-marks";
import { paperOf, readNoteSettings } from "./note-settings-model";
import { NoteText } from "./note-text";
import type { WidgetProps } from "./widget-props";
import {
  getTip,
  hideTip,
  showTip,
  subscribeTip,
} from "../tooltip/cursor-tip-store";
import type { TipContent } from "../tooltip/tip-content";
import { TipEnabledContext, useTip } from "../tooltip/use-tip";
import { useIsClipped } from "./use-is-clipped";
import "./note-widget.scss";

const TILT_STEP = 0.8;
const TIP_SPACE = 322;

export function NoteWidget({ settings, size }: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { isMe } = useContext(userProfileContext);
  const highlight = useHighlight();
  const tip = useTip();
  const note = readNoteSettings(settings);
  const body = note.text.trim();
  const title = note.title.trim();
  const paper = paperOf(note.paper);
  const isHand = note.font === "hand";
  const textRef = useRef<HTMLParagraphElement>(null);
  const isClipped = useIsClipped(textRef, [body, note.size, note.font].join());
  const isTipEnabled = useContext(TipEnabledContext);
  const canOpen = isClipped && isTipEnabled;
  const wholeText = useMemo<TipContent | null>(
    () => (isClipped ? { kind: "text", text: withoutMarks(body) } : null),
    [isClipped, body]
  );
  const isOpen = useSyncExternalStore(
    subscribeTip,
    () => wholeText !== null && getTip() === wholeText
  );

  const showWholeText = () => {
    if (!textRef.current || !wholeText) return;
    const { left, bottom } = textRef.current.getBoundingClientRect();
    showTip(wholeText, {
      clientX: Math.min(left, window.innerWidth - TIP_SPACE),
      clientY: Math.min(bottom, window.innerHeight),
    });
  };

  const showOnFocus = ({ currentTarget }: FocusEvent<HTMLButtonElement>) => {
    requestAnimationFrame(() => {
      if (currentTarget.matches(":focus-visible")) showWholeText();
    });
  };

  const closeOnEscape = (event: KeyboardEvent) => {
    if (event.key === "Escape") hideTip();
  };

  useEffect(() => {
    if (!isHand) return;
    import("@fontsource/caveat/500.css").catch(() => {});
    import("@fontsource/caveat/700.css").catch(() => {});
  }, [isHand]);

  const colors: Record<string, string> = {};
  if (note.style === "paper") {
    colors["--note-background"] = paper.background;
    colors["--note-ink"] = paper.ink;
  } else if (note.style === "highlight") {
    colors["--note-background"] = highlight;
    colors["--note-ink"] = needsInk(highlight) ? "#141414" : "#ffffff";
  }

  const tilt =
    note.style === "paper"
      ? (((body.length + title.length) % 3) - 1) * TILT_STEP
      : 0;

  return (
    <div
      className={cn("note", `note--${note.style}`, `note--${note.size}`, {
        "note--one": size.w === 1 && size.h === 1,
        "note--center": note.align === "center",
        "note--right": note.align === "right",
        "note--mono": note.font === "mono",
        "note--hand": isHand,
      })}
      style={{ ...colors, "--note-tilt": `${tilt}deg` } as CSSProperties}
    >
      {note.style === "paper" && <i className="note__tape" aria-hidden />}
      {title && <span className="note__title">{title}</span>}
      <p
        ref={textRef}
        className="note__text"
        data-under-bar="lines"
        data-clipped={isClipped || undefined}
        {...tip(wholeText)}
        onClick={canOpen ? showWholeText : undefined}
      >
        {body ? <NoteText text={body} /> : isMe && t("widget_note_empty")}
      </p>
      {canOpen && (
        <button
          type="button"
          className="note__open"
          aria-label={t("widget_note_open")}
          aria-expanded={isOpen}
          onClick={showWholeText}
          onFocus={showOnFocus}
          onBlur={hideTip}
          onKeyDown={closeOnEscape}
        />
      )}
    </div>
  );
}
