import { DialogButton, PanelSectionRow, Spinner } from "@decky/ui";
import { useState } from "react";
import { bindShortcut } from "../backend";
import { titleOf } from "../format";
import { notify, shortcutAdded } from "../sessions";
import { useStore, type PendingShortcut } from "../store";
import { click } from "../usage";
import { openAddGame } from "./add-game";
import { Card, Icon, MUTED } from "./ui";

/**
 * A non-Steam game running from Steam that isn't in the library: the offer
 * to add it (or, when the library has a custom game with its title, to say
 * it's that one). While it is being added there is nothing to press: the
 * button that opened the dialog would open it again.
 */
export function PendingShortcutSection({ pending }: { pending: PendingShortcut }) {
  const adding = useStore((state) => !!state.adding[pending.shortcutId]);
  const [linking, setLinking] = useState(false);
  const same = pending.info.sameTitle;
  const busy = adding || linking;

  const link = async () => {
    if (!same) return;
    click("link_game");
    setLinking(true);
    const answer = await bindShortcut(pending.shortcutId, pending.executable, pending.startedAt, same.key);
    setLinking(false);
    if (answer.ok) shortcutAdded(pending, answer.data, true);
    else notify("add_failed", "Couldn't add the game.");
  };

  return (
    <PanelSectionRow>
      <Card>
        <div style={{ display: "flex", alignItems: "center", gap: 12, padding: 12 }}>
          <div
            style={{
              width: 54,
              height: 72,
              borderRadius: 3,
              flex: "none",
              background: "rgba(255, 255, 255, 0.06)",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              color: "rgba(255, 255, 255, 0.35)",
            }}
          >
            {busy ? <Spinner style={{ width: 22, height: 22 }} /> : <Icon name="plus" size={22} />}
          </div>
          <div style={{ minWidth: 0 }}>
            <div className="hydra-ell" style={{ fontSize: 17, lineHeight: "22px", fontWeight: 700, color: "#fff" }}>
              {pending.name}
            </div>
            <div style={{ marginTop: 2, fontSize: 12, lineHeight: "16px", color: MUTED }}>
              {busy ? "Adding to Hydra…" : "Not in your Hydra library yet"}
            </div>
          </div>
        </div>
        {!busy && (
          <div style={{ padding: "0 12px 12px", display: "flex", flexDirection: "column", gap: 8 }}>
            <div style={{ fontSize: 12, lineHeight: "16px", color: MUTED }}>
              {same
                ? `Your Hydra library already has ${titleOf(same)}. Is this the same game?`
                : "Add it to count its playtime, this session included."}
            </div>
            {same && <DialogButton onClick={() => void link()}>This is {titleOf(same)}</DialogButton>}
            <DialogButton
              onClick={() => {
                click(same ? "add_as_new_game" : "add_to_hydra");
                openAddGame(pending);
              }}
            >
              {same ? "Add as a new game" : "Add to Hydra"}
            </DialogButton>
          </div>
        )}
      </Card>
    </PanelSectionRow>
  );
}
