import type { WidgetSettings } from "../../layout/layout-document";
import {
  enumValues,
  maxOf,
  readBool,
  readEnum,
} from "../../layout/layout-rules";
import { readGameRef, type GameRef } from "../favgames-settings-model";
import type { CaseScans, GameCase } from "./case-api";

export type CaseAngle = "front" | "quarter" | "spine" | "back";
export type CaseCondition = "mint" | "played" | "loved";
export type CaseBackground = "dots" | "art" | "highlight";
export type CaseCaption = "name" | "logo" | "none";

export interface CaseSettings {
  game: GameRef | null;
  region: string | null;
  angle: CaseAngle;
  condition: CaseCondition;
  background: CaseBackground;
  caption: CaseCaption;
  details: boolean;
  turntable: boolean;
  hover: boolean;
  drag: boolean;
}

const TYPE = "case";

const readRegion = (value: unknown) =>
  typeof value === "string" && enumValues(TYPE, "region").includes(value)
    ? value
    : null;

export function readCaseSettings(settings: WidgetSettings): CaseSettings {
  return {
    game: readGameRef(settings.game, maxOf(TYPE, "game", "maxLength")),
    region: readRegion(settings.region),
    angle: readEnum<CaseAngle>(TYPE, "angle", settings.angle),
    condition: readEnum<CaseCondition>(TYPE, "condition", settings.condition),
    background: readEnum<CaseBackground>(
      TYPE,
      "background",
      settings.background
    ),
    caption: readEnum<CaseCaption>(TYPE, "caption", settings.caption),
    details: readBool(TYPE, "details", settings.details),
    turntable: readBool(TYPE, "turntable", settings.turntable),
    hover: readBool(TYPE, "hover", settings.hover),
    drag: readBool(TYPE, "drag", settings.drag),
  };
}

export function normalizeCaseSettings(
  settings: WidgetSettings
): WidgetSettings {
  const { game, region, ...rest } = readCaseSettings(settings);
  return {
    ...(game ? { game } : {}),
    ...(region ? { region } : {}),
    ...rest,
  };
}

/** The scans of the chosen region, or the most complete set. */
export const scansOf = (found: GameCase, region: string | null): CaseScans =>
  found.regions.find((scans) => scans.region === region) ?? found.art;
