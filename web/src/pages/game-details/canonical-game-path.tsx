import { useEffect } from "react";
import { useLocation, useNavigate, useParams } from "react-router";
import { buildGamePath, KEEP_SCROLL_STATE, slugifyGameTitle } from "@shared";

interface CanonicalGamePathProps {
  /** The loaded game's title. Nothing happens while it is empty. */
  title: string;
  /** The part of the path after the slug, such as `/achievements`. */
  suffix?: string;
}

/**
 * Fixes the readable slug in a game URL once the title is known, so a link
 * without a slug, or with an old one, ends on `/game/:shop/:objectId/:slug`.
 */
export function CanonicalGamePath({
  title,
  suffix = "",
}: Readonly<CanonicalGamePathProps>) {
  const { shop, objectId, slug = "" } = useParams();
  const { search, hash } = useLocation();
  const navigate = useNavigate();

  useEffect(() => {
    if (!title || !shop || !objectId) return;
    if (slug === slugifyGameTitle(title)) return;

    navigate(
      `${buildGamePath({ shop, objectId, title })}${suffix}${search}${hash}`,
      { replace: true, state: KEEP_SCROLL_STATE }
    );
  }, [hash, navigate, objectId, search, shop, slug, suffix, title]);

  return null;
}
