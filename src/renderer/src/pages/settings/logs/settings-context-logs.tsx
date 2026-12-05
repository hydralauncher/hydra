import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSearchParams } from "react-router-dom";
import cn from "classnames";
import {
  CopyIcon,
  FileDirectoryIcon,
  MoveToBottomIcon,
  MoveToTopIcon,
} from "@primer/octicons-react";

import { Button } from "@renderer/components";
import { useAppSelector, useToast } from "@renderer/hooks";
import type { LogFileInfo } from "@types";

import "./settings-context-logs.scss";

/** Same limits as Heroic's LogBox. */
const MAX_LINES = 1000;
const REFRESH_MS = 1000;
const LOG_FILES_REFRESH_MS = 5000;

const GAME_LOG_PATTERN = /^umu-(.+)\.log$/;

interface LogChoice {
  title: string;
  file: string;
}

function LogBox({ content }: Readonly<{ content: string }>) {
  const { t } = useTranslation("settings");
  const boxRef = useRef<HTMLDivElement>(null);
  const [atEnd, setAtEnd] = useState(true);
  const [scrollable, setScrollable] = useState(false);
  const stickToEnd = useRef(true);

  let lines = content.split("\n");
  let sliced = false;
  if (lines.length > MAX_LINES) {
    lines = ["...", ...lines.slice(-MAX_LINES)];
    sliced = true;
  }

  const syncScrollState = () => {
    const box = boxRef.current;
    if (!box) return;
    const overflow = box.scrollHeight - box.clientHeight;
    setScrollable(overflow > 8);
    const isAtEnd = box.scrollTop >= overflow - 8;
    setAtEnd(isAtEnd);
    stickToEnd.current = isAtEnd;
  };

  useEffect(() => {
    const box = boxRef.current;
    if (box && stickToEnd.current) box.scrollTop = box.scrollHeight;
    syncScrollState();
  }, [content]);

  const jump = () => {
    const box = boxRef.current;
    if (!box) return;
    box.scrollTo({ top: atEnd ? 0 : box.scrollHeight, behavior: "smooth" });
  };

  return (
    <>
      {sliced && (
        <span className="logs-panel__hint">
          {t("logs_long_log_hint", {
            defaultValue: "Log truncated, last 1000 lines are shown!",
          })}
        </span>
      )}
      <div className="logs-panel__box-wrapper">
        {scrollable && (
          <button
            type="button"
            className="logs-panel__jump"
            onClick={jump}
            title={
              atEnd
                ? t("logs_jump_start", {
                    defaultValue: "Jump to the start of the log",
                  })
                : t("logs_jump_end", {
                    defaultValue: "Jump to the end of the log",
                  })
            }
          >
            {atEnd ? <MoveToTopIcon /> : <MoveToBottomIcon />}
          </button>
        )}
        <div
          ref={boxRef}
          className="logs-panel__box"
          onScroll={syncScrollState}
          role="log"
        >
          {lines.map((line, index) => {
            const lower = line.toLowerCase();
            return (
              <p
                // eslint-disable-next-line react/no-array-index-key
                key={index}
                className={cn("logs-panel__line", {
                  "logs-panel__line--error":
                    lower.includes(" err") || lower.includes("[error]"),
                  "logs-panel__line--warning":
                    lower.includes(" warn") || lower.includes("[warn]"),
                })}
              >
                {line}
              </p>
            );
          })}
        </div>
      </div>
    </>
  );
}

