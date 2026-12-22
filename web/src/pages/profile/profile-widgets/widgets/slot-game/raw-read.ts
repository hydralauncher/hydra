import { isRecord } from "./slot-section";

export type Raw = Record<string, unknown>;

const SAFE_ID = /^[A-Za-z0-9_:.-]+$/;

export const readNum = (source: Raw, key: string, fallback = 0): number => {
  const value = source[key];
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
};

export const readOptionalNum = (source: Raw, key: string): number | null => {
  const value = source[key];
  return typeof value === "number" && Number.isFinite(value) ? value : null;
};

export const readFlag = (
  source: Raw,
  key: string,
  fallback = false
): boolean => {
  const value = source[key];
  return typeof value === "boolean" ? value : fallback;
};

export const isSafeId = (value: unknown): value is string =>
  typeof value === "string" && SAFE_ID.test(value);

export const readId = (source: Raw, key: string): string => {
  const value = source[key];
  return isSafeId(value) ? value : "";
};

export const readRecords = (value: unknown): Raw[] =>
  Array.isArray(value) ? value.filter(isRecord) : [];

export const mapRecords = <T>(
  value: unknown,
  read: (item: Raw) => T | null
): T[] =>
  readRecords(value).flatMap((item) => {
    const parsed = read(item);
    return parsed ? [parsed] : [];
  });
