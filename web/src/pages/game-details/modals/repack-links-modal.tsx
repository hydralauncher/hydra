import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { CopyIcon, LinkExternalIcon } from "@primer/octicons-react";

import { Button, Modal } from "@renderer/components";
import { useToast } from "@renderer/hooks";
import type { GameRepack } from "@types";

import { bridge } from "@renderer/platform";
import "./repack-links-modal.scss";

interface RepackLinksModalProps {
  visible: boolean;
  repack: GameRepack | null;
  onClose: () => void;
}

interface LinkGroup {
  label: string | null;
  links: { label: string | null; uri: string }[];
}

const isMagnet = (uri: string) => uri.startsWith("magnet:");

const isOpenable = (uri: string) => {
  if (isMagnet(uri)) return true;
  try {
    const { protocol } = new URL(uri);
    return protocol === "https:" || protocol === "http:";
  } catch {
    return false;
  }
};

/** Shows a magnet link without its long tracker list. */
const displayUri = (uri: string) => {
  if (!isMagnet(uri)) return uri;
  const hash = /xt=urn:btih:([a-z0-9]+)/i.exec(uri)?.[1];
  return hash ? `magnet:?xt=urn:btih:${hash}` : uri;
};

/**
 * Links-only download options: the browser has no downloader, so each repack
 * shows its links to open in the user's own app (torrent client, browser
 * download, hoster page) or to copy.
 */
export function RepackLinksModal({
  visible,
  repack,
  onClose,
}: Readonly<RepackLinksModalProps>) {
  const { t } = useTranslation("game_details");
  const { showSuccessToast } = useToast();

  const groups = useMemo<LinkGroup[]>(() => {
    if (!repack) return [];
    const multipart = (repack.uriGroups ?? []).filter(
      (group) => group.length > 1
    );
    const grouped = new Set(multipart.flat());
    const single = repack.uris.filter((uri) => !grouped.has(uri));
    return [
      ...(single.length > 0
        ? [{ label: null, links: single.map((uri) => ({ label: null, uri })) }]
        : []),
      ...multipart.map((group, index) => ({
        label:
          multipart.length > 1
            ? t("repack_links_mirror", { number: index + 1 })
            : null,
        links: group.map((uri, part) => ({
          label: t("repack_links_part", { number: part + 1 }),
          uri,
        })),
      })),
    ];
  }, [repack, t]);

  const allLinks = groups.flatMap((group) => group.links.map((l) => l.uri));
  const unavailable = new Set(repack?.unavailableUris ?? []);

  const openLink = (uri: string) => {
    // A magnet link goes to the system handler; it must not open a tab.
    if (isMagnet(uri)) {
      window.location.href = uri;
      return;
    }
    void bridge.openExternal(uri);
  };

  const copyLinks = async (uris: string[], message: string) => {
    await bridge.clipboard.writeText(uris.join("\n"));
    showSuccessToast(message);
  };

  return (
    <Modal
      visible={visible}
      title={repack?.title ?? ""}
      description={t("repack_links_description")}
      onClose={onClose}
    >
      <div className="repack-links-modal">
        {groups.map((group, groupIndex) => (
          <section
            key={group.label ?? `group-${groupIndex}`}
            className="repack-links-modal__group"
          >
            {group.label && (
              <h4 className="repack-links-modal__group-title">{group.label}</h4>
            )}
            <ul className="repack-links-modal__links">
              {group.links.map(({ label, uri }) => (
                <li
                  key={uri}
                  className={`repack-links-modal__link${
                    unavailable.has(uri)
                      ? " repack-links-modal__link--unavailable"
                      : ""
                  }`}
                >
                  <div className="repack-links-modal__link-text">
                    {label && (
                      <span className="repack-links-modal__link-label">
                        {label}
                      </span>
                    )}
                    <code title={uri}>{displayUri(uri)}</code>
                  </div>
                  <div className="repack-links-modal__link-actions">
                    {isOpenable(uri) && (
                      <Button
                        data-track="download_link_open"
                        theme="outline"
                        onClick={() => openLink(uri)}
                        title={t("open_link")}
                        aria-label={t("open_link")}
                      >
                        <LinkExternalIcon size={14} />
                      </Button>
                    )}
                    <Button
                      data-track="download_link_copy"
                      theme="outline"
                      onClick={() => copyLinks([uri], t("link_copied"))}
                      title={t("copy_link")}
                      aria-label={t("copy_link")}
                    >
                      <CopyIcon size={14} />
                    </Button>
                  </div>
                </li>
              ))}
            </ul>
          </section>
        ))}

        {allLinks.length > 1 && (
          <Button
            data-track="download_link_copy"
            theme="outline"
            onClick={() => copyLinks(allLinks, t("all_links_copied"))}
            className="repack-links-modal__copy-all"
          >
            <CopyIcon size={14} />
            {t("copy_all_links")}
          </Button>
        )}
      </div>
    </Modal>
  );
}
