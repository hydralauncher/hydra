# Hydra in the browser

The Hydra Launcher interface as a plain Vite + React app. It lives in the
Hydra repository next to the desktop app, and both apps take every shared
UI change together. Desktop app changes the web
app hasn't taken yet are in [docs/desktop-parity.md](docs/desktop-parity.md). Where a
browser tab needs something else (a site header, links, document scrolling, a
phone layout), it differs from the desktop app; see [docs/web-shell.md](docs/web-shell.md).

The translations are the desktop app's own files, `../assets/locales/<lang>/translation.json`:
`locales/index.ts` imports them, so a string added or changed there reaches
both apps.

## Run it

```sh
yarn
cp .env.example .env.development.local   # then edit
yarn dev                                  # http://localhost:5180
yarn build                                # type check + production build in dist/
```

| Variable                    | Use                                                      |
| --------------------------- | -------------------------------------------------------- |
| `VITE_API_URL`              | Hydra API base URL. In dev keep `/api`: Vite proxies it. |
| `HYDRA_DEV_API_TARGET`      | Where the dev server sends `/api`.                       |
| `VITE_AUTH_URL`             | Hydra Auth (sign in, sign up).                           |
| `VITE_CHECKOUT_URL`         | Hydra Cloud checkout.                                    |
| `VITE_SENTRY_DSN`           | Optional.                                                |
| `VITE_POSTHOG_TOKEN`        | Analytics: the PostHog project token. Production only.   |
| `VITE_ANALYTICS_CONFIG_URL` | Analytics: the remote settings file. Production only.    |

The dev port is 5180, not 5173: Hydra Auth already treats `localhost:5173`
as a launcher dev host.

Node 24 (22.22 at least, for React Router 8) and Yarn 1.

## Deploy

The app is a Cloudflare Worker with static assets (`wrangler.jsonc`): `dist/`
is uploaded as is, and every path without a file gets `index.html`. Only game
and profile pages run code: `worker/index.ts` writes their link-preview tags
into `index.html` (see [docs/web-shell.md](docs/web-shell.md)). `public/_headers`
sets HSTS and a year of immutable caching for the hashed files in `/assets/`.

| Environment | Host                       | API                            | Deploys                     |
| ----------- | -------------------------- | ------------------------------ | --------------------------- |
| Production  | `app.hydralauncher.gg`     | `api.hydralauncher.gg`         | By hand: "Web app deploy"   |
| Staging     | `staging.hydralauncher.gg` | `api-staging.hydralauncher.gg` | Every push to main (`web/`) |

`.github/workflows/web-deploy.yml` builds with the `WEB_*` repository
variables and deploys with `CLOUDFLARE_API_TOKEN`; hydra-api/infra manages
both, plus the DNS records. Staging also sends `X-Robots-Tag: noindex`.

The API host must stay same-site with the app host (both under
`hydralauncher.gg`), because the session cookie is `SameSite=Strict`. Don't
build production against `hydra-api-us-east-1.losbroxas.org`.

## Analytics

`src/services/analytics` sends the same events as the desktop app.
It sends only from `https://app.hydralauncher.gg`, from builds that have both
`VITE_POSTHOG_TOKEN` and `VITE_ANALYTICS_CONFIG_URL`, and only for the share of
browsers in the remote settings file. Everywhere else it does nothing.

- The settings file is on another host, so its answer must have
  `Access-Control-Allow-Origin: https://app.hydralauncher.gg` (or `*`).
  Without it the browser hides the file and nothing is sent.
