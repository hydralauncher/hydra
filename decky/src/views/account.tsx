import { DialogButton, Focusable, Navigation, PanelSection, PanelSectionRow } from "@decky/ui";
import { useEffect, useState } from "react";
import { getCheckout, type Account } from "../backend";
import { LOCALE, failureText, formatDate, formatMonth, formatTotalPlaytime } from "../format";
import { refreshAccount } from "../sessions";
import { useStore } from "../store";
import { click } from "../usage";
import { Card, MUTED, Note, Opt, State, Styles, Tiles } from "./ui";

const nameOf = (account: Account) => account.displayName ?? account.username ?? "Account";

function Avatar({ url, size, radius }: { url: string | null; size: number; radius: number }) {
  const box = { width: size, height: size, borderRadius: radius, flexShrink: 0 };
  if (url) return <img src={url} alt="" style={{ ...box, objectFit: "cover" }} />;
  return (
    <svg viewBox="0 0 28 28" fill="currentColor" style={{ ...box, background: "rgba(255, 255, 255, 0.1)" }}>
      <circle cx="14" cy="10.5" r="4.5" />
      <path d="M5 24a9 7.5 0 0 1 18 0z" />
    </svg>
  );
}

/** Who is signed in, in the panel's title row: opens the account page. */
export function AccountButton() {
  const account = useStore((state) => state.status);
  const back = useStore((state) => state.route.name === "home" && state.route.from === "account");
  if (!account) return null;
  return (
    <Focusable autoFocus={back} style={{ flexShrink: 0 }}>
      <DialogButton
        onClick={() => {
          click("account");
          useStore.getState().setRoute({ name: "account" });
        }}
        onOKActionDescription="Account"
        style={{
          display: "flex",
          alignItems: "center",
          gap: 8,
          width: "auto",
          minWidth: 0,
          maxWidth: 128,
          height: 28,
          padding: "0 0 0 10px",
          overflow: "hidden",
          fontSize: 12,
          lineHeight: "16px",
        }}
      >
        <span style={{ minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {nameOf(account)}
        </span>
        <Avatar url={account.profileImageUrl} size={28} radius={0} />
      </DialogButton>
    </Focusable>
  );
}

/** One of the profile's totals: empty until the first answer. */
function total(value: number | null | undefined, format: (value: number) => string): string {
  if (value === undefined) return "";
  return value === null ? "—" : format(value);
}

const DAY_MS = 24 * 60 * 60 * 1000;
/** From how many days before its end Hydra Cloud asks to be renewed. */
const RENEW_WITHIN_DAYS = 30;

interface CloudPlan {
  label: string;
  detail: string;
  attention?: boolean;
  /** The row with the date: what it is, the date, and a line under it. */
  date?: [label: string, date: string, note?: string];
  /** The checkout button, when there is a reason to go there. */
  action?: string;
}

function cloudPlan({ hasCloud, cloudEndsAt, cloudRenews }: Account): CloudPlan {
  const needs = "Cloud saves need a Hydra Cloud subscription";
  if (!hasCloud) {
    return cloudEndsAt
      ? { label: "Ended", detail: needs, date: ["Ended on", formatDate(cloudEndsAt)], action: "Renew Hydra Cloud" }
      : { label: "Not subscribed", detail: needs, action: "Get Hydra Cloud" };
  }
  const syncs = "Cloud saves sync on this device";
  if (!cloudEndsAt) return { label: "Active", detail: syncs };
  if (cloudRenews) return { label: "Active", detail: syncs, date: ["Renews on", formatDate(cloudEndsAt)] };
  const date: CloudPlan["date"] = ["Active until", formatDate(cloudEndsAt), "Automatic renewal is disabled"];
  if (Date.parse(cloudEndsAt) - Date.now() > RENEW_WITHIN_DAYS * DAY_MS) {
    return { label: "Active", detail: syncs, date };
  }
  return { label: "Ends soon", detail: syncs, attention: true, date, action: "Renew Hydra Cloud" };
}

function DateValue({ children }: { children: string }) {
  return (
    <span style={{ fontSize: 14, fontWeight: 600, color: "#fff", fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap" }}>
      {children}
    </span>
  );
}

function openInBrowser(url: string) {
  Navigation.CloseSideMenus();
  Navigation.NavigateToExternalWeb(url);
}

export function AccountPage() {
  const account = useStore((state) => state.status);
  const setRoute = useStore((state) => state.setRoute);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  // the banner that failed to load: a new one gets its own try
  const [failedBanner, setFailedBanner] = useState<string | null>(null);

  // Only this page asks for the totals. The subscription is from when the plugin loaded.
  useEffect(() => void refreshAccount(), []);

  if (!account) return null;
  const plan = cloudPlan(account);

  const checkout = async () => {
    // it never had an end: there is nothing to renew
    click(account.cloudEndsAt ? "renew_cloud" : "get_cloud");
    setBusy(true);
    setFailure(null);
    const answer = await getCheckout();
    setBusy(false);
    if (answer.ok) openInBrowser(answer.data.url);
    else setFailure(failureText(answer.error));
  };

  const name = (
    <div style={{ minWidth: 0 }}>
      <div className="hydra-ell" style={{ fontSize: 18, lineHeight: "22px", fontWeight: 700, color: "#fff" }}>
        {nameOf(account)}
      </div>
      {account.createdAt && (
        <div className="hydra-ell" style={{ fontSize: 12, lineHeight: "16px", color: MUTED }}>
          On Hydra since {formatMonth(account.createdAt)}
        </div>
      )}
    </div>
  );
  const banner = account.backgroundImageUrl && account.backgroundImageUrl !== failedBanner ? account.backgroundImageUrl : null;

  return (
    // the button that opened the page is gone with its focus
    <Focusable
      autoFocus
      onCancelButton={() => {
        click("back");
        setRoute({ name: "home", from: "account" });
      }}
    >
      <Styles />
      <PanelSection>
        <PanelSectionRow>
          <div style={{ display: "flex", flexDirection: "column", gap: 8, paddingTop: 4 }}>
            {banner ? (
              // the player's banner tops the card, the avatar stands on its lower edge
              <Card>
                <img
                  src={banner}
                  alt=""
                  onError={() => setFailedBanner(banner)}
                  style={{ display: "block", width: "100%", aspectRatio: "3 / 1", objectFit: "cover" }}
                />
                <div
                  style={{
                    display: "flex",
                    alignItems: "flex-end",
                    gap: 12,
                    padding: "0 12px 12px",
                    marginTop: -22,
                    position: "relative",
                  }}
                >
                  <div style={{ display: "flex", borderRadius: 4, boxShadow: "0 0 0 3px #1b2027" }}>
                    <Avatar url={account.profileImageUrl} size={60} radius={4} />
                  </div>
                  {name}
                </div>
              </Card>
            ) : (
              <div style={{ display: "flex", alignItems: "center", gap: 14, padding: "4px 0" }}>
                <Avatar url={account.profileImageUrl} size={60} radius={4} />
                {name}
              </div>
            )}
            <Tiles
              items={[
                ["Games", total(account.games, (games) => games.toLocaleString(LOCALE))],
                ["Playtime", total(account.playTimeInSeconds, (seconds) => formatTotalPlaytime(seconds * 1000))],
              ]}
            />
          </div>
        </PanelSectionRow>
      </PanelSection>

      <PanelSection title="Hydra Cloud">
        <PanelSectionRow>
          <Card>
            <State
              icon={account.hasCloud ? "check" : "off"}
              label={plan.label}
              detail={plan.detail}
              attention={plan.attention}
            />
            {failure && <Note>{failure}</Note>}
            {plan.date && <Opt title={plan.date[0]} sub={plan.date[2]} end={<DateValue>{plan.date[1]}</DateValue>} />}
            {plan.action && (
              <div style={{ padding: 12, borderTop: "1px solid rgba(255, 255, 255, 0.08)" }}>
                <DialogButton disabled={busy} onClick={() => void checkout()}>
                  {plan.action}
                </DialogButton>
              </div>
            )}
          </Card>
        </PanelSectionRow>
        <PanelSectionRow>
          <div style={{ marginTop: 6, fontSize: 12, lineHeight: "16px", color: "rgba(255, 255, 255, 0.5)" }}>
            To change account, sign in to another one in Hydra, in desktop mode.
          </div>
        </PanelSectionRow>
      </PanelSection>
    </Focusable>
  );
}
