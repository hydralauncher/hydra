import {
  createContext,
  useContext,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { userProfileContext } from "@renderer/context";
import {
  getBackgroundSettings,
  getShownMode,
  type ProfileBackgroundSettings,
} from "./profile-background";

export interface BackgroundDraft {
  settings: ProfileBackgroundSettings;
  image: string | null;
}

const DraftContext = createContext<BackgroundDraft | null>(null);
const SetDraftContext = createContext<(draft: BackgroundDraft | null) => void>(
  () => {}
);

export function BackgroundDraftProvider({
  children,
}: Readonly<{ children: ReactNode }>) {
  const [draft, setDraft] = useState<BackgroundDraft | null>(null);

  return (
    <SetDraftContext.Provider value={setDraft}>
      <DraftContext.Provider value={draft}>{children}</DraftContext.Provider>
    </SetDraftContext.Provider>
  );
}

export const useSetBackgroundDraft = () => useContext(SetDraftContext);

export function useProfileBackground() {
  const draft = useContext(DraftContext);
  const { userProfile, backgroundImage } = useContext(userProfileContext);

  return useMemo(() => {
    const settings = draft?.settings ?? getBackgroundSettings(userProfile);
    const image = (draft ? draft.image : backgroundImage) || null;
    return {
      settings,
      image,
      mode: getShownMode(settings.mode, Boolean(image)),
    };
  }, [draft, userProfile, backgroundImage]);
}
