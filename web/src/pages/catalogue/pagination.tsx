import { Button } from "@renderer/components/button/button";
import {
  ChevronLeft,
  ChevronRight,
  ChevronsLeft,
  ChevronsRight,
} from "lucide-react";
import { useFormat } from "@renderer/hooks/use-format";
import { useEffect, useId, useRef, useState } from "react";
import type { ChangeEvent, KeyboardEvent, ReactNode, RefObject } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { Tooltip } from "react-tooltip";
import cn from "classnames";
import "./pagination.scss";

interface PageLinkProps {
  to: string;
  tooltip?: string;
  isCurrent?: boolean;
  children: ReactNode;
}

/**
 * A page of results is a URL, so each page is a link: it opens in a new tab
 * and can be copied. Styled like the outline Button.
 */
function PageLink({ to, tooltip, isCurrent, children }: PageLinkProps) {
  const tooltipId = useId();

  return (
    <>
      <Link
        data-track="catalogue_page"
        to={to}
        className={cn("button", "pagination__button", {
          "button--outline": !isCurrent,
          "button--primary pagination__button--current": isCurrent,
        })}
        aria-current={isCurrent ? "page" : undefined}
        aria-label={tooltip}
        {...(tooltip
          ? {
              "data-tooltip-id": tooltipId,
              "data-tooltip-place": "top",
              "data-tooltip-content": tooltip,
            }
          : {})}
      >
        {children}
      </Link>
      {tooltip && <Tooltip id={tooltipId} />}
    </>
  );
}

interface JumpControlProps {
  isOpen: boolean;
  value: string;
  totalPages: number;
  inputRef: RefObject<HTMLInputElement | null>;
  goToPageLabel: string;
  onOpen: () => void;
  onClose: () => void;
  onChange: (e: ChangeEvent<HTMLInputElement>) => void;
  onKeyDown: (e: KeyboardEvent<HTMLInputElement>) => void;
}

function JumpControl({
  isOpen,
  value,
  totalPages,
  inputRef,
  goToPageLabel,
  onOpen,
  onClose,
  onChange,
  onKeyDown,
}: JumpControlProps) {
  return isOpen ? (
    <input
      ref={inputRef}
      type="text"
      min={1}
      max={totalPages}
      inputMode="numeric"
      pattern="[0-9]*"
      className="pagination__page-input"
      value={value}
      onChange={onChange}
      onKeyDown={onKeyDown}
      onBlur={onClose}
      aria-label={goToPageLabel}
    />
  ) : (
    <Button theme="outline" className="pagination__button" onClick={onOpen}>
      ...
    </Button>
  );
}

interface PaginationProps {
  page: number;
  totalPages: number;
  /** The URL of a page of results, keeping the current search. */
  getPageHref: (page: number) => string;
  /** For the "go to page" field, which can't be a link. */
  onPageChange: (page: number) => void;
}

