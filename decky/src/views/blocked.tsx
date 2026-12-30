import { ButtonItem, Field, Navigation, PanelSection, PanelSectionRow } from "@decky/ui";
import { QRCodeSVG } from "qrcode.react";
import { boot } from "../sessions";
import { click } from "../usage";

const GUIDE_URL = "https://hydra.la/decky-guide";

function Retry() {
  return (
    <PanelSectionRow>
      <ButtonItem
        layout="below"
        onClick={() => {
          click("try_again");
          void boot();
        }}
      >
        Try again
      </ButtonItem>
    </PanelSectionRow>
  );
}

/** The plugin can't work: no launcher, no account, or the launcher holds the data. */
export function Blocked({ reason }: { reason: string }) {
  if (reason === "launcher_running") {
    return (
      <PanelSection>
        <PanelSectionRow>
          <Field
            label="Hydra is open"
            description="Close Hydra on the desktop. The plugin and the launcher can't use your library at the same time."
            bottomSeparator="none"
          />
        </PanelSectionRow>
        <Retry />
      </PanelSection>
    );
  }

  if (reason === "launcher_missing" || reason === "signed_out") {
    return (
      <PanelSection>
        <PanelSectionRow>
          <Field
            label="Not connected"
            description={
              reason === "launcher_missing"
                ? "Install Hydra in desktop mode and sign in. The plugin uses that account."
                : "Open Hydra in desktop mode and sign in. The plugin uses that account."
            }
            bottomSeparator="none"
          />
        </PanelSectionRow>
        <PanelSectionRow>
          <div style={{ display: "flex", justifyContent: "center", padding: "8px 0 12px" }}>
            <div style={{ background: "#fff", padding: 8, borderRadius: 2, lineHeight: 0 }}>
              <QRCodeSVG value={GUIDE_URL} size={132} />
            </div>
          </div>
        </PanelSectionRow>
        <PanelSectionRow>
          <ButtonItem
            layout="below"
            onClick={() => {
              click("open_guide");
              Navigation.CloseSideMenus();
              Navigation.NavigateToExternalWeb(GUIDE_URL);
            }}
          >
            Open the guide
          </ButtonItem>
        </PanelSectionRow>
        <Retry />
      </PanelSection>
    );
  }

  return (
    <PanelSection>
      <PanelSectionRow>
        <Field
          label="Hydra can't start"
          description={reason === "offline" ? "No connection." : `Error: ${reason}`}
          bottomSeparator="none"
        />
      </PanelSectionRow>
      <Retry />
    </PanelSection>
  );
}
