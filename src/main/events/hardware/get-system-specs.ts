import { getSystemSpecs } from "@main/services/system-specs";
import { registerEvent } from "../register-event";

registerEvent("getSystemSpecs", () => getSystemSpecs());
