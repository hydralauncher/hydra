export const persona5RoyalFiles = (
  tile: string,
  language: string
): string[] => [
  "tables",
  "places",
  `names/${language}`,
  ...(tile === "persona" ? ["portraits"] : []),
];
