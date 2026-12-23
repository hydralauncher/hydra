import { useCallback, useLayoutEffect, useRef, useState } from "react";

export function useFittingStep(lastStep: number) {
  const actionsRef = useRef<HTMLDivElement>(null);
  const [step, setStep] = useState(0);

  const fit = useCallback(() => {
    const actions = actionsRef.current;
    if (!actions) return;
    const nav = actions.parentElement?.querySelector("nav");

    let nextStep = 0;
    actions.dataset.step = "0";
    while (nav && nextStep < lastStep && nav.scrollWidth > nav.clientWidth) {
      nextStep++;
      actions.dataset.step = String(nextStep);
    }
    setStep(nextStep);
  }, [lastStep]);

  useLayoutEffect(fit);

  useLayoutEffect(() => {
    const row = actionsRef.current?.parentElement;
    if (!row) return undefined;
    const observer = new ResizeObserver(fit);
    observer.observe(row);
    const list = row.querySelector("nav")?.firstElementChild;
    if (list) observer.observe(list);
    return () => observer.disconnect();
  }, [fit]);

  return { actionsRef, step };
}
