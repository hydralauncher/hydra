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
  constructor(readonly currentVersion: number | null = null) {
    super("layout_version_conflict");
  }
}

export class LayoutInvalidError extends Error {
  constructor(
    readonly path: readonly (string | number)[],
    readonly reason: string
  ) {
    super("layout_invalid");
  }
}

export class LayoutForbiddenError extends Error {
  constructor() {
    super("layout_forbidden");
  }
}
