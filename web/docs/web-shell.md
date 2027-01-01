# Web shell

The browser already draws the window and its back and forward buttons, so
the web app does not copy the desktop app's window chrome. It keeps the desktop app's look (tokens in
`src/scss/globals.scss`, the menu surface in `src/scss/menu-surface.scss`)
and behaves like a website. This page lists where it differs from the desktop app on
purpose. The desktop app changes this app follows are in [desktop-parity.md](desktop-parity.md).

## Header (`src/components/app-header`)

- 56px, sticky. Left: the sidebar toggle, then the Hydra mark as a link
  home. No back/forward arrows, no window controls, no feedback button.
- Search in the middle: 36px, at most 520px wide, `type="search"` in a
  `role="search"` region. `/` focuses it from anywhere outside a text field.
- Right, signed in: Friends (online count, a red dot for unread chat; it
  toggles the friends panel), a bell linking to `/notifications` with the
  unread count, and the account menu (profile, notifications, friends and
  chat, settings, get the desktop app, help, sign out). The counts come from
  `use-header-counts.ts`, which used to live in the sidebar's profile button.
- Right, signed out: "Get Hydra for desktop" and Sign in.

## Sidebar (`src/components/sidebar`)

- 240px, no drag-resize. The header toggle collapses it to a 72px icon rail
  (`sidebar-collapsed` in localStorage, `data-sidebar` on `<html>`).
- Under 1100px it is always the rail; the toggle opens the full sidebar over
  the page. Under 720px it is hidden and the bottom tab bar takes over.
- Sections as `NavLink`s: Home, Catalogue, Library, Leaderboards. Settings is
  at the foot.
- "Your library": Favorites and Recently played (cloud playtime), or every
  match while filtering. There is no "playable only" filter: the web has no
  executables. On the rail, favorites stay as icons.
- A dismissible "Hydra for desktop" card (`sidebar-desktop-card-dismissed`).

## Phones (`src/components/bottom-nav`)

Under 720px: the header keeps the mark, a search button (search opens over
the header) and the bell. A 64px tab bar holds Home, Catalogue, Library,
Friends and You (the account menu, which also lists Leaderboards there).
The friends and chat panels fill the space between the header and the tab bar.

On the new profile layout, the library, screenshots and souvenirs tabs have
one 44px row: search or chips, then square filter and sort buttons. A set filter
turns its button white. The menus of the profile tabs (`showcase/tab-menu.tsx`)
open as a sheet from the bottom edge. It is the same Radix menu, styled with
`src/scss/bottom-sheet.scss`.

## Pages

- The document scrolls. There is no inner page scroller; virtualized lists
  use `useWindowVirtualizer`. `use-scroll-restoration.ts` starts new pages at
  the top and restores the position on Back and Forward.
- Navigation is made of real links, so Ctrl-click, middle-click and "Copy
  link" work.
- Every page names the tab with `useDocumentTitle`: "Library · Hydra". The
  unread chat count stays in front: "(3) Library · Hydra".
- Page content stops at `$page-max-width` (1600px) and forms at
  `$form-max-width` (720px). Side rails fold under the main column on narrow
  pages.
- Text in pages can be selected. Controls (`button`, tabs, the shell) can't.
- One keyboard focus ring: 2px `$focus-color` (#e59700, hydra-site's
  `--focus`). Text fields keep their own focused border.
- A small footer under every page: the desktop app, help, terms and privacy.
- Leaderboards: a game's board has no Play button, because the browser
  cannot launch games. On pages narrower than 900px the rail of boards is one
  row of cards above the board that scrolls sideways, and the open board is
  scrolled into view.
- Settings > Account & privacy: Update email, Update password and the
  two-factor button open Hydra Auth in a new tab. The desktop app learns that the page
  is done from its `hydralauncher://update-account` or
  `hydralauncher://two-factor` redirect; a browser tab gets no redirect, so
  there is no toast, and the panel shows the change once `/profile/me` is
  read again (the next page load).
- Settings > Account & privacy: "18+ games" exists only on the web. It shows
  18+ games in the Hydra mobile app and changes nothing here or on desktop.

## Analytics (`src/services/analytics`)

Both apps send the same events. A browser tab differs in these ways:

- The friends and chat panels are not screens, like the desktop app's windows are. Their
  clicks count on the page they are over.
- A touch counts as `mouse`.
- A session ends when no tab was on screen for 30 minutes. A closing page
  leaves its counts in localStorage, and the next session sends them.
- An error's place is in the built file (`assets/index-<hash>.js:20:7350`).
  The build has no source maps.

## Link previews (`worker/index.ts`)

The desktop app has no URLs to share, so this part has no desktop app counterpart.

- Game and profile pages (`/game/*`, `/profile/*`) run a Worker before the
  static assets. It reads `GET /previews/games/:shop/:objectId` or
  `GET /previews/users/:id` from the API and writes the page's title,
  description, canonical URL and Open Graph and Twitter tags into
  `index.html`. Chat apps and search engines don't run JavaScript, so these
  tags must be in the HTML the server sends. Every visitor gets the same
  HTML.
- The preview images are 1200×630 JPEG cards the API renders once per
  version and stores on the CDN: a profile's avatar, name, rounded totals and
  pinned covers, or a game's cover, hero, year, developer, genre and
  HowLongToBeat times. Only data that rarely changes goes on a card, so a
  card is redrawn only when that data changes.
- Private and friends-only profiles, profiles whose name the card font can't
  draw, and every other page use `public/og-default.jpg`.
- Public profiles send `googlebot` and `bingbot` `noindex` (a plain
  `robots` `noindex` also stops Telegram's preview). Unknown games and users
  answer 404 with `X-Robots-Tag: noindex`.
- If the API is slow (over 1.5 s) or down, the page is served with the
  default tags from `index.html`.
