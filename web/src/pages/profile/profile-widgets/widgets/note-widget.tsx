import { useContext, useEffect, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import { useHighlight } from "./highlight-context";
import { needsInk } from "./level-gradient";
import { withoutMarks } from "./note-marks";
import { paperOf, readNoteSettings } from "./note-settings-model";
import { NoteText } from "./note-text";
import type { WidgetProps } from "./widget-props";
import { useTip, whenClamped } from "../tooltip/use-tip";
import { useClippedMark } from "./use-clipped-mark";
import "./note-widget.scss";

const TILT_STEP = 0.8;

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
  const textRef = useClippedMark<HTMLParagraphElement>(
    [body, note.size, note.font].join()
  );

  useEffect(() => {
    if (isHand) import("@fontsource/caveat/500.css").catch(() => {});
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
        "note--empty": !body,
      })}
      style={{ ...colors, "--note-tilt": `${tilt}deg` } as CSSProperties}
    >
      {note.style === "paper" && <i className="note__tape" aria-hidden />}
      {title && <span className="note__title">{title}</span>}
      <p
        ref={textRef}
        className="note__text"
        data-under-bar="lines"
        {...tip(body ? whenClamped(withoutMarks(body)) : null)}
      >
        {body ? <NoteText text={body} /> : isMe && t("widget_note_empty")}
      </p>
    </div>
  );
}
