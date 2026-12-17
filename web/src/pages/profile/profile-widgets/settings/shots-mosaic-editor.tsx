import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { XIcon } from "@primer/octicons-react";
import cn from "classnames";
import type { ProfileScreenshot } from "@types";
import { mosaic } from "../widgets/shot-mosaic";
import {
  cropOf,
  cropStyle,
  shotBox,
  type ShotCrop,
  type ShotsSettings,
} from "../widgets/shots-settings-model";

const DRAG_THRESHOLD = 5;
const PREVIEW_HEIGHT = 220;

const clamp = (value: number, min: number, max: number) =>
  Math.min(max, Math.max(min, value));

interface MosaicEditorProps {
  shots: ProfileScreenshot[];
  config: ShotsSettings;
  size: { w: number; h: number };
  cropId: string | null;
  onCropId: (id: string | null) => void;
  onOrder: (ids: string[]) => void;
  onRemove: (id: string) => void;
  onCrop: (id: string, crop: ShotCrop) => void;
}

function follow(onMove: (event: PointerEvent) => void, onEnd: () => void) {
  const end = () => {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", end);
    window.removeEventListener("pointercancel", end);
    onEnd();
  };
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", end);
  window.addEventListener("pointercancel", end);
}

export function ShotsMosaicEditor({
  shots,
  config,
  size,
  cropId,
  onCropId,
  onOrder,
  onRemove,
  onCrop,
}: Readonly<MosaicEditorProps>) {
  const { t } = useTranslation("user_profile");
  const [dragId, setDragId] = useState<string | null>(null);
  const boardRef = useRef<HTMLDivElement>(null);
  const box = shotBox(size);
  const tiles = mosaic(
    shots.length,
    box.width >= box.height,
    config.big === "end",
  );
  const ids = shots.map((shot) => shot.id);

  const startSwap = (event: React.PointerEvent, id: string) => {
    const origin = { x: event.clientX, y: event.clientY };
    let moved = false;
    let target: string | null = null;
    follow(
      (move) => {
        if (
          !moved &&
          Math.hypot(move.clientX - origin.x, move.clientY - origin.y) >
            DRAG_THRESHOLD
        ) {
          moved = true;
          setDragId(id);
        }
        const hit = document
          .elementFromPoint(move.clientX, move.clientY)
          ?.closest<HTMLElement>("[data-shot]");
        target = hit?.dataset.shot ?? null;
      },
      () => {
        setDragId(null);
        if (!moved) {
          onCropId(cropId === id ? null : id);
          return;
        }
        if (target && target !== id) {
          const next = [...ids];
          const from = next.indexOf(id);
          const to = next.indexOf(target);
          [next[from], next[to]] = [next[to], next[from]];
          onOrder(next);
        }
      },
    );
  };

  const startPan = (event: React.PointerEvent, id: string) => {
    const frame = event.currentTarget.getBoundingClientRect();
    const start = cropOf(config.crops, id);
    const origin = { x: event.clientX, y: event.clientY };
    follow(
      (move) => {
        const dx = ((move.clientX - origin.x) / frame.width) * 100;
        const dy = ((move.clientY - origin.y) / frame.height) * 100;
        onCrop(id, {
          ...start,
          x: clamp(start.x - dx / start.z, 0, 100),
          y: clamp(start.y - dy / start.z, 0, 100),
        });
      },
      () => {},
    );
  };

  return (
    <div
      ref={boardRef}
      className="shots-editor"
      style={{
        aspectRatio: `${box.width} / ${box.height}`,
        width: `min(100%, ${Math.round((PREVIEW_HEIGHT * box.width) / box.height)}px)`,
      }}
    >
      {shots.map((shot, index) => {
        const isCrop = shot.id === cropId;
        const tile = tiles[index];
        return (
          <div
            key={shot.id}
            data-shot={shot.id}
            role="button"
            tabIndex={0}
            aria-label={
              index === 0
                ? t("widget_shots_crop_big")
                : t("widget_shots_crop_n", { n: index + 1 })
            }
            title={
              isCrop
                ? t("widget_shots_crop_drag")
                : t("widget_shots_chip_title")
            }
            className={cn("shots-editor__tile", {
              "shots-editor__tile--on": isCrop,
              "shots-editor__tile--dim": cropId && !isCrop,
              "shots-editor__tile--drag": dragId === shot.id,
            })}
            style={{
              left: `${tile.x}%`,
              top: `${tile.y}%`,
              width: `${tile.w}%`,
              height: `${tile.h}%`,
            }}
            onPointerDown={(event) =>
              isCrop ? startPan(event, shot.id) : startSwap(event, shot.id)
            }
            onKeyDown={(event) => {
              if (event.key === "Enter") onCropId(isCrop ? null : shot.id);
            }}
          >
            <span className="shots-editor__image">
              <img
                src={shot.thumbnailUrl ?? undefined}
                alt=""
                draggable={false}
                style={cropStyle(cropOf(config.crops, shot.id))}
              />
            </span>
            <span className="shots-editor__number">{index + 1}</span>
            <button
              type="button"
              className="shots-editor__remove"
              aria-label={t("widget_shots_remove")}
              onPointerDown={(event) => event.stopPropagation()}
              onClick={() => onRemove(shot.id)}
            >
              <XIcon size={12} />
            </button>
          </div>
        );
      })}
    </div>
  );
}
