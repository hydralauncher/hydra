const TEXT_FILES: Record<string, string[]> = {
  camp: ["archetypes"],
  followers: ["followers"],
  items: ["items"],
  party: ["archetypes", "equipment"],
  archetypes: ["archetypes"],
  equipment: ["equipment"],
  saves: ["places"],
  quests: ["quests"],
  "battle-stats": ["enemies"],
};

export const metaphorFiles = (tile: string, language: string): string[] => [
  "tables",
  ...["words", ...(TEXT_FILES[tile] ?? [])].map(
    (name) => `${name}/${language}`
  ),
];
