import { isRecord } from "../slot-game/slot-section";

export const count = (value: unknown): number =>
  typeof value === "number" && Number.isFinite(value) && value > 0 ? value : 0;

export const orNull = (value: number): number | null => value || null;

export const readIds = (value: unknown): Set<number> =>
  new Set(
    Array.isArray(value)
      ? value.filter((id): id is number => typeof id === "number")
      : []
  );

export const readTallies = (value: unknown): [id: number, count: number][] =>
  Array.isArray(value)
    ? value
        .filter(isRecord)
        .map((item): [number, number] => [count(item.id), count(item.count)])
        .filter(([id, total]) => id > 0 && total > 0)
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
