import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { createRoot, type Root } from "react-dom/client";
import { useTranslation } from "react-i18next";
import { useEditorOpen } from "../layout/layout-turns";
import { usePausableTimeout } from "./use-pausable-timeout";
import "../canvas/edit-layer.scss";
import "./saved-layout-toast.scss";

export interface SavedLayoutNotice {
  text: string;
  problem?: "error" | "conflict";
  onUndo?: () => void;
}

const NOTICE_MS = 5000;
const PROBLEM_MS = { error: 8000, conflict: 15000 };
const DOUBLE_CLICK_MS = 500;

const readArea = () => {
  const area = document.querySelector(".container")?.getBoundingClientRect();
  return {
    left: area?.left ?? 0,
    right: area ? document.documentElement.clientWidth - area.right : 0,
  };
};

interface SavedLayoutToastProps {
  id: number;
  notice: SavedLayoutNotice;
  onClose: () => void;
}

function SavedLayoutToast({
  id,
  notice,
  onClose,
}: Readonly<SavedLayoutToastProps>) {
  const { t } = useTranslation("user_profile");
  const isEditorOpen = useEditorOpen();
  const [area, setArea] = useState(readArea);
  const [isPointed, setIsPointed] = useState(false);
  const [focusedId, setFocusedId] = useState<number | null>(null);
  const [undoingId, setUndoingId] = useState<number | null>(null);
  const [heldSize, setHeldSize] = useState({ width: 0, height: 0 });
  const box = useRef<HTMLDivElement>(null);
  const undoneAt = useRef(-Infinity);
  const isUndoing = undoingId === id;

  const wasEditorOpen = useRef(isEditorOpen);
  useEffect(() => {
    if (isEditorOpen && !wasEditorOpen.current) onClose();
    wasEditorOpen.current = isEditorOpen;
  }, [isEditorOpen, onClose]);

  useLayoutEffect(() => {
    const update = () => setArea(readArea());
    update();
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, []);

  usePausableTimeout(onClose, {
    id,
    duration: notice.problem ? PROBLEM_MS[notice.problem] : NOTICE_MS,
    paused: isUndoing || isPointed || focusedId === id,
  });

  const undo = useCallback(() => {
    if (isUndoing || !box.current) return;
    const { width, height } = box.current.getBoundingClientRect();
    setHeldSize({ width, height });
    setUndoingId(id);
    undoneAt.current = performance.now();
    notice.onUndo?.();
  }, [id, isUndoing, notice]);

  const reload = () => {
    if (performance.now() - undoneAt.current < DOUBLE_CLICK_MS) return;
    window.location.reload();
  };

  let action = <span className="canvas-toast__spacer" />;
  if (notice.onUndo) {
    action = (
      <button type="button" aria-disabled={isUndoing} onClick={undo}>
        {t("widgets_undo")}
      </button>
    );
  } else if (notice.problem === "conflict") {
    action = (
      <button type="button" onClick={reload}>
        {t("reload")}
      </button>
    );
  }

  return (
    <div
      className="saved-layout-toast"
      style={area}
      onPointerEnter={({ pointerType }) =>
        setIsPointed(pointerType !== "touch")
      }
      onPointerLeave={() => setIsPointed(false)}
      onFocus={({ target }) =>
        setFocusedId(target.matches(":focus-visible") ? id : null)
      }
      onBlur={() => setFocusedId(null)}
    >
      <div
        key={id}
        ref={box}
        className="canvas-toast"
        role={notice.problem ? "alert" : "status"}
        style={{
          minWidth: `min(${heldSize.width}px, 100%)`,
          minHeight: heldSize.height || undefined,
        }}
      >
        <span>{notice.text}</span>
        {action}
      </div>
    </div>
  );
}

let root: Root | null = null;
let lastId = 0;

export function showSavedLayoutNotice(notice: SavedLayoutNotice) {
  root ??= createRoot(document.body.appendChild(document.createElement("div")));
  lastId += 1;
  const id = lastId;
  const close = () => {
    if (id === lastId) root?.render(null);
  };
  root.render(<SavedLayoutToast id={id} notice={notice} onClose={close} />);
}
