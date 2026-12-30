import {
  ButtonItem,
  DialogButton,
  Field,
  Focusable,
  Navigation,
  PanelSection,
  PanelSectionRow,
} from "@decky/ui";
import { useEffect, useState } from "react";
import { getCheckout, type Account } from "../backend";
import { FAILURES, formatDate, formatMonth, formatTotalPlaytime } from "../format";
import { refreshAccount } from "../sessions";
import { useStore } from "../store";
import { click } from "../usage";
import { ATTENTION } from "./rows";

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
  return value === null ? "Unavailable" : format(value);
}

const DAY_MS = 24 * 60 * 60 * 1000;
/** From how many days before its end Hydra Cloud asks to be renewed. */
const RENEW_WITHIN_DAYS = 30;

interface CloudPlan {
  label: string;
  detail: string;
  attention?: boolean;
  /** The checkout button, when there is a reason to go there. */
  action?: string;
}

function cloudPlan({ hasCloud, cloudEndsAt }: Account): CloudPlan {
  const needs = "Cloud saves need a Hydra Cloud subscription";
  if (!hasCloud) {
    return cloudEndsAt
      ? { label: `Ended on ${formatDate(cloudEndsAt)}`, detail: needs, action: "Renew Hydra Cloud" }
      : { label: "Not subscribed", detail: needs, action: "Get Hydra Cloud" };
  }
  if (!cloudEndsAt) return { label: "Active", detail: "Cloud saves sync on this device" };
  const ends = `Ends on ${formatDate(cloudEndsAt)}`;
  if (Date.parse(cloudEndsAt) - Date.now() > RENEW_WITHIN_DAYS * DAY_MS) {
    return { label: "Active", detail: `${ends}. Automatic renewal is disabled.` };
  }
  return {
    label: ends,
    detail: "Automatic renewal is disabled",
    attention: true,
    action: "Renew Hydra Cloud",
  };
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

  // Only this page asks for the totals. The subscription is from when the plugin loaded.
  useEffect(() => void refreshAccount(), []);

  if (!account) return null;
  const plan = cloudPlan(account);
  const { profileUrl } = account;

  const checkout = async () => {
    // it never had an end: there is nothing to renew
    click(account.cloudEndsAt ? "renew_cloud" : "get_cloud");
    setBusy(true);
    setFailure(null);
    const answer = await getCheckout();
    setBusy(false);
    if (answer.ok) openInBrowser(answer.data.url);
    else setFailure(FAILURES[answer.error] ?? "Something went wrong.");
  };

  return (
    // the button that opened the page is gone with its focus
    <Focusable
      autoFocus
      onCancelButton={() => {
        click("back");
        setRoute({ name: "home", from: "account" });
      }}
    >
      <PanelSection>
        <PanelSectionRow>
          <div style={{ display: "flex", alignItems: "center", gap: 14, paddingBottom: 14 }}>
            <Avatar url={account.profileImageUrl} size={64} radius={4} />
            <div style={{ minWidth: 0 }}>
              <div
                style={{
                  fontSize: 20,
                  lineHeight: "26px",
                  fontWeight: 700,
                  color: "#fff",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                }}
              >
                {nameOf(account)}
              </div>
              {account.createdAt && (
                <div style={{ marginTop: 2, fontSize: 12, lineHeight: "16px", color: "#b8bcbf" }}>
                  On Hydra since {formatMonth(account.createdAt)}
                </div>
              )}
            </div>
          </div>
        </PanelSectionRow>
        <PanelSectionRow>
          <Field label="Games" bottomSeparator="standard">
            <span style={{ fontVariantNumeric: "tabular-nums" }}>{total(account.games, (games) => games.toLocaleString())}</span>
          </Field>
        </PanelSectionRow>
        <PanelSectionRow>
          <Field label="Playtime" bottomSeparator="none">
            <span style={{ fontVariantNumeric: "tabular-nums" }}>
              {total(account.playTimeInSeconds, (seconds) => formatTotalPlaytime(seconds * 1000))}
            </span>
          </Field>
        </PanelSectionRow>
      </PanelSection>

      <PanelSection title="Hydra Cloud">
        <PanelSectionRow>
          <Field
            label={<span style={{ color: plan.attention ? ATTENTION : undefined }}>{plan.label}</span>}
            description={failure ?? plan.detail}
            bottomSeparator={plan.action || profileUrl ? "standard" : "none"}
          />
        </PanelSectionRow>
        {plan.action && (
          <PanelSectionRow>
            <ButtonItem layout="below" disabled={busy} onClick={() => void checkout()}>
              {plan.action}
            </ButtonItem>
          </PanelSectionRow>
        )}
        {profileUrl && (
          <PanelSectionRow>
            <ButtonItem
              layout="below"
              bottomSeparator="none"
              onClick={() => {
                click("see_profile");
                openInBrowser(profileUrl);
              }}
            >
              See profile
            </ButtonItem>
          </PanelSectionRow>
        )}
        <PanelSectionRow>
          <div style={{ fontSize: 12, lineHeight: "16px", color: "#b8bcbf" }}>
            To change account, sign in to another one in Hydra, in desktop mode.
          </div>
        </PanelSectionRow>
      </PanelSection>
    </Focusable>
  );
}
