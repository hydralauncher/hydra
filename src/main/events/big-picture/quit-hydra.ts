import { app } from "electron";
import { WindowManager } from "@main/services/window-manager";
import { registerEvent } from "../register-event";

registerEvent("quitHydraFromBigPicture", (event) => {
  if (
    !WindowManager.isBigPictureSender(event.sender) ||
    event.senderFrame !== event.sender.mainFrame
  ) {
    throw new Error("Quitting Hydra requires the Big Picture window");
  }

  app.quit();
});
