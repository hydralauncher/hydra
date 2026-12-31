import { useContext, type MutableRefObject } from "react";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import { WidgetCanvas } from "../profile-widgets/canvas/widget-canvas";
import "./profile-showcase.scss";

export interface ProfileOverviewProps {
  isEditing: boolean;
  onEditingChange: (isEditing: boolean) => void;
  isSavingProfile: boolean;
  onSave: () => void;
  onCancel: () => void;
  onForbidden: () => void;
  onHighlightChange: (highlightColor: string) => void;
  finishRef: MutableRefObject<(() => Promise<boolean>) | null>;
}

export function ProfileOverview({
  isEditing,
  onEditingChange,
  isSavingProfile,
  onSave,
  onCancel,
  onForbidden,
  onHighlightChange,
  finishRef,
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
          isSavingProfile={isSavingProfile}
          onSave={onSave}
          onCancel={onCancel}
          onForbidden={onForbidden}
          onHighlightChange={onHighlightChange}
          finishRef={finishRef}
        />
      )}
    </div>
  );
}
