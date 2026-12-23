import { useEffect } from "react";

const VARS = ["--pw-area-left", "--pw-area-right", "--pw-area-top"] as const;

export function usePageArea(active: boolean) {
  useEffect(() => {
    if (!active) return;
    const container = document.querySelector<HTMLElement>(".container");
    const header = document.querySelector<HTMLElement>(".app-header");
    const style = document.body.style;
    const update = () => {
      const page = document.documentElement.getBoundingClientRect();
      const box = container?.getBoundingClientRect();
      const top = header?.getBoundingClientRect().bottom ?? 0;
      style.setProperty(VARS[0], `${box?.left ?? 0}px`);
      style.setProperty(VARS[1], `${box ? page.right - box.right : 0}px`);
      style.setProperty(VARS[2], `${Math.max(0, top)}px`);
    };
    update();
    let frame = 0;
    const observer = new ResizeObserver(() => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(update);
    });
    if (container) observer.observe(container);
    window.addEventListener("resize", update);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      window.removeEventListener("resize", update);
      for (const name of VARS) style.removeProperty(name);
    };
  }, [active]);
}
