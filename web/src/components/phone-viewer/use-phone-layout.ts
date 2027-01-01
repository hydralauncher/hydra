import { useSyncExternalStore } from "react";

export type PhoneLayout = "upright" | "rotated";

const uprightQuery = window.matchMedia("(max-width: 719px)");
const rotatedQuery = window.matchMedia(
  "(orientation: landscape) and (min-width: 480px) and (max-height: 500px) and (pointer: coarse)"
);

const subscribe = (onChange: () => void) => {
  uprightQuery.addEventListener("change", onChange);
  rotatedQuery.addEventListener("change", onChange);
  return () => {
    uprightQuery.removeEventListener("change", onChange);
    rotatedQuery.removeEventListener("change", onChange);
  };
};

const getLayout = (): PhoneLayout | null => {
  if (rotatedQuery.matches) return "rotated";
  return uprightQuery.matches ? "upright" : null;
};

export const usePhoneLayout = () => useSyncExternalStore(subscribe, getLayout);
