import { useContext } from "react";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import { WidgetCanvas } from "../profile-widgets/canvas/widget-canvas";
import "./profile-showcase.scss";

export interface ProfileOverviewProps {
  isEditing: boolean;
  onEditingChange: (isEditing: boolean) => void;
}

export function ProfileOverview({
  isEditing,
  onEditingChange,
}: Readonly<ProfileOverviewProps>) {
  const { userProfile, isMe } = useContext(userProfileContext);

  return (
    <div
      className={cn("profile-overview", {
        "profile-overview--editing": isEditing,
      })}
      data-editing={isEditing}
    >
      {userProfile && (
        <WidgetCanvas
          userId={userProfile.id}
          owner={isMe}
          editing={isEditing}
          onEditingChange={onEditingChange}
        />
      )}
    </div>
  );
}
