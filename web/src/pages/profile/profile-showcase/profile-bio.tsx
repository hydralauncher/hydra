import { useContext, useRef } from "react";
import { useIsTextCut } from "../profile-content/showcase/use-is-text-cut";
import { showTip } from "../profile-widgets/tooltip/cursor-tip-store";
import { TipEnabledContext, useTip } from "../profile-widgets/tooltip/use-tip";

const TIP_SPACE_PX = 322;

export function ProfileBio({ text }: Readonly<{ text: string }>) {
  const textRef = useRef<HTMLParagraphElement>(null);
  const isTipEnabled = useContext(TipEnabledContext);
  const { isCut } = useIsTextCut(textRef, textRef, text, true);
  const tip = useTip();
  const canOpen = isCut && isTipEnabled;

  const showUnderText = () => {
    const element = textRef.current;
    if (!element) return;
    const { left, bottom } = element.getBoundingClientRect();
    showTip(
      { kind: "text", text },
      {
        clientX: Math.min(left, window.innerWidth - TIP_SPACE_PX),
        clientY: bottom,
      }
    );
  };

  const showOnFocus = () => {
    requestAnimationFrame(() => {
      if (textRef.current?.matches(":focus-visible")) showUnderText();
    });
  };

  return (
    <p
      ref={textRef}
      className="profile-showcase-hero__bio"
      tabIndex={canOpen ? 0 : undefined}
      {...tip(isCut ? { kind: "text", text } : null)}
      onClick={canOpen ? showUnderText : undefined}
      onFocus={canOpen ? showOnFocus : undefined}
    >
      {text}
    </p>
  );
}
