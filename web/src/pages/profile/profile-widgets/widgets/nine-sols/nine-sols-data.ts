export const amount = (value: unknown): number | null =>
  typeof value === "number" && Number.isFinite(value) && value >= 0
    ? value
    : null;

export const readIds = (value: unknown): Set<string> =>
  new Set(
    Array.isArray(value)
      ? value.filter((id): id is string => typeof id === "string")
      : []
  );

export interface Owned {
  owned: boolean[];
  total: number;
}

/** Which rows of a game table the player has, or null when there are none. */
export const ownedOf = (
  value: unknown,
  table: readonly (readonly [id: string, ...rest: unknown[]])[]
): Owned | null => {
  const ids = readIds(value);
  const owned = table.map(([id]) => ids.has(id));
  const total = owned.filter(Boolean).length;
  return total ? { owned, total } : null;
};

const two = (value: number) => String(value).padStart(2, "0");

const hoursAndMinutes = (seconds: number) => {
  const minutes = Math.floor(seconds / 60);
  return { hours: Math.floor(minutes / 60), minutes: two(minutes % 60) };
};

export const playtime = (seconds: number) => {
  const { hours, minutes } = hoursAndMinutes(seconds);
  return `${hours}:${minutes}`;
};

export const playtimeParts = hoursAndMinutes;

export const clock = (seconds: number) => {
  const total = Math.round(seconds);
  const { hours, minutes } = hoursAndMinutes(total);
  return hours
    ? `${hours}:${minutes}:${two(total % 60)}`
    : `${Number(minutes)}:${two(total % 60)}`;
};
