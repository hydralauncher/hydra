import type { PointerEvent } from "react";

export function Track({
  className,
  onMove,
}: Readonly<{ className: string; onMove: (share: number) => void }>) {
  const move = ({ currentTarget, clientX, clientY }: PointerEvent) => {
    const { left, top, width, height } = currentTarget.getBoundingClientRect();
    const reach = width ** 2 + height ** 2;
    if (!reach) return;
    const share = ((clientX - left) * width + (clientY - top) * height) / reach;
    onMove(Math.max(0, Math.min(1, share)));
  };
  return (
    <span
      className={className}
      aria-hidden="true"
      onPointerDown={(event) => {
        event.currentTarget.setPointerCapture(event.pointerId);
        move(event);
      }}
      onPointerMove={(event) => {
        if (event.currentTarget.hasPointerCapture(event.pointerId)) move(event);
      }}
    />
  );
}
