import { registerEvent } from "../register-event";

// Hydra downloads and manages its own winetricks copy on Linux, so it no
// longer depends on winetricks/protontricks being installed system-wide.
registerEvent("isWinetricksAvailable", async () => {
  return process.platform === "linux";
});
