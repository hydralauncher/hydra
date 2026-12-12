import { createLucideIcon } from "lucide-react";

// lucide-react 1.x draws `Trash`/`TrashIcon` with the two inner bars of the
// old `trash-2`. The desktop app keeps the plain lid-and-bin glyph
// (`crates/hydra-gpui/assets/icons/trash-lucide-14.svg`), so the web does too.
export const LucideTrashIcon = createLucideIcon("trash", [
  ["path", { d: "M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6", key: "miytrc" }],
  ["path", { d: "M3 6h18", key: "d0wm0j" }],
  ["path", { d: "M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2", key: "e791ji" }],
]);
