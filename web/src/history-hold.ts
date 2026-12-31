type HistoryHold = (event: PopStateEvent) => void;

let currentHold: HistoryHold | null = null;

window.addEventListener("popstate", (event) => currentHold?.(event));

export const setHistoryHold = (hold: HistoryHold | null) => {
  currentHold = hold;
};
