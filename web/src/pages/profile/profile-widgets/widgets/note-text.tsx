import { Fragment, useMemo } from "react";
import { noteSegments } from "./note-marks";

export function NoteText({ text }: Readonly<{ text: string }>) {
  const segments = useMemo(() => noteSegments(text), [text]);

  return segments.map((segment, index) => {
    if (segment.mark === "bold") {
      return <strong key={index}>{segment.text}</strong>;
    }
    if (segment.mark === "italic") {
      return <em key={index}>{segment.text}</em>;
    }
    return <Fragment key={index}>{segment.text}</Fragment>;
  });
}
