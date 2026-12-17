import type { LayoutDocument, StoredLayout } from "./layout-document";

export interface LayoutSaveInput {
  baseVersion: number;
  highlightColor: string;
  layout: LayoutDocument;
}

export interface LayoutStore {
  load(userId: string): Promise<StoredLayout | null>;
  save(userId: string, input: LayoutSaveInput): Promise<StoredLayout>;
}

export class VersionConflictError extends Error {
  constructor() {
    super("layout_version_conflict");
  }
}

export function createMemoryLayoutStore(): LayoutStore {
  const layouts = new Map<string, StoredLayout>();
  return {
    async load(userId) {
      const stored = layouts.get(userId);
      return stored ? structuredClone(stored) : null;
    },
    async save(userId, input) {
      const current = layouts.get(userId);
      if (current && current.version !== input.baseVersion) {
        throw new VersionConflictError();
      }
      const next: StoredLayout = structuredClone({
        version: (current?.version ?? 0) + 1,
        highlightColor: input.highlightColor,
        layout: input.layout,
      });
      layouts.set(userId, next);
      return structuredClone(next);
    },
  };
}

export const layoutStore: LayoutStore = createMemoryLayoutStore();
