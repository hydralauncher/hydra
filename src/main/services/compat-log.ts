import fs from "node:fs";
import path from "node:path";
import { BrowserWindow } from "electron";
import { logsPath } from "@main/constants";
import type {
  CompatLogEntry,
  CompatLogLevel,
  CompatLogSource,
  LogFileChunk,
  LogFileInfo,
} from "@types";
import { logger } from "./logger";

const MAX_ENTRIES = 2000;
const MAX_LINE_LENGTH = 4000;
const MAX_READ_BYTES = 512 * 1024;
const COMPAT_LOG_FILE = "compatibility.log";
/** A log file past this size is moved to "<name>.old" (one old copy kept). */
const MAX_LOG_FILE_BYTES = 5 * 1024 * 1024;
const ROTATED_LOG_SUFFIX = ".old";

const LOG_FILE_PATTERN = /\.(log|txt)$/i;

/**
 * Collects everything that happens around Proton, Wine prefixes and the
 * compatibility tools in one place, streams it live to every window and
 * mirrors it to logs/compatibility.log so problems are visible in the UI.
 */
export class CompatLog {
  private static entries: CompatLogEntry[] = [];
  private static nextId = 1;
  private static writeQueue: Promise<void> = Promise.resolve();

  public static add(
    level: CompatLogLevel,
    source: CompatLogSource,
    message: string,
    gameId?: string | null
  ): CompatLogEntry {
    const trimmed =
      message.length > MAX_LINE_LENGTH
        ? `${message.slice(0, MAX_LINE_LENGTH)}…`
        : message;

    const entry: CompatLogEntry = {
      id: this.nextId++,
      timestamp: new Date().toISOString(),
      level,
      source,
      message: trimmed,
      gameId: gameId ?? null,
    };

    // Compatibility logging (Proton, umu, Wine tools) is Linux only: never
    // create compatibility.log or broadcast entries on Windows/macOS.
    if (process.platform !== "linux") return entry;

    this.entries.push(entry);
    if (this.entries.length > MAX_ENTRIES) {
      this.entries.splice(0, this.entries.length - MAX_ENTRIES);
    }

    this.appendToFile(entry);
    this.broadcast(entry);

    return entry;
  }

  public static info(
    source: CompatLogSource,
    message: string,
    gameId?: string | null
  ) {
    return this.add("info", source, message, gameId);
  }

  public static warn(
    source: CompatLogSource,
    message: string,
    gameId?: string | null
  ) {
    return this.add("warn", source, message, gameId);
  }

  public static error(
    source: CompatLogSource,
    message: string,
    gameId?: string | null
  ) {
    return this.add("error", source, message, gameId);
  }

  public static debug(
    source: CompatLogSource,
    message: string,
    gameId?: string | null
  ) {
    return this.add("debug", source, message, gameId);
  }

  /** Streams process output into the log line by line. */
  public static createLineWriter(
    source: CompatLogSource,
    gameId?: string | null,
    level: CompatLogLevel = "debug"
  ) {
    let buffer = "";

    const write = (chunk: Buffer | string) => {
      buffer += chunk.toString();
      const lines = buffer.split(/\r?\n|\r/);
      buffer = lines.pop() ?? "";
      for (const line of lines) {
        if (line.trim()) this.add(level, source, line, gameId);
      }
    };

    const flush = () => {
      if (buffer.trim()) this.add(level, source, buffer, gameId);
      buffer = "";
    };

    return { write, flush };
  }

  public static getEntries(): CompatLogEntry[] {
    return [...this.entries];
  }

  public static clear() {
    this.entries = [];
  }

  public static async listLogFiles(): Promise<LogFileInfo[]> {
    const entries = await fs.promises
      .readdir(logsPath, { withFileTypes: true })
      .catch(() => [] as fs.Dirent[]);

    const files = await Promise.all(
      entries
        .filter((entry) => entry.isFile() && LOG_FILE_PATTERN.test(entry.name))
        .map(async (entry) => {
          const stat = await fs.promises
            .stat(path.join(logsPath, entry.name))
            .catch(() => null);
          if (!stat) return null;
          return {
            name: entry.name,
            size: stat.size,
            modifiedAt: stat.mtime.toISOString(),
          } satisfies LogFileInfo;
        })
    );

    return files
      .filter((file): file is LogFileInfo => file !== null)
      .sort((a, b) => b.modifiedAt.localeCompare(a.modifiedAt));
  }

