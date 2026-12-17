import type { ReactNode } from "react";

interface WidgetEmptyProps {
  icon: ReactNode;
  text: string;
}

export function WidgetEmpty({ icon, text }: Readonly<WidgetEmptyProps>) {
  return (
    <div className="widget-empty">
      <span className="widget-empty__icon">{icon}</span>
      <p className="widget-empty__text">{text}</p>
    </div>
  );
}
