import cn from "classnames";
import { CheckIcon } from "@primer/octicons-react";

interface EditProfileTileProps {
  label: string;
  isOn: boolean;
  hasName?: boolean;
  onClick: () => void;
  children: React.ReactNode;
}

export function EditProfileTile({
  label,
  isOn,
  hasName = false,
  onClick,
  children,
}: Readonly<EditProfileTileProps>) {
  return (
    <button
      type="button"
      className={cn("edit-profile-media__tile", {
        "edit-profile-media__tile--on": isOn,
        "edit-profile-media__tile--named": hasName,
      })}
      aria-label={label}
      title={label}
      aria-pressed={isOn}
      onClick={onClick}
    >
      <span className="edit-profile-media__thumb">{children}</span>
      {hasName && <span className="edit-profile-media__name">{label}</span>}
      {isOn && (
        <em className="edit-profile-media__check">
          <CheckIcon size={12} />
        </em>
      )}
    </button>
  );
}
