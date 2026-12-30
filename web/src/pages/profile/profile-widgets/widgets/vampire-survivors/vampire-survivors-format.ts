const SHORT_FROM = 10_000;

export const shortNumber = (language: string, value: number) =>
  new Intl.NumberFormat(
    language,
    value < SHORT_FROM
      ? { maximumFractionDigits: 0 }
      : { notation: "compact", maximumFractionDigits: 1 }
  ).format(value);

const unit = (language: string, value: number, name: "hour" | "minute") =>
  new Intl.NumberFormat(language, {
    style: "unit",
    unit: name,
    unitDisplay: "narrow",
  }).format(value);

export function playTime(language: string, minutes: number) {
  const whole = Math.floor(minutes);
  const hours = Math.floor(whole / 60);
  return hours
    ? `${unit(language, hours, "hour")} ${unit(language, whole % 60, "minute")}`
    : unit(language, whole, "minute");
}
