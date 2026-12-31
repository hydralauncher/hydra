import { useContext, useEffect, useEffectEvent } from "react";
import {
  UNSAFE_NavigationContext as NavigationContext,
  useNavigate,
} from "react-router";
import { setHistoryHold } from "@renderer/history-hold";
import { isPlainLeftClick } from "../is-plain-left-click";

const historyIndex = (): number | null => window.history.state?.idx ?? null;

export function useHeldNavigation(
  isActive: boolean,
  onHold: (resume: () => void) => void
) {
  const { navigator } = useContext(NavigationContext);
  const navigate = useNavigate();
  const hold = useEffectEvent(onHold);
  const follow = useEffectEvent((link: HTMLAnchorElement) => {
    if (link.isConnected) link.click();
    else void navigate(`${link.pathname}${link.search}${link.hash}`);
  });

  useEffect(() => {
    if (!isActive) return undefined;
    const page = window.location.pathname;
    const { push, replace } = navigator;
    let index = historyIndex();
    let isReturning = false;

    const holdLink = (event: MouseEvent) => {
      if (!(event.target instanceof Element) || !isPlainLeftClick(event)) {
        return;
      }
      const link = event.target.closest<HTMLAnchorElement>("a[href]");
      if (
        !link ||
        (link.target && link.target !== "_self") ||
        link.origin !== window.location.origin ||
        link.pathname === page
      ) {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      hold(() => follow(link));
    };

    const holdHistory = (event: PopStateEvent) => {
      if (isReturning) {
        isReturning = false;
        event.stopImmediatePropagation();
        return;
      }
      const next = historyIndex();
      if (
        window.location.pathname === page ||
        index === null ||
        next === null
      ) {
        index = next;
        return;
      }
      const steps = next - index;
      if (steps === 0) return;
      event.stopImmediatePropagation();
      isReturning = true;
      window.history.go(-steps);
      hold(() => window.history.go(steps));
    };

    const holdCall =
      (go: typeof push): typeof push =>
      (to, state, options) => {
        const target = navigator.createHref(to);
        if (new URL(target, window.location.href).pathname !== page) {
          hold(() => go(to, state, options));
          return;
        }
        go(to, state, options);
        index = historyIndex();
      };

    navigator.push = holdCall(push);
    navigator.replace = holdCall(replace);
    document.addEventListener("click", holdLink, true);
    setHistoryHold(holdHistory);
    return () => {
      navigator.push = push;
      navigator.replace = replace;
      document.removeEventListener("click", holdLink, true);
      setHistoryHold(null);
    };
  }, [isActive, navigator]);
}
