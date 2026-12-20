import cn from "classnames";

interface WidgetEmptyProps {
  label: string;
  text: string;
  flush?: boolean;
}

export function WidgetEmpty({
  label,
  text,
  flush = false,
}: Readonly<WidgetEmptyProps>) {
  return (
    <div className={cn("w__in", { "w__in--pad": flush })}>
      <span className="lbl">{label}</span>
      <span className="sp" />
      <span className="meta">{text}</span>
    </div>
  );
}