- Give a new button `data-track="name"` and add the name to
  `src/services/analytics/names.ts` (and to the desktop app's list). A name that is not on
  the list counts as `other`.
- `localStorage["hydra-analytics-debug"] = "1"` and a reload print every event
  in the console instead of sending it, in any build.
- There is no posthog-js: events go to PostHog's `/batch/` with `fetch`.

## The platform layer

The UI reaches the API, storage and the realtime services through `bridge`
(`src/platform/bridge.ts`), which runs in the page:

- **Hydra API**: `src/platform/hydra-api.ts`, axios with
  `withCredentials`. `get/post/put/patch/delete` take `needsAuth`,
  `needsSubscription`, `ifModifiedSince` and the like, and errors carry the
  API's `message`.
- **Storage**: LevelDB in the browser (`browser-level` on IndexedDB), with the
  same root keys and sublevels as the desktop database (`src/platform/level.ts`).
- **Session**: an HttpOnly cookie, never a token in page storage
  (`src/platform/session.ts`). Sign-in uses PKCE: Hydra Auth gets
  `return_to=<origin>/auth/callback?state=...` and a `code_challenge`, sends
  back a one-time code, and `POST /auth/web/exchange` sets the cookie.
- **Services**: the realtime socket, chat unread state, official messages,
  friends snapshot, leaderboard and system notifications, and the
  game-details fetchers live in `src/platform/main`, with small shims
  (`HydraApi`, `WindowManager`, `logger`, `@main/level`).
- **Events**: `src/platform/ipc.ts` carries the services' events to the UI on
  named channels (`on-chat-message`, `on-friend-presence`, ...). The theme
  editor's tab receives them through a `BroadcastChannel`.
- **Windows**: the friends and chat windows are panels docked in the page
  (`src/components/social-dock`), opened from the header. The theme editor
  and the RetroAchievements form open as popup tabs.
- **Files**: picked files are `blob:` URLs; avatars and banners are cropped on
  a canvas and uploaded with the presigned URL (`src/platform/files.ts`).

## Not available in the browser

These need the desktop app and were removed, not stubbed with fake data:

- Launching games, playtime tracking, the process watcher, "playing now".
- Achievement detection from local files, the achievement overlay and its
  sounds. Achievements shown here come from Hydra Cloud only.
- The downloader: torrents, HTTP and hoster downloads, debrid, progress,
  pause/resume, seeding, extraction, installers, disk space. Download sources
  too: the desktop app indexes them locally.
- Cloud saves (v2 and legacy), emulation saves and memory cards.
- Emulators, RetroArch, RPCS3, recompilations, PS4 packages, ROM scanning.
- Epic (Legendary) and the local Steam integration (library import,
  shortcuts, Steam playtime sync). Steam store pages come from the API's
  catalogue copy, in English.
- Adding and editing custom games, and their collections. The custom games of a
  Hydra Cloud account are in the library, and can be favorited, hidden and
  removed.
- Artwork picking (SteamGridDB), executable and Wine/Proton options, desktop
  shortcuts, the Decky plugin.
- Screenshot capture, hotkeys and the local screenshots folder. Published
  screenshots are still shown.
- Auto-update, start with the system, tray, window controls, Big Picture.
- Anything that calls a third-party host without CORS: Steam250 ("Surprise
  me"), debrid APIs, hoster resolution.
- System notifications work only while a Hydra tab is open and the user
  allowed them (Settings > Notifications).

## API and auth support

In production since 2026-11-28 (hydra-api#1139, release `v2026.11.28.3`;
hydra-web#96):

- `WEB_APP_ORIGINS` (API, `config/deploy.yml`) and `VITE_WEB_APP_ORIGINS`
  (Hydra Auth, hydra-web's `deploy.yml`) list the web app origins:
  `https://app.hydralauncher.gg` and the dev server, `http://localhost:5180`,
  in production; `https://staging.hydralauncher.gg` and the dev server on
  staging.
- For those origins the session cookie works on every user and optional
  route. `@DenyWebSession()` keeps code minting, email/password changes and
  `/partners/*` bearer-only; `@AllowWebAppSession()` opens `GET /profile/me`.
- The realtime server accepts the token as WebSocket subprotocols
  `hydra.realtime.v1, bearer.<jwt>` and answers `hydra.realtime.v1`.

The cookie is `SameSite=Strict` and host-only, so the app must be served
same-site with the API (for example `app.hydralauncher.gg` with
`api.hydralauncher.gg`) or behind a same-origin proxy, like the dev server.
Behind a proxy every call is same-origin, and browsers send no `Origin` on
same-origin GETs, so the dev proxy adds it: the API reads the cookie only with
an allowed `Origin`.
