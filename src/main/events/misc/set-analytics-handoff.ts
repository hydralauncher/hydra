import { registerEvent } from "../register-event";
import { setAnalyticsHandoff as storeAnalyticsHandoff } from "@main/helpers/analytics-handoff";

const setAnalyticsHandoff = (
  _event: Electron.IpcMainInvokeEvent,
  handoff: unknown
) => {
  storeAnalyticsHandoff(handoff);
};

registerEvent("setAnalyticsHandoff", setAnalyticsHandoff);