export function SettingsContextLogs() {
  const { t } = useTranslation("settings");
  const { showSuccessToast } = useToast();
  const [searchParams] = useSearchParams();
  const library = useAppSelector((state) => state.library.value);

  const [files, setFiles] = useState<LogFileInfo[]>([]);
  const [selected, setSelected] = useState<string>(
    () => searchParams.get("log") ?? "compatibility.log"
  );
  const [content, setContent] = useState("");
  const [exists, setExists] = useState(false);
  const [refreshing, setRefreshing] = useState(true);
  const fetching = useRef(false);

  useEffect(() => {
    const load = () => window.electron.listLogFiles().then(setFiles);
    void load();
    const interval = setInterval(load, LOG_FILES_REFRESH_MS);
    return () => clearInterval(interval);
  }, []);

  const choices = useMemo<LogChoice[]>(() => {
    const titleById = new Map(
      library.map((game) => [game.objectId, game.title] as const)
    );
    const base: LogChoice[] = [
      { title: "Hydra", file: "compatibility.log" },
      { title: "umu", file: "umu.log" },
      {
        title: t("logs_errors", { defaultValue: "Errors" }),
        file: "error.txt",
      },
      {
        title: t("logs_general", { defaultValue: "General" }),
        file: "info.txt",
      },
    ];
    const gameLogs = files
      .map((file) => {
        const match = GAME_LOG_PATTERN.exec(file.name);
        if (!match) return null;
        const title = titleById.get(match[1]);
        return { title: title ?? match[1], file: file.name };
      })
      .filter((choice): choice is LogChoice => choice !== null)
      .sort((a, b) => a.title.localeCompare(b.title));
    return [...base, ...gameLogs];
  }, [files, library, t]);

  useEffect(() => {
    let cancelled = false;
    setRefreshing(true);

    const read = () => {
      if (fetching.current) return;
      fetching.current = true;
      window.electron
        .readLogFile(selected)
        .then((chunk) => {
          if (cancelled) return;
          const hasContent = chunk.content.length > 0;
          setExists(hasContent);
          const next = hasContent
            ? chunk.content
            : t("logs_no_file", { defaultValue: "No log file found." });
          setContent((previous) => (previous === next ? previous : next));
        })
        .catch(() => {
          if (cancelled) return;
          setExists(false);
          setContent(
            t("logs_read_error", {
              defaultValue: "Internal error reading log file",
            })
          );
        })
        .finally(() => {
          fetching.current = false;
          if (!cancelled) setRefreshing(false);
        });
    };

    read();
    const interval = setInterval(read, REFRESH_MS);
    return () => {
      cancelled = true;
      clearInterval(interval);
    };
  }, [selected, t]);

  const handleCopy = async () => {
    await navigator.clipboard.writeText(content);
    showSuccessToast(t("logs_copied", { defaultValue: "Copied to clipboard" }));
  };

  return (
    <div className="settings-context-panel logs-panel">
      <div className="logs-panel__intro">
        <h3>
          {t("logs_instructions_title", {
            defaultValue: "How to report a problem?",
          })}
        </h3>
        <p>
          {t("logs_description", {
            defaultValue:
              'These logs refresh live. "Hydra" shows Proton downloads, prefix creation, winetricks, winecfg and launch errors; each game has its own log with the full Proton/umu output.',
          })}
        </p>
      </div>

      <div className="logs-panel__wrapper">
        <div className="logs-panel__buttongroup">
          {choices.map((choice) => (
            <button
              type="button"
              key={choice.file}
              className={cn("logs-panel__button", {
                "logs-panel__button--chosen": choice.file === selected,
              })}
              onClick={() => {
                if (choice.file === selected) return;
                setRefreshing(true);
                setContent("");
                setSelected(choice.file);
              }}
              title={choice.file}
            >
              {choice.title}
            </button>
          ))}
        </div>

        {refreshing ? (
          <div className="logs-panel__box logs-panel__box--loading">
            {t("logs_loading", { defaultValue: "Loading…" })}
          </div>
        ) : (
          <LogBox content={content} />
        )}
      </div>

      <div className="logs-panel__footer">
        {exists && (
          <>
            <Button
              theme="outline"
              onClick={() => window.electron.openLogsFolder()}
            >
              <FileDirectoryIcon />
              {t("logs_show_in_folder", {
                defaultValue: "Show log file in folder",
              })}
            </Button>
            <Button theme="outline" onClick={handleCopy}>
              <CopyIcon />
              {t("logs_copy", { defaultValue: "Copy log to clipboard" })}
            </Button>
          </>
        )}
      </div>
    </div>
  );
}
