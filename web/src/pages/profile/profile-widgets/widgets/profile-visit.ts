import { createContext } from "react";

/** One visit to one profile. It outlives the widgets, which unmount with their tab. */
export interface ProfileVisit {
  isAutoplayDone: boolean;
}

export const startProfileVisit = (): ProfileVisit => ({
  isAutoplayDone: false,
});

export const ProfileVisitContext = createContext<ProfileVisit | null>(null);
