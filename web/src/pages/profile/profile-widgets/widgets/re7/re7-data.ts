import { isRecord } from "../slot-game/slot-section";

type Data = Record<string, unknown>;

export const count = (value: unknown): number =>
  typeof value === "number" && Number.isFinite(value) && value > 0 ? value : 0;

export const orNull = (value: number): number | null => value || null;

export const readTotal = (data: Data) => orNull(count(data.total));

export const readIds = (value: unknown): string[] =>
  Array.isArray(value)
    ? value.filter((id): id is string => typeof id === "string")
    : [];

export interface StageTime {
  stage: number;
  seconds: number;
}

export const readStages = (value: unknown): StageTime[] =>
  Array.isArray(value)
    ? value
        .filter(isRecord)
        .map((item) => ({
          stage: count(item.stage),
          seconds: count(item.clearTimeSeconds),
        }))
        .filter((item) => item.stage > 0 && item.seconds > 0)
        .sort((a, b) => a.stage - b.stage)
    : [];

const two = (value: number) => String(value).padStart(2, "0");

export const clock = (seconds: number) => {
  const total = Math.floor(seconds);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor(total / 60) % 60;
  return hours
    ? `${hours}:${two(minutes)}:${two(total % 60)}`
    : `${minutes}:${two(total % 60)}`;
};

/** The same small number every time for one seed, from -1 to 1. */
export const jitter = (seed: number) => {
  const value = Math.sin(seed * 127.1 + 311.7) * 43758.5453;
  return (value - Math.floor(value)) * 2 - 1;
};

const MINUTE = 60;

/** Whole hours and minutes, and at least one minute. */
export const hoursAndMinutes = (seconds: number) => {
  const total = Math.max(1, Math.round(seconds / MINUTE));
  return { hours: Math.floor(total / 60), minutes: total % 60 };
};
