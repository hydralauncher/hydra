import cn from "classnames";
import type { AvatarFrame } from "@types";
import { Avatar } from "../avatar/avatar";
import { FrameArt } from "./frame-art";
import "./framed-avatar.scss";

const AVATAR_SHARE = 0.72;

export interface FramedAvatarProps {
  size: number;
  frame: AvatarFrame | null;
  src?: string | null;
  alt?: string;
  className?: string;
}

export function FramedAvatar({
  size,
  frame,
  src,
  alt,
  className,
}: Readonly<FramedAvatarProps>) {
  const frameSize = Math.round(size / AVATAR_SHARE);

  return (
    <span
      className={cn("framed-avatar", className)}
      style={{ width: size, height: size }}
    >
      <Avatar size={size} src={src} alt={alt} />
      {frame && (
        <span
          className="framed-avatar__frame"
          style={{ width: frameSize, height: frameSize }}
        >
          <FrameArt key={frame.assetUrl} frame={frame} />
        </span>
      )}
    </span>
  );
}
