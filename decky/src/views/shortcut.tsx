import { ButtonItem, PanelSection, PanelSectionRow } from "@decky/ui";
import { useState } from "react";
import { bindShortcut } from "../backend";
import { formatPlaytime, titleOf } from "../format";
import { useNow } from "../hooks";
import { notify, shortcutAdded } from "../sessions";
import type { PendingShortcut } from "../store";
import { click } from "../usage";
import { openAddGame } from "./add-game";

const MUTED = "#b8bcbf";

/**
 * A non-Steam game running from Steam that isn't in the library: the offer
 * to add it (or, when the library has a custom game with its title, to say
 * it's that one).
 */
export function PendingShortcutSection({ pending }: { pending: PendingShortcut }) {
  const now = useNow();
  const [busy, setBusy] = useState(false);
  const same = pending.info.sameTitle;

  const link = async () => {
    if (!same) return;
    click("link_game");
    setBusy(true);
    const answer = await bindShortcut(pending.shortcutId, pending.executable, pending.startedAt, same.key);
    setBusy(false);
    if (answer.ok) shortcutAdded(pending, answer.data, true);
    else notify("add_failed", "Couldn't add the game.");
  };

  return (
    <PanelSection title="Playing">
      <PanelSectionRow>
        <div style={{ display: "flex", flexDirection: "column", gap: 4, padding: "4px 0 8px" }}>
          <div style={{ display: "flex", alignItems: "baseline", justifyContent: "space-between", gap: 8 }}>
            <span
              style={{
                fontSize: 16,
                lineHeight: "20px",
                color: "#dcdedf",
                overflow: "hidden",
                textOverflow: "ellipsis",
                whiteSpace: "nowrap",
              }}
            >
              {pending.name}
            </span>
            <span style={{ fontSize: 16, lineHeight: "20px", color: MUTED, fontVariantNumeric: "tabular-nums" }}>
              {formatPlaytime(now - pending.startedAt)}
            </span>
          </div>
          <div style={{ fontSize: 12, lineHeight: "16px", color: MUTED }}>
            {same
              ? `Your Hydra library already has ${titleOf(same)}. Is this the same game?`
              : "Not in your Hydra library yet. Add it to count its playtime, this session included."}
          </div>
        </div>
      </PanelSectionRow>
      {same && (
        <PanelSectionRow>
          <ButtonItem layout="below" disabled={busy} onClick={() => void link()}>
            This is {titleOf(same)}
          </ButtonItem>
        </PanelSectionRow>
      )}
      <PanelSectionRow>
        <ButtonItem
          layout="below"
          disabled={busy}
          onClick={() => {
            click(same ? "add_as_new_game" : "add_to_hydra");
            openAddGame(pending);
          }}
        >
          {same ? "Add as a new game" : "Add to Hydra"}
        </ButtonItem>
      </PanelSectionRow>
    </PanelSection>
  );
}
