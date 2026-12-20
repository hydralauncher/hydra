import type { WidgetSize } from "./grid-model";

export interface SettingRule {
  kind: string;
  values?: readonly string[];
  maxLength?: number;
  maxItems?: number;
  nameMaxLength?: number;
  length?: number;
  minZoom?: number;
  maxZoom?: number;
  maxPercent?: number;
  hostPattern?: string;
}

export interface WidgetRule {
  sizes: readonly WidgetSize[];
  singleton: boolean;
  cloudOnly: boolean;
  settingsVersion: number;
  defaults: Record<string, unknown>;
  settings: Record<string, SettingRule>;
}

export interface LayoutRules {
  rulesVersion: string;
  schemaVersion: number;
  columns: number;
  maxRows: number;
  maxWidgets: number;
  widgetIdPattern: string;
  activityWeeks: number;
  widgets: Record<string, WidgetRule>;
}

let current: LayoutRules | null = null;
let widgetIdRegExp: RegExp | null = null;

export const isLayoutRules = (value: unknown): value is LayoutRules => {
  if (!value || typeof value !== "object") return false;
  const rules = value as Partial<LayoutRules>;
  return (
    typeof rules.maxRows === "number" &&
    typeof rules.maxWidgets === "number" &&
    typeof rules.widgetIdPattern === "string" &&
    Boolean(rules.widgets) &&
    typeof rules.widgets === "object"
  );
};

export const setLayoutRules = (rules: LayoutRules | null) => {
  current = rules;
  widgetIdRegExp = null;
  if (rules) {
    try {
      widgetIdRegExp = new RegExp(rules.widgetIdPattern);
    } catch {
      widgetIdRegExp = null;
    }
  }
};

export const getLayoutRules = () => current;

export const hasLayoutRules = () => current !== null;

export const schemaVersion = () => current?.schemaVersion ?? 0;

export const columns = () => current?.columns ?? 0;

export const settingsVersionOf = (type: string) =>
  widgetRule(type)?.settingsVersion ?? 0;

export const maxRows = () => current?.maxRows ?? 0;

export const maxWidgets = () => current?.maxWidgets ?? 0;

export const activityWeeks = () => current?.activityWeeks ?? 0;

export const widgetRule = (type: string): WidgetRule | null =>
  current?.widgets[type] ?? null;

export const isValidWidgetId = (id: string) =>
  widgetIdRegExp ? widgetIdRegExp.test(id) : false;

export const hasWidgetRule = (type: string) => widgetRule(type) !== null;

export const widgetSizes = (type: string): readonly WidgetSize[] =>
  widgetRule(type)?.sizes ?? [];

export const isSingleton = (type: string) =>
  widgetRule(type)?.singleton ?? false;

export const isCloudOnly = (type: string) =>
  widgetRule(type)?.cloudOnly ?? false;

export const widgetDefaults = (type: string): Record<string, unknown> => ({
  ...(widgetRule(type)?.defaults ?? {}),
});

export const settingRule = (type: string, key: string): SettingRule | null =>
  widgetRule(type)?.settings[key] ?? null;

export const enumValues = (type: string, key: string): readonly string[] => {
  const rule = settingRule(type, key);
  return rule?.kind === "enum" ? (rule.values ?? []) : [];
};

export const enumDefault = (type: string, key: string): string | null => {
  const fallback = widgetRule(type)?.defaults[key];
  if (typeof fallback === "string") return fallback;
  return enumValues(type, key)[0] ?? null;
};

export function readEnum<T extends string>(
  type: string,
  key: string,
  value: unknown
): T {
  const values = enumValues(type, key);
  if (typeof value === "string" && values.includes(value)) return value as T;
  return (enumDefault(type, key) ?? "") as T;
}

export const maxOf = (
  type: string,
  key: string,
  field:
    | "maxLength"
    | "maxItems"
    | "nameMaxLength"
    | "length"
    | "maxZoom"
    | "maxPercent"
): number => settingRule(type, key)?.[field] ?? Number.POSITIVE_INFINITY;

export const minOf = (type: string, key: string, field: "minZoom"): number =>
  settingRule(type, key)?.[field] ?? Number.NEGATIVE_INFINITY;

export function readBool(type: string, key: string, value: unknown): boolean {
  if (typeof value === "boolean") return value;
  return widgetRule(type)?.defaults[key] === true;
}

export function readId(type: string, key: string, value: unknown) {
  if (typeof value !== "string" || !value) return null;
  return value.length <= maxOf(type, key, "maxLength") ? value : null;
}

export function readText(type: string, key: string, value: unknown) {
  return typeof value === "string"
    ? value.slice(0, maxOf(type, key, "maxLength"))
    : "";
}

export function allowedOptions<Option extends { value: string }>(
  type: string,
  key: string,
  options: readonly Option[]
): Option[] {
  const values = enumValues(type, key);
  if (values.length === 0) return [...options];
  return options.filter((option) => values.includes(option.value));
}
