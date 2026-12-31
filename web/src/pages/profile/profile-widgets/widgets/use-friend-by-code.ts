import { useEffect, useState } from "react";
import {
  FRIEND_CODE_LENGTH,
  isUserNotFoundError,
} from "@renderer/pages/friends-window/add-friend-errors";
import { bridge } from "@renderer/platform";
import type { UserProfile } from "@types";

type Lookup =
  | { status: "idle" | "loading" | "missing" | "error" }
  | { status: "found"; person: UserProfile };

export function useFriendByCode(code: string): Lookup {
  const [result, setResult] = useState<{ code: string; lookup: Lookup }>();
  const isComplete = code.length === FRIEND_CODE_LENGTH;

  useEffect(() => {
    if (!isComplete) return;
    let isCurrent = true;
    const settle = (lookup: Lookup) => {
      if (isCurrent) setResult({ code, lookup });
    };
    bridge.hydraApi
      .get<UserProfile>(`/users/${encodeURIComponent(code)}`)
      .then((person) => settle({ status: "found", person }))
      .catch((error: unknown) =>
        settle({ status: isUserNotFoundError(error) ? "missing" : "error" })
      );
    return () => {
      isCurrent = false;
    };
  }, [code, isComplete]);

  if (!isComplete) return { status: "idle" };
  return result?.code === code ? result.lookup : { status: "loading" };
}
