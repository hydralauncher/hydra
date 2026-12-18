import { useSyncExternalStore } from "react";

export const PROFILE_CHANGED_EVENT = "hydra:profile-changed";

let generation = 0;
const listeners = new Set<() => void>();

if (typeof window !== "undefined") {
  window.addEventListener(PROFILE_CHANGED_EVENT, () => {
    generation += 1;
    listeners.forEach((listener) => listener());
  });
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

export const profileGeneration = () => generation;

export function useProfileGeneration() {
  return useSyncExternalStore(subscribe, profileGeneration, () => 0);
}
