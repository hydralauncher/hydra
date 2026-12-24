import type { ReactNode } from "react";

interface MissionsSectionProps {
  title: string;
  chip?: string;
  hint?: string;
  children: ReactNode;
}

export function MissionsSection({
  title,
  chip,
  hint,
  children,
}: Readonly<MissionsSectionProps>) {
  return (
    <section className="missions-section">
      <header className="missions-section__header">
        <h2>{title}</h2>
        {chip && <span className="missions-section__chip">{chip}</span>}
        {hint && <span className="missions-section__hint">{hint}</span>}
      </header>
      {children}
    </section>
  );
}
