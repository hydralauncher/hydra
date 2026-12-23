import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import { CanvasToast } from "../canvas/canvas-toast";
import { useCanvasToast } from "../canvas/use-canvas-toast";
import { useEditorOpen } from "../layout/layout-turns";
import "../canvas/edit-layer.scss";
import "./saved-layout-toast.scss";

export interface SavedLayoutNotice {
  text: string;
  problem?: "error" | "conflict";
  onUndo?: () => void;
}

const readArea = () => {
  const area = document.querySelector(".container")?.getBoundingClientRect();
  return {
    left: area?.left ?? 0,
    right: area ? document.documentElement.clientWidth - area.right : 0,
  };
};

function SavedLayoutToast({ notice }: Readonly<{ notice: SavedLayoutNotice }>) {
  const { toast, say, sayProblem, hide } = useCanvasToast();
  const isEditorOpen = useEditorOpen();
  const [area, setArea] = useState(readArea);

  const wasEditorOpen = useRef(isEditorOpen);
  useEffect(() => {
    if (isEditorOpen && !wasEditorOpen.current) hide();
    wasEditorOpen.current = isEditorOpen;
  }, [isEditorOpen, hide]);

  useLayoutEffect(() => {
    if (notice.problem) sayProblem(notice.text, notice.problem);
    else say(notice.text, Boolean(notice.onUndo));
  }, [notice, say, sayProblem]);

  const isShown = toast !== null;
  useLayoutEffect(() => {
    if (!isShown) return undefined;
    const update = () => setArea(readArea());
    update();
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, [isShown]);

  if (!toast) return null;

  return (
    <div className="saved-layout-toast" style={area}>
      <CanvasToast
        toast={toast}
        canUndo={Boolean(notice.onUndo)}
        onUndo={() => {
          hide();
          notice.onUndo?.();
        }}
      />
    </div>
  );
}

let root: Root | null = null;

export function showSavedLayoutNotice(notice: SavedLayoutNotice) {
  root ??= createRoot(document.body.appendChild(document.createElement("div")));
  root.render(<SavedLayoutToast notice={notice} />);
}
