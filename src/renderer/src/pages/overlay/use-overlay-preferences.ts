import { useEffect } from "react";

import { setUserPreferences } from "@renderer/features";
import { useAppDispatch, useAppSelector } from "@renderer/hooks";
import type { UserPreferences } from "@types";

const electron = globalThis.electron as Electron;

export const useOverlayPreferences = (): UserPreferences | null => {
  const dispatch = useAppDispatch();
  const preferences = useAppSelector((state) => state.userPreferences.value);

  useEffect(() => {
    return electron.onUserPreferencesUpdated((value) => {
      dispatch(setUserPreferences(value ?? null));
    });
  }, [dispatch]);

  useEffect(() => {
    if (preferences) return;

    let cancelled = false;

    void electron
      .getUserPreferences()
      .then((value) => {
        if (!cancelled) dispatch(setUserPreferences(value ?? null));
      })
      .catch(() => undefined);

    return () => {
      cancelled = true;
    };
  }, [dispatch, preferences]);

  return preferences;
};
