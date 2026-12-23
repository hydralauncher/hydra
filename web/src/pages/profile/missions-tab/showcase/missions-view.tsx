import { useGamificationProgress } from "@renderer/hooks";
import { MissionsSidebar, MissionsTab } from "../missions-tab";
import "./missions.scss";

export function MissionsView() {
  const { progress } = useGamificationProgress();

  return (
    <div className="missions-view">
      <div className="missions-view__main">
        <MissionsTab />
      </div>
      {progress && (
        <div className="missions-view__side">
          <MissionsSidebar progress={progress} />
        </div>
      )}
    </div>
  );
}
