import { mapRecords, readFlag, readNum, type Raw } from "../slot-game/raw-read";
import { readRecord, readText } from "./p3r-data";

export interface Skill {
  id: number;
  name: string;
}

export interface Persona {
  id: number;
  name: string;
  arcana: string;
  level: number;
  skills: Skill[];
  stats: number[];
  equipped: boolean;
}

const STATS = ["strength", "magic", "endurance", "agility", "luck"];

export const readPersona = (value: unknown): Persona | null => {
  const item: Raw = readRecord(value);
  const name = readText(item, "name");
  if (!name) return null;
  const stats = readRecord(item.stats);
  return {
    id: readNum(item, "id"),
    name,
    arcana: readText(item, "arcana"),
    level: readNum(item, "level"),
    skills: mapRecords(item.skills, (skill) => {
      const label = readText(skill, "name");
      return label ? { id: readNum(skill, "id"), name: label } : null;
    }),
    stats: STATS.map((key) => readNum(stats, key)),
    equipped: readFlag(item, "equipped"),
  };
};
