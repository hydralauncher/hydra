import cn from "classnames";
import { CheckIcon } from "@primer/octicons-react";

interface EditProfileTileProps {
  label: string;
  sub?: string;
  isOn: boolean;
  isWide?: boolean;
  disabled?: boolean;
  onClick?: () => void;
  children?: React.ReactNode;
}

export function EditProfileTile({
  label,
  sub,
  isOn,
  isWide = false,
  disabled = false,
  onClick,
  children,
}: Readonly<EditProfileTileProps>) {
  const isCompact = sub === undefined;
  return (
    <button
      type="button"
      className={cn("edit-profile-media__tile", {
        "edit-profile-media__tile--on": isOn,
        "edit-profile-media__tile--compact": isCompact,
      })}
      aria-label={isCompact ? label : undefined}
      title={isCompact ? label : undefined}
      aria-pressed={isOn}
      disabled={disabled}
      onClick={onClick}
    >
      <span
        className={cn("edit-profile-media__thumb", {
          "edit-profile-media__thumb--wide": isWide,
        })}
      >
        {children}
      </span>
      {!isCompact && (
        <>
          <b>{label}</b>
          <span>{sub}</span>
        </>
      )}
      {isOn && (
        <em className="edit-profile-media__check">
          <CheckIcon size={12} />
        </em>
      )}
    </button>
  );
}
