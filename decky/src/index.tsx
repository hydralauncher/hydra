import { definePlugin } from "@decky/api";
import { PanelSection, PanelSectionRow, Spinner, staticClasses, useQuickAccessVisible } from "@decky/ui";
import { useEffect } from "react";
import { HydraLogo } from "./components/hydra-logo";
import { installPlayBarButton } from "./playbar";
import { boot, catchUp, onAppLifetime } from "./sessions";
import { claim, retirePrevious } from "./single";
import { findGame, useStore } from "./store";
import { keepUpdated } from "./update";
import { showScreen, type Screen } from "./usage";
import { AccountButton, AccountPage } from "./views/account";
import { Blocked } from "./views/blocked";
import { GamePage } from "./views/game";
import { Home } from "./views/home";

function Title() {
  const route = useStore((state) => state.route);
  const game = useStore((state) => (route.name === "game" ? findGame(state, route.key) : undefined));
  const title = (route.name === "account" ? "Account" : game?.title) || "Hydra";
  return (
    <div style={{ display: "flex", alignItems: "center", flex: 1, minWidth: 0 }}>
      {/* the row has the title's shadow too: this one would dim the buttons beside it */}
      <div className={staticClasses.Title} style={{ flex: 1, minWidth: 0, boxShadow: "none" }}>
        <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{title}</span>
      </div>
      {route.name === "home" && <AccountButton />}
    </div>
  );
}

function blockedScreen(reason: string): Screen {
  switch (reason) {
    case "launcher_running":
      return "blocked_launcher_running";
    case "launcher_missing":
      return "blocked_launcher_missing";
    case "signed_out":
      return "blocked_signed_out";
    default:
      return "blocked_other";
  }
}

function Content() {
  const status = useStore((state) => state.status);
  const blocked = useStore((state) => state.blocked);
  const route = useStore((state) => state.route);
  const visible = useQuickAccessVisible();

  const screen = blocked ? blockedScreen(blocked) : status ? route.name : "loading";
  const gameKey = route.name === "game" ? route.key : null;
  // Another game is another view. Which one isn't told.
  useEffect(() => (visible ? showScreen(screen) : undefined), [visible, screen, gameKey]);

  // Decky's own back button leaves the plugin. The next visit starts at the list.
  useEffect(() => () => useStore.getState().setRoute({ name: "home" }), []);

  // The player opens the panel to see the game they play.
  useEffect(() => {
    if (visible && status) catchUp();
  }, [visible, status]);

  if (blocked) return <Blocked reason={blocked} />;
  if (!status) {
    return (
      <PanelSection>
        <PanelSectionRow>
          <div style={{ display: "flex", justifyContent: "center", padding: 24 }}>
            <Spinner style={{ width: 24, height: 24 }} />
          </div>
        </PanelSectionRow>
      </PanelSection>
    );
  }
  if (route.name === "game") return <GamePage gameKey={route.key} />;
  if (route.name === "account") return <AccountPage />;
  return <Home />;
}

export default definePlugin(() => {
  retirePrevious();
  const lifetime = SteamClient.GameSessions.RegisterForAppLifetimeNotifications(onAppLifetime);
  const removePlayBarButton = installPlayBarButton();
  void boot();
  const stopUpdates = keepUpdated();

  let mounted = true;
  const dismount = () => {
    if (!mounted) return;
    mounted = false;
    stopUpdates();
    lifetime.unregister();
    removePlayBarButton();
  };
  const content = <Content />;
  const release = claim(dismount, content);

  return {
    name: "Hydra",
    titleView: <Title />,
    content,
    icon: <HydraLogo />,
    onDismount() {
      release();
      dismount();
    },
  };
});