export function Pagination({
  page,
  totalPages,
  getPageHref,
  onPageChange,
}: Readonly<PaginationProps>) {
  const { t } = useTranslation("catalogue");
  const { formatNumber } = useFormat();

  const [isJumpOpen, setIsJumpOpen] = useState(false);
  const [jumpValue, setJumpValue] = useState<string>("");
  const jumpInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (isJumpOpen) {
      setJumpValue("");
      setTimeout(() => jumpInputRef.current?.focus(), 0);
    }
  }, [isJumpOpen, page]);

  if (totalPages <= 1) return null;

  const visiblePages = 5;

  let startPage = Math.max(1, page - 1);
  let endPage = startPage + visiblePages - 1;

  if (endPage > totalPages) {
    endPage = totalPages;
    startPage = Math.max(1, endPage - visiblePages + 1);
  }

  const showLeadingJump = endPage >= totalPages && startPage > 1;
  const showTrailingJump = endPage < totalPages;

  const onJumpChange = (e: ChangeEvent<HTMLInputElement>) => {
    const raw = e.target.value;
    const digitsOnly = raw.replaceAll(/\D+/g, "");
    if (digitsOnly === "") {
      setJumpValue("");
      return;
    }
    const num = Number.parseInt(digitsOnly, 10);
    if (Number.isNaN(num)) {
      setJumpValue("");
      return;
    }
    if (num < 1) {
      setJumpValue("1");
      return;
    }
    if (num > totalPages) {
      setJumpValue(String(totalPages));
      return;
    }
    setJumpValue(String(num));
  };

  const onJumpKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    const controlKeys = [
      "Backspace",
      "Delete",
      "Tab",
      "ArrowLeft",
      "ArrowRight",
      "Home",
      "End",
    ];

    if (controlKeys.includes(e.key) || e.ctrlKey || e.metaKey) {
      return;
    }

    if (e.key === "Enter") {
      const sanitized = jumpValue.replaceAll(/\D+/g, "");
      if (sanitized.trim() === "") return;
      const parsed = Number.parseInt(sanitized, 10);
      if (Number.isNaN(parsed)) return;
      const target = Math.max(1, Math.min(totalPages, parsed));
      onPageChange(target);
      setIsJumpOpen(false);
    } else if (e.key === "Escape") {
      setIsJumpOpen(false);
    } else if (!/^\d$/.test(e.key)) {
      e.preventDefault();
    }
  };

  const goToPageLabel = t("go_to_page", { defaultValue: "Go to page" });
  const firstPageTooltip = t("go_to_first_page", {
    defaultValue: "Go to first page",
  });
  const previousPageTooltip = t("go_to_previous_page", {
    defaultValue: "Go to previous page",
  });
  const nextPageTooltip = t("go_to_next_page", {
    defaultValue: "Go to next page",
  });
  const lastPageTooltip = t("go_to_last_page", {
    defaultValue: "Go to last page",
  });

  return (
    <nav
      className="pagination"
      aria-label={t("pagination", { defaultValue: "Pagination" })}
    >
      {startPage > 1 && (
        <PageLink to={getPageHref(1)} tooltip={firstPageTooltip}>
          <ChevronsLeft
            size={18}
            strokeWidth={2.25}
            absoluteStrokeWidth
            aria-hidden="true"
          />
        </PageLink>
      )}

      {page === 1 ? (
        <Button
          theme="outline"
          className="pagination__button"
          disabled
          aria-label={previousPageTooltip}
        >
          <ChevronLeft
            size={16}
            strokeWidth={2.25}
            absoluteStrokeWidth
            aria-hidden="true"
          />
        </Button>
      ) : (
        <PageLink to={getPageHref(page - 1)} tooltip={previousPageTooltip}>
          <ChevronLeft
            size={16}
            strokeWidth={2.25}
            absoluteStrokeWidth
            aria-hidden="true"
          />
        </PageLink>
      )}

      {showLeadingJump && (
        <>
          <PageLink to={getPageHref(1)}>{formatNumber(1)}</PageLink>
          <JumpControl
            isOpen={isJumpOpen}
            value={jumpValue}
            totalPages={totalPages}
            inputRef={jumpInputRef}
            goToPageLabel={goToPageLabel}
            onOpen={() => setIsJumpOpen(true)}
            onClose={() => setIsJumpOpen(false)}
            onChange={onJumpChange}
            onKeyDown={onJumpKeyDown}
          />
        </>
      )}

      {Array.from(
        { length: endPage - startPage + 1 },
        (_, i) => startPage + i
      ).map((pageNumber) => (
        <PageLink
          key={pageNumber}
          to={getPageHref(pageNumber)}
          isCurrent={page === pageNumber}
        >
          {formatNumber(pageNumber)}
        </PageLink>
      ))}

      {showTrailingJump && (
        <>
          <JumpControl
            isOpen={isJumpOpen}
            value={jumpValue}
            totalPages={totalPages}
            inputRef={jumpInputRef}
            goToPageLabel={goToPageLabel}
            onOpen={() => setIsJumpOpen(true)}
            onClose={() => setIsJumpOpen(false)}
            onChange={onJumpChange}
            onKeyDown={onJumpKeyDown}
          />

          <PageLink to={getPageHref(totalPages)}>
            {formatNumber(totalPages)}
          </PageLink>
        </>
      )}

      {page >= totalPages ? (
        <Button
          theme="outline"
          className="pagination__button"
          disabled
          aria-label={nextPageTooltip}
        >
          <ChevronRight
            size={16}
            strokeWidth={2.25}
            absoluteStrokeWidth
            aria-hidden="true"
          />
        </Button>
      ) : (
        <PageLink to={getPageHref(page + 1)} tooltip={nextPageTooltip}>
          <ChevronRight
            size={16}
            strokeWidth={2.25}
            absoluteStrokeWidth
            aria-hidden="true"
          />
        </PageLink>
      )}

      {endPage < totalPages && (
        <PageLink to={getPageHref(totalPages)} tooltip={lastPageTooltip}>
          <ChevronsRight
            size={18}
            strokeWidth={2.25}
            absoluteStrokeWidth
            aria-hidden="true"
          />
        </PageLink>
      )}
    </nav>
  );
}
