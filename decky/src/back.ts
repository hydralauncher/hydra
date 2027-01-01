import { useStore } from "./store";
import { click } from "./usage";

/** From a game or the account to the list. */
export function goBack() {
  const { route, setRoute } = useStore.getState();
  click("back");
  setRoute(route.name === "account" ? { name: "home", from: "account" } : { name: "home" });
}
