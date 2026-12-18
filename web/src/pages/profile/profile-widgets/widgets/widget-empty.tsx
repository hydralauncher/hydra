interface WidgetEmptyProps {
  label: string;
  text: string;
}

export function WidgetEmpty({ label, text }: Readonly<WidgetEmptyProps>) {
  return (
    <div className="widget-empty">
      <span className="widget-text__label">{label}</span>
      <span className="widget-text__meta">{text}</span>
    </div>
  );
}
