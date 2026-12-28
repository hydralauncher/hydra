import { createGameText } from "../slot-game/game-text";
import { isRecord } from "../slot-game/slot-section";

/** Where an object is inside its picture, which also holds its shadow. */
export type Anchor = readonly [
  centreX: number,
  centreY: number,
  width: number,
  height: number,
];

export interface Re7Anchors {
  anchors: Record<string, Anchor>;
}

const EMPTY: Re7Anchors = { anchors: {} };

const isAnchors = (value: unknown): value is Re7Anchors =>
  isRecord(value) && isRecord(value.anchors);

export const hasAnchors = ({ anchors }: Re7Anchors) =>
  Object.keys(anchors).length > 0;

export const useRe7Anchors = createGameText(EMPTY, isAnchors);
