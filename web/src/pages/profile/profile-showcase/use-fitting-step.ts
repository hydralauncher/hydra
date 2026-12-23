import { useCallback, useLayoutEffect, useRef, useState } from "react";

export function useFittingStep(lastStep: number) {
  const actionsRef = useRef<HTMLDivElement>(null);
  const [step, setStep] = useState(0);

  const fit = useCallback(() => {
    const actions = actionsRef.current;
    const row = actions?.parentElement;
    if (!actions || !row) return;
    const nav = row.querySelector("nav");
    const isCut = () => nav !== null && nav.scrollWidth > nav.clientWidth;

    let nextStep = 0;
    actions.dataset.step = "0";
    row.removeAttribute("data-tight");

    while (isCut()) {
      row.setAttribute("data-tight", "");
      if (!isCut()) break;
      row.removeAttribute("data-tight");
      if (nextStep === lastStep) break;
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
