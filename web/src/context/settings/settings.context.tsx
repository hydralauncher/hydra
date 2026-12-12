import { createContext, useCallback, useEffect, useRef, useState } from "react";

import { setUserPreferences } from "@renderer/features";
import { useAppDispatch } from "@renderer/hooks";
import { levelDBService } from "@renderer/services/leveldb.service";
import type { UserBlocks, UserPreferences } from "@types";
import { useNavigate, useParams, useSearchParams } from "react-router";
import {
  buildSettingsPath,
  settingsCategoryFromSlug,
  type SettingsCategoryId,
} from "@shared";

import { SETTINGS_CATEGORY_STORAGE_KEY } from "@renderer/session-state";

import { bridge } from "@renderer/platform";

export type { SettingsCategoryId };

export interface SettingsContext {
  updateUserPreferences: (values: Partial<UserPreferences>) => Promise<void>;
  setCurrentCategoryId: (categoryId: SettingsCategoryId) => void;
  clearSourceUrl: () => void;
  clearTheme: () => void;
  sourceUrl: string | null;
  currentCategoryId: SettingsCategoryId;
  blockedUsers: UserBlocks["blocks"];
  fetchBlockedUsers: () => Promise<void>;
  appearance: {
    theme: string | null;
    authorId: string | null;
    authorName: string | null;
  };
}

export const settingsContext = createContext<SettingsContext>({
  updateUserPreferences: async () => {},
  setCurrentCategoryId: () => {},
  clearSourceUrl: () => {},
  clearTheme: () => {},
  sourceUrl: null,
  currentCategoryId: "general",
  blockedUsers: [],
  fetchBlockedUsers: async () => {},
  appearance: {
    theme: null,
    authorId: null,
    authorName: null,
  },
});

const { Provider } = settingsContext;
export const { Consumer: SettingsContextConsumer } = settingsContext;

export interface SettingsContextProviderProps {
  children: React.ReactNode;
}

export function SettingsContextProvider({
  children,
}: Readonly<SettingsContextProviderProps>) {
  const dispatch = useAppDispatch();
  const [sourceUrl, setSourceUrl] = useState<string | null>(null);
  const [appearance, setAppearance] = useState<{
    theme: string | null;
    authorId: string | null;
    authorName: string | null;
  }>({
    theme: null,
    authorId: null,
    authorName: null,
  });
  const [blockedUsers, setBlockedUsers] = useState<UserBlocks["blocks"]>([]);

  // The category lives in the path: /settings/:category.
  const { category } = useParams();
  const currentCategoryId = settingsCategoryFromSlug(category) ?? "general";

  // `navigate` changes with the path; a ref keeps setCurrentCategoryId stable.
  const navigate = useNavigate();
  const navigateRef = useRef(navigate);
  navigateRef.current = navigate;

  const setCurrentCategoryId = useCallback((categoryId: SettingsCategoryId) => {
    navigateRef.current(buildSettingsPath(categoryId), { replace: true });
  }, []);

  const [searchParams] = useSearchParams();
  const defaultSourceUrl = searchParams.get("urls");
  const defaultAppearanceTheme = searchParams.get("theme");
  const defaultAppearanceAuthorId = searchParams.get("authorId");
  const defaultAppearanceAuthorName = searchParams.get("authorName");

  useEffect(() => {
    localStorage.setItem(SETTINGS_CATEGORY_STORAGE_KEY, currentCategoryId);
  }, [currentCategoryId]);

  useEffect(() => {
    if (sourceUrl) setCurrentCategoryId("download_sources");
  }, [sourceUrl, setCurrentCategoryId]);

  useEffect(() => {
    if (defaultSourceUrl) {
      setSourceUrl(defaultSourceUrl);
    }
  }, [defaultSourceUrl]);

  useEffect(() => {
    if (appearance.theme) setCurrentCategoryId("general");
  }, [appearance.theme, setCurrentCategoryId]);

  useEffect(() => {
    if (
      defaultAppearanceTheme &&
      defaultAppearanceAuthorId &&
      defaultAppearanceAuthorName
    ) {
      setAppearance({
        theme: defaultAppearanceTheme,
        authorId: defaultAppearanceAuthorId,
        authorName: defaultAppearanceAuthorName,
      });
    }
  }, [
    defaultAppearanceTheme,
    defaultAppearanceAuthorId,
    defaultAppearanceAuthorName,
  ]);

  const clearTheme = useCallback(() => {
    setAppearance({
      theme: null,
      authorId: null,
      authorName: null,
    });
  }, []);

  const fetchBlockedUsers = useCallback(async () => {
    const blockedUsers = await bridge.hydraApi
      .get<UserBlocks>("/profile/blocks", {
        params: { take: 12, skip: 0 },
      })
      .catch(() => {
        return { blocks: [] };
      });
    setBlockedUsers(blockedUsers.blocks);
  }, []);

  useEffect(() => {
    fetchBlockedUsers();
  }, [fetchBlockedUsers]);

  const clearSourceUrl = () => setSourceUrl(null);

  const updateUserPreferences = async (values: Partial<UserPreferences>) => {
    await bridge.updateUserPreferences(values);
    levelDBService
      .get("userPreferences", null, "json")
      .then((userPreferences) => {
        dispatch(setUserPreferences(userPreferences as UserPreferences | null));
      });
  };

  return (
    <Provider
      value={{
        updateUserPreferences,
        setCurrentCategoryId,
        clearSourceUrl,
        fetchBlockedUsers,
        clearTheme,
        currentCategoryId,
        sourceUrl,
        blockedUsers,
        appearance,
      }}
    >
      {children}
    </Provider>
  );
}
