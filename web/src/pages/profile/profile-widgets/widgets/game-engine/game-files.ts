import { useEffect, useState } from "react";

const RETRIES = 3;
const RETRY_DELAY_MS = 5000;

export type GameFiles = Record<string, unknown>;

const requests = new Map<string, Promise<unknown>>();

const loadFile = (url: string): Promise<unknown> => {
  const known = requests.get(url);
  if (known) return known;
  const request = fetch(url)
    .then((response) => {
      if (!response.ok) throw new Error(`${response.status} ${url}`);
      return response.json() as Promise<unknown>;
    })
    .catch((error: unknown) => {
      requests.delete(url);
      throw error;
    });
  requests.set(url, request);
  return request;
};

export const loadGameFiles = async (
  base: string,
  names: readonly string[]
): Promise<GameFiles> => {
  const files = await Promise.all(
    names.map((name) => loadFile(`${base}/data/${name}.json`))
  );
  return Object.fromEntries(names.map((name, index) => [name, files[index]]));
};

export type GameFilesState =
  | { status: "loading" }
  | { status: "failed" }
  | { status: "ready"; files: GameFiles };

const LOADING: GameFilesState = { status: "loading" };
const FAILED: GameFilesState = { status: "failed" };

export function useGameFiles(
  base: string,
  names: readonly string[]
): GameFilesState {
  const key = `${base} ${names.join(" ")}`;
  const [state, setState] = useState<{ key: string; value: GameFilesState }>({
    key,
    value: LOADING,
  });

  useEffect(() => {
    if (!base) {
      setState({ key, value: FAILED });
      return;
    }
    let cancelled = false;
    let timer: number | undefined;
    const wanted = key.slice(base.length + 1).split(" ");
    const attempt = (tries: number) => {
      loadGameFiles(base, wanted.filter(Boolean))
        .then((files) => {
          if (!cancelled) setState({ key, value: { status: "ready", files } });
        })
        .catch(() => {
          if (cancelled) return;
          setState({ key, value: FAILED });
          if (tries >= RETRIES) return;
          timer = window.setTimeout(
            () => attempt(tries + 1),
            RETRY_DELAY_MS * (tries + 1)
          );
        });
    };
    attempt(0);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [base, key]);

  return state.key === key ? state.value : LOADING;
}
