import { definePlugin } from "@decky/api";
import {
  DialogButton,
  ErrorBoundary,
  Focusable,
  PanelSection,
  PanelSectionRow,
  Spinner,
  staticClasses,
  useQuickAccessVisible,
} from "@decky/ui";
import { useEffect, type CSSProperties } from "react";
import { goBack } from "./back";
import { HydraLogo } from "./components/hydra-logo";
import { installPlayBarButton } from "./playbar";
import { boot, catchUp, onAppLifetime } from "./sessions";
import { installSideItem, useSideMenu } from "./side-item";
import { claim, retirePrevious } from "./single";
import { findGame, useStore } from "./store";
import { keepUpdated } from "./update";
import { showScreen, type Screen } from "./usage";
import { AccountButton, AccountPage } from "./views/account";
import { Blocked } from "./views/blocked";
import { GamePage } from "./views/game";
import { Home } from "./views/home";
import { Icon } from "./views/ui";

function Title({ style }: { style?: CSSProperties }) {
  const route = useStore((state) => state.route);
  const game = useStore((state) => (route.name === "game" ? findGame(state, route.key) : undefined));
  const title = (route.name === "account" ? "Account" : game?.title) || "Hydra";
  return (
    <div style={{ display: "flex", alignItems: "center", flex: 1, minWidth: 0 }}>
      {/* the row has the title's shadow too: this one would dim the buttons beside it */}
      <div className={staticClasses.Title} style={{ flex: 1, minWidth: 0, boxShadow: "none", ...style }}>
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

function Content({ visible }: { visible: boolean }) {
  const status = useStore((state) => state.status);
  const blocked = useStore((state) => state.blocked);
  const route = useStore((state) => state.route);

  const screen = blocked ? blockedScreen(blocked) : status ? route.name : "loading";
  const gameKey = route.name === "game" ? route.key : null;
  // Another game is another view. Which one isn't told.
  useEffect(() => (visible ? showScreen(screen) : undefined), [visible, screen, gameKey]);

  // The menu closed, or Decky's own back button left the plugin. The next visit starts at the list.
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

/** The plugin inside Decky's window, where its own item isn't: in VR, or when Steam's menu can't take it. */
function DeckyContent() {
  return <Content visible={useQuickAccessVisible()} />;
}

/** The plugin as an item of Steam's side menu, with the title row that Decky's window has. */
function SidePanel() {
  const open = useSideMenu((state) => state.open);
  const visible = useSideMenu((state) => state.visible);
  const inside = useStore((state) => state.route.name !== "home");
  if (!open) return null;
  return (
    // the pages have this too: here it is for the title row
    <Focusable onCancelButton={inside ? goBack : undefined}>
      <Focusable
        className={staticClasses.Title}
        style={{ display: "flex", paddingRight: 16, position: "sticky", top: 0 }}
      >
        {inside && (
          <DialogButton
            onClick={goBack}
            aria-label="Back"
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              flexShrink: 0,
              width: 40,
              minWidth: 0,
              height: 28,
              padding: 0,
            }}
          >
            <Icon name="back" />
          </DialogButton>
        )}
        <Title style={{ paddingInlineStart: 0 }} />
      </Focusable>
      <div style={{ paddingTop: 16 }}>
        <Content visible={visible} />
      </div>
    </Focusable>
  );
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
    removeSideItem();
  };
  const icon = <HydraLogo />;
  const content = <DeckyContent />;
  const { release, showInWindow } = claim(dismount, icon, content);
  const removeSideItem = installSideItem(
    <HydraLogo />,
    <ErrorBoundary>
      <SidePanel />
    </ErrorBoundary>,
    // Only while that menu is open: Decky has a window in VR too, with the same list and without Hydra's item.
    (open) => showInWindow(!open)
  );

  return {
    name: "Hydra",
    titleView: <Title />,
    content,
    icon,
    onDismount() {
      release();
      dismount();
    },
  };
});
