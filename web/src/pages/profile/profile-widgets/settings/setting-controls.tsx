import type { ReactNode } from "react";
import { CheckIcon } from "@primer/octicons-react";
import cn from "classnames";

interface SettingFieldProps {
  label?: ReactNode;
  hint?: string;
  children?: ReactNode;
}

export function SettingField({
  label,
  hint,
  children,
}: Readonly<SettingFieldProps>) {
  return (
    <div className="fl">
      {label && <span>{label}</span>}
      {hint && <p className="phint">{hint}</p>}
      {children}
    </div>
  );
}

interface Option<T extends string> {
  value: T;
  label: string;
  sub?: string;
}

interface ChoiceProps<T extends string> {
  value: T;
  options: readonly Option<T>[];
  onChange: (value: T) => void;
  label: string;
}

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
}: Readonly<ChoiceProps<T>>) {
  return (
    <div className="seg" role="radiogroup" aria-label={label}>
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          role="radio"
          aria-checked={option.value === value}
          className={option.value === value ? "on" : ""}
          onClick={() => onChange(option.value)}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

export function RadioList<T extends string>({
  value,
  options,
  onChange,
  label,
}: Readonly<ChoiceProps<T>>) {
  return (
    <div className="rl" role="radiogroup" aria-label={label}>
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          role="radio"
          aria-checked={option.value === value}
          className={cn("ri", { "ri--on": option.value === value })}
          onClick={() => onChange(option.value)}
        >
          <span className="ri__r" aria-hidden="true" />
          <span className="ri__t">
            <b>{option.label}</b>
            {option.sub && <span>{option.sub}</span>}
          </span>
        </button>
      ))}
    </div>
  );
}

interface CheckRowProps {
  checked: boolean;
  label: string;
  onChange: (checked: boolean) => void;
}

export function CheckRow({
  checked,
  label,
  onChange,
}: Readonly<CheckRowProps>) {
  return (
    <button
      type="button"
      className="ckr"
      role="checkbox"
      aria-checked={checked}
      onClick={() => onChange(!checked)}
    >
      <span className={cn("cbx", { "cbx-on": checked })}>
        <CheckIcon size={12} className="ic" />
      </span>
      {label}
    </button>
  );
}
