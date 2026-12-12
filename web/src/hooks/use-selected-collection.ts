import { useCallback } from "react";
import { useMatch, useNavigate } from "react-router";
import { buildLibraryPath } from "@shared";

/** The library collection in the URL (`/library/collections/:id`), or null. */
export const useSelectedCollectionId = () =>
  useMatch("/library/collections/:collectionId")?.params.collectionId ?? null;

/** Opens a collection in the library, or the whole library for null. */
export const useSelectCollection = () => {
  const navigate = useNavigate();

  return useCallback(
    (collectionId: string | null) => {
      navigate(buildLibraryPath(collectionId), { replace: true });
    },
    [navigate]
  );
};