  /**
   * Reads a log file from logsPath. Without an offset the tail of the file is
   * returned; with an offset only the bytes written since then.
   */
  public static async readLogFile(
    name: string,
    offset?: number | null
  ): Promise<LogFileChunk> {
    const safeName = path.basename(name);
    if (safeName !== name || !LOG_FILE_PATTERN.test(safeName)) {
      throw new Error("Invalid log file name");
    }

    const filePath = path.join(logsPath, safeName);
    const stat = await fs.promises.stat(filePath).catch(() => null);
    if (!stat) {
      return { name: safeName, content: "", nextOffset: 0, truncated: false };
    }

    let start = offset ?? Math.max(0, stat.size - MAX_READ_BYTES);
    // File was rotated/cleared: start again from the tail.
    if (start > stat.size) start = Math.max(0, stat.size - MAX_READ_BYTES);

    let truncated = start > 0 && offset == null;
    if (stat.size - start > MAX_READ_BYTES) {
      start = stat.size - MAX_READ_BYTES;
      truncated = true;
    }

    const length = stat.size - start;
    if (length <= 0) {
      return { name: safeName, content: "", nextOffset: stat.size, truncated };
    }

    const handle = await fs.promises.open(filePath, "r");
    try {
      const buffer = Buffer.alloc(length);
      await handle.read(buffer, 0, length, start);
      return {
        name: safeName,
        content: buffer.toString("utf8"),
        nextOffset: stat.size,
        truncated,
      };
    } finally {
      await handle.close();
    }
  }

  /** Per-game log file, shared with umu-run's output for that game. */
  public static getGameLogFileName(gameId: string) {
    return `umu-${gameId.replaceAll(/[^\w.-]/g, "_")}.log`;
  }

  private static appendToFile(entry: CompatLogEntry) {
    const line = `[${entry.timestamp}] [${entry.level.toUpperCase()}] [${entry.source}]${
      entry.gameId ? ` [${entry.gameId}]` : ""
    } ${entry.message}\n`;

    const compatLogPath = path.join(logsPath, COMPAT_LOG_FILE);
    const targets = [compatLogPath];
    if (entry.gameId) {
      targets.push(path.join(logsPath, this.getGameLogFileName(entry.gameId)));
    }

    // Writes are queued so lines keep their order and a rotation never
    // races with an append. Every target is size-limited here, including a
    // game's log that only receives tool output (winecfg, winetricks…).
    this.writeQueue = this.writeQueue
      .then(async () => {
        await fs.promises.mkdir(logsPath, { recursive: true });
        await Promise.all(
          targets.map(async (target) => {
            await this.rotateIfTooLarge(target);
            await fs.promises.appendFile(target, line);
          })
        );
      })
      .catch((error) =>
        logger.warn("Failed to write compatibility log", error)
      );
  }

  /**
   * Rotates a per-game log before a new umu process opens it, so a running
   * game never keeps writing into a file that was moved to ".old".
   */
  public static prepareGameLogFile(filePath: string) {
    try {
      if (fs.statSync(filePath).size >= MAX_LOG_FILE_BYTES) {
        fs.renameSync(filePath, `${filePath}${ROTATED_LOG_SUFFIX}`);
      }
    } catch {
      // Missing file: nothing to rotate.
    }
    return filePath;
  }

  /**
   * Copy-then-truncate rather than rename: a running game may hold a game's
   * log open (umu opens it in append mode), and its writes keep landing in
   * the same, now emptied, file instead of the ".old" copy.
   */
  private static async rotateIfTooLarge(filePath: string) {
    const stat = await fs.promises.stat(filePath).catch(() => null);
    if (!stat || stat.size < MAX_LOG_FILE_BYTES) return;
    await fs.promises.copyFile(filePath, `${filePath}${ROTATED_LOG_SUFFIX}`);
    await fs.promises.truncate(filePath, 0);
  }

  private static broadcast(entry: CompatLogEntry) {
    for (const window of BrowserWindow.getAllWindows()) {
      if (window.isDestroyed() || window.webContents.isDestroyed()) continue;
      window.webContents.send("on-compat-log", entry);
    }
  }
}
