import { SettingsRetroAchievements } from "./settings-retroachievements";

// Steam and Epic read the local launchers and debrid services call third-party
// APIs without CORS, so the browser keeps RetroAchievements only.
export function SettingsContextIntegrations() {
  return (
    <div className="settings-context-panel">
      <div className="settings-context-panel__group">
        <SettingsRetroAchievements />
      </div>
    </div>
  );
}
