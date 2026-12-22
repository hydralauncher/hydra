import type { ReactNode } from "react";
import { CheckIcon, CloudIcon } from "@primer/octicons-react";
import cn from "classnames";
import "./setting-controls.scss";

interface SettingFieldProps {
  label?: ReactNode;
  count?: string;
  hint?: string;
  children?: ReactNode;
}

export function SettingField({
  label,
  count,
  hint,
  children,
}: Readonly<SettingFieldProps>) {
  return (
    <div className="widget-settings__field">
      {label && (
        <span className="widget-settings__label">
          {label}
          {count && <em className="widget-settings__count">{count}</em>}
        </span>
      )}
      {hint && <p className="widget-settings__hint">{hint}</p>}
      {children}
    </div>
  );
}

export function CloudTag({ label }: Readonly<{ label: string }>) {
  return (
    <em className="setting-segmented__tag">
      <CloudIcon size={10} />
      {label}
    </em>
  );
}

export function NoSaveTag({ label }: Readonly<{ label: string }>) {
  return (
    <em className="setting-segmented__tag setting-segmented__tag--plain">
      {label}
    </em>
  );
}

interface SegmentOption<T extends string> {
  value: T;
  label: string;
  glyph?: string;
  isDisabled?: boolean;
  title?: string;
  tag?: string;
  onBlocked?: () => void;
}

interface SegmentedProps<T extends string> {
  label: string;
  value: T;
  options: readonly SegmentOption<T>[];
  onChange: (value: T) => void;
}

export function Segmented<T extends string>({
  label,
  value,
  options,
  onChange,
}: Readonly<SegmentedProps<T>>) {
  return (
    <div className="setting-segmented" role="radiogroup" aria-label={label}>
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          role="radio"
          aria-checked={option.value === value}
          aria-disabled={option.isDisabled}
          title={option.title}
          className={cn({
            "setting-segmented--on": option.value === value,
            "setting-segmented--disabled": option.isDisabled,
          })}
          onClick={() => {
            if (option.isDisabled) option.onBlocked?.();
            else onChange(option.value);
          }}
        >
          {option.glyph && (
            <i className={cn("setting-glyph", option.glyph)} aria-hidden />
          )}
          {option.label}
          {option.tag && <CloudTag label={option.tag} />}
        </button>
      ))}
    </div>
  );
}

interface CheckRowProps {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}

export function CheckRow({
  label,
  checked,
  onChange,
}: Readonly<CheckRowProps>) {
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={checked}
      className="setting-check"
      onClick={() => onChange(!checked)}
    >
      <span
        className={cn("setting-check__box", {
          "setting-check__box--on": checked,
        })}
      >
        <CheckIcon size={12} />
      </span>
      {label}
    </button>
  );
}
