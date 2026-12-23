import type { ReactNode } from "react";
import type { Icon } from "@primer/octicons-react";
import "./tab-empty.scss";

interface TabEmptyProps {
  icon: Icon;
  title: string;
  text?: ReactNode;
  children?: ReactNode;
}

export function TabEmpty({
  icon: EmptyIcon,
  title,
  text,
  children,
}: Readonly<TabEmptyProps>) {
  return (
    <div className="showcase-empty">
      <span className="showcase-empty__icon">
        <EmptyIcon size={20} />
      </span>
      <h3 className="showcase-empty__title">{title}</h3>
      {text && <p className="showcase-empty__text">{text}</p>}
      {children}
    </div>
  );
}
