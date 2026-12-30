import asyncio
import json
import os
import time

import decky

# The backend is Hydra's own code (crates/hydra-decky in this
# repository). It runs once per request and prints one JSON line.
BACKEND_PATH = os.path.join(decky.DECKY_PLUGIN_DIR, "bin", "hydra-decky")
STATE_DIR = decky.DECKY_PLUGIN_RUNTIME_DIR

# How often a running game's playtime is written.
TICK_SECONDS = 60
# A game's last writes to its save can land after Steam reports it closed.
SETTLE_SECONDS = 3
# How often a session's end is tried again while Hydra runs on the desktop.
END_RETRY_SECONDS = 30


def backend_env() -> dict[str, str]:
    env = dict(os.environ)
    # Decky's own libraries must not leak into the backend.
    env.pop("LD_LIBRARY_PATH", None)
    env["HOME"] = decky.DECKY_USER_HOME
    # The backend's log goes to files in the state folder.
    env["HYDRA_LOG_QUIET"] = "1"
    return env


class Session:
    def __init__(self, started_at: float | None = None) -> None:
        # When the game started (seconds since the epoch). A custom game added
        # while it runs started before its session: the backend counted the
        # time until now.
        self.started_at = started_at if started_at is not None else time.time()
        self.counted_until = time.monotonic()
        self.stopped = asyncio.Event()
        self.task: asyncio.Task | None = None


