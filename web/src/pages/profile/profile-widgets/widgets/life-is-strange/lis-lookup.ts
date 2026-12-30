import type { LisData, LisText } from "./lis-game-text";
import type { Choice, SceneRef } from "./lis-data";

export const sceneIndex = (data: LisData, scene: SceneRef) => {
  const exact = data.scn.findIndex(
    (row) => row[1] === scene.id && row[3] === scene.name
  );
  return exact >= 0 ? exact : data.scn.findIndex((row) => row[1] === scene.id);
};

export const choiceText = (
  data: LisData,
  text: LisText,
  id: string,
  outcome: string
) => {
  const index = data.cho[id]?.[1].indexOf(outcome) ?? -1;
  return text.c[id]?.[index] ?? "";
};

export const otherOutcomes = (data: LisData, text: LisText, pick: Choice) => {
  const chosen = choiceText(data, text, pick.id, pick.outcome);
  const all = (data.cho[pick.id]?.[1] ?? []).map((outcome) =>
    choiceText(data, text, pick.id, outcome)
  );
  return [...new Set(all)].filter((item) => item && item !== chosen);
};

export const characterName = (text: LisText, name: string) =>
  text.nm[name] ?? name;
