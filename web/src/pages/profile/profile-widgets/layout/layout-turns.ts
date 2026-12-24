import { useSyncExternalStore } from "react";

const listeners = new Set<() => void>();
let lastTurn: Promise<unknown> = Promise.resolve();
let openEditors = 0;
let outsideChanges = 0;

const notify = () => listeners.forEach((listener) => listener());

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

export function takeLayoutTurn<T>(run: () => Promise<T>): Promise<T> {
  const turn = lastTurn.then(run);
  lastTurn = turn.catch(() => undefined);
  return turn;
}

export async function changeFromOutside<T>(run: () => Promise<T>): Promise<T> {
  outsideChanges += 1;
  notify();
  try {
    return await takeLayoutTurn(run);
  } finally {
    outsideChanges -= 1;
    notify();
  }
}

export function holdEditorOpen() {
  openEditors += 1;
  notify();
  return () => {
    openEditors -= 1;
    notify();
  };
}

export const isEditorOpen = () => openEditors > 0;

const isChangingOutside = () => outsideChanges > 0;

export const useEditorOpen = () =>
  useSyncExternalStore(subscribe, isEditorOpen);

export const useOutsideChange = () =>
  useSyncExternalStore(subscribe, isChangingOutside);