class Plugin:
    async def _main(self):
        self.lock = asyncio.Lock()
        self.sessions: dict[str, Session] = {}
        # Ended sessions the backend didn't take yet (Hydra ran on the
        # desktop): their last playtime, in milliseconds.
        self.closing: dict[str, float] = {}
        self.retries: dict[str, asyncio.Task] = {}
        # A game's starts and ends go in order, waits included: an end must
        # not close the session of a quick restart.
        self.game_locks: dict[str, asyncio.Lock] = {}

    def _game_lock(self, key: str) -> asyncio.Lock:
        return self.game_locks.setdefault(key, asyncio.Lock())

    async def _unload(self):
        for key, session in list(self.sessions.items()):
            await self._stop(session)
            await self._count(key, session)
        self.sessions.clear()
        for task in self.retries.values():
            task.cancel()

    async def _run(self, *args: str) -> dict:
        # One at a time: the launcher's database takes one process.
        async with self.lock:
            try:
                process = await asyncio.create_subprocess_exec(
                    BACKEND_PATH,
                    STATE_DIR,
                    *args,
                    stdout=asyncio.subprocess.PIPE,
                    stderr=asyncio.subprocess.PIPE,
                    env=backend_env(),
                )
                stdout, stderr = await process.communicate()
            except OSError as error:
                decky.logger.error(f"backend {args[0]}: {error}")
                return {"ok": False, "error": "backend_missing", "message": str(error)}
        lines = stdout.decode("utf-8", "replace").strip().splitlines()
        try:
            answer = json.loads(lines[-1])
        except (IndexError, ValueError):
            message = stderr.decode("utf-8", "replace").strip()[-2000:]
            decky.logger.error(f"backend {args[0]} (exit {process.returncode}): {message}")
            return {"ok": False, "error": "backend_failed", "message": message}
        if not answer.get("ok"):
            decky.logger.warning(f"backend {args[0]}: {answer.get('error')}: {answer.get('message')}")
        return answer

    async def log(self, message: str):
        """What the panel ran into, for the plugin's log: Steam's own log keeps none of it."""
        decky.logger.warning(f"panel: {message}")

    # ---- the account and its games

    async def status(self):
        return await self._run("status")

    async def account(self):
        return await self._run("account")

    async def checkout(self):
        return await self._run("checkout")

    async def sync_library(self):
        return await self._run("sync-library")

    async def recents(self):
        return await self._run("recents")

    # A game is a Steam app id or "custom:<object id>".

    async def game(self, key: str):
        return await self._run("game", key)

    # ---- cloud saves

    async def cloud_status(self, key: str):
        return await self._run("cloud-status", key)

    async def cloud_sync(self, key: str):
        return await self._run("cloud-sync", key)

    async def cloud_resolve(self, key: str, side: str):
        return await self._run("cloud-resolve", key, side)

    async def cloud_automatic(self, key: str, enabled: bool):
        return await self._run("cloud-automatic", key, "on" if enabled else "off")

    async def sweep(self):
        return await self._run("sweep")

    # ---- save folders

    async def save_locations(self, key: str):
        return await self._run("save-locations", key)

    async def session_files(self, key: str):
        return await self._run("session-files", key)

    async def save_add(self, key: str, path: str, kind: str):
        return await self._run("save-add", key, path, kind)

    async def save_remove(self, key: str, raw_path: str):
        return await self._run("save-remove", key, raw_path)

    async def save_change(self, key: str, raw_path: str, path: str, kind: str):
        return await self._run("save-change", key, raw_path, path, kind)

    # ---- non-Steam games (Steam shortcuts)

    async def shortcut(self, shortcut_id: str, executable: str, name: str):
        return await self._run("shortcut", shortcut_id, executable, name)

    async def igdb_titles(self, text: str):
        return await self._run("igdb-titles", text)

    async def catalogue_match(self, title: str):
        return await self._run("catalogue-match", title)

    async def add_custom(
        self, shortcut_id: str, executable: str, started_at: int, title: str, igdb_id: int | None
    ):
        args = ["add-custom", shortcut_id, executable, str(int(started_at)), title]
        if igdb_id:
            args.append(str(int(igdb_id)))
        return await self._started(await self._run(*args), started_at)

    async def add_catalogue(
        self, shortcut_id: str, executable: str, started_at: int, app_id: str, title: str
    ):
        answer = await self._run(
            "add-catalogue", shortcut_id, executable, str(int(started_at)), app_id, title
        )
        return await self._started(answer, started_at)

    async def bind(self, shortcut_id: str, executable: str, started_at: int, key: str):
        answer = await self._run("bind", shortcut_id, executable, str(int(started_at)), key)
        return await self._started(answer, started_at)

    async def _started(self, answer: dict, started_at: int) -> dict:
        """A session the backend started for a game added while it runs."""
        if answer.get("ok"):
            key = answer["data"]["game"]["key"]
            if key not in self.sessions:
                self._track(key, started_at / 1000)
        return answer

    # ---- game sessions

    async def sessions_started_at(self):
        """The running sessions' start times, in milliseconds since the epoch."""
        return {key: int(s.started_at * 1000) for key, s in self.sessions.items()}

    async def session_start(
        self, key: str, title: str, shortcut: bool = False, started_at: int = 0
    ):
        """`started_at`: when the game started, in milliseconds since the epoch,
        if before now (it ran before the panel followed it); 0 for now."""
        async with self._game_lock(key):
            if key in self.sessions:
                return {"ok": True, "data": None}
            if key in self.closing:
                # the last session ends first: the backend keeps one per game
                answer = await self._end(key, self.closing[key])
                if answer.get("error") == "launcher_running":
                    return answer
            args = ["session-start", key, title, "shortcut" if shortcut else ""]
            if started_at:
                args.append(str(int(started_at)))
            answer = await self._run(*args)
            if answer.get("ok"):
                # the backend counted the time until now
                self._track(key, started_at / 1000 if started_at else None)
            return answer

    async def session_resume(self, key: str):
        """A game that was already running when the plugin loaded."""
        if key not in self.sessions:
            self._track(key)

    async def session_end(self, key: str):
        async with self._game_lock(key):
            session = self.sessions.pop(key, None)
            delta = 0.0
            if session:
                await self._stop(session)
                delta = (time.monotonic() - session.counted_until) * 1000
            await asyncio.sleep(SETTLE_SECONDS)
            return await self._end(key, delta)

    async def _end(self, key: str, delta: float) -> dict:
        answer = await self._run("session-end", key, str(int(delta)))
        if answer.get("error") != "launcher_running":
            self.closing.pop(key, None)
            return answer
        # The session's time and save wait until Hydra on the desktop closes.
        self.closing[key] = delta
        if key not in self.retries:
            task = asyncio.get_running_loop().create_task(self._end_later(key))
            self.retries[key] = task
        return answer

    async def _end_later(self, key: str) -> None:
        try:
            while key in self.closing:
                await asyncio.sleep(END_RETRY_SECONDS)
                async with self._game_lock(key):
                    if key in self.closing:
                        await self._end(key, self.closing[key])
        finally:
            self.retries.pop(key, None)

    def _track(self, key: str, started_at: float | None = None) -> None:
        session = Session(started_at)
        self.sessions[key] = session
        session.task = asyncio.get_running_loop().create_task(self._tick(key, session))

    async def _stop(self, session: Session) -> None:
        session.stopped.set()
        if session.task:
            # A tick in flight finishes first, so its time isn't counted twice.
            await asyncio.gather(session.task, return_exceptions=True)

    async def _tick(self, key: str, session: Session) -> None:
        while not session.stopped.is_set():
            try:
                await asyncio.wait_for(session.stopped.wait(), TICK_SECONDS)
            except asyncio.TimeoutError:
                await self._count(key, session)

    async def _count(self, key: str, session: Session) -> None:
        now = time.monotonic()
        delta = (now - session.counted_until) * 1000
        answer = await self._run("session-tick", key, str(int(delta)))
        # What wasn't written stays counted for the next try.
        if answer.get("ok"):
            session.counted_until = now
