import { widgetSizes } from "../../layout/layout-rules";

export function pickSizeKey<K extends string>(
  type: string,
  size: { w: number; h: number },
  fallback: readonly K[],
  isKey: (key: string) => key is K
): K {
  const ruled = widgetSizes(type)
    .map(([w, h]) => `${w}x${h}`)
    .filter(isKey);
  const keys = ruled.length > 0 ? ruled : fallback;
  const wanted = `${size.w}x${size.h}`;
  const exact = keys.find((key) => key === wanted);
  if (exact) return exact;
  const width = (key: string) => Number(key.split("x")[0]);
  const sameHeight = keys
    .filter((key) => key.endsWith(`x${size.h}`))
    .sort((a, b) => width(a) - width(b));
  return sameHeight[0] ?? keys[0] ?? fallback[0];
}
