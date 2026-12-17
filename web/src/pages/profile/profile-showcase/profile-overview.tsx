import cn from "classnames";
import "./profile-showcase.scss";

export interface ProfileOverviewProps {
  isEditing: boolean;
  onEditingChange: (isEditing: boolean) => void;
}

export function ProfileOverview({ isEditing }: Readonly<ProfileOverviewProps>) {
  return (
    <div
      className={cn("profile-overview", {
        "profile-overview--editing": isEditing,
      })}
      data-editing={isEditing}
    />
  );
}
