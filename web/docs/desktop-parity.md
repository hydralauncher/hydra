# Desktop app changes in the web app

The desktop app interface details the web app follows. Paths starting with `crates/`
are the desktop app's, from the repository root. A shared UI change lands in both apps in
the same pull request, so new desktop app changes are not
added here.

## Not in the web app yet

Two desktop app changes below are not in the web app yet. Port them before changing
either feature in the desktop app:

- The sidebar favorite glide (section 3).
- The feedback modal ("Desktop-only feature over the API"). The web header
  leaves out the desktop app's title-bar button on purpose (`web-shell.md`), and nothing
  else opens the modal yet.

## 1. Title bar brand area

The web header differs from the desktop app's title bar on purpose (no back/forward
arrows, no window controls, a sidebar toggle instead): see
[web-shell.md](web-shell.md). From the desktop app it keeps:

- No "Hydra" / "Hydra Cloud" wordmark and no version badge.
- The Hydra logo (`crates/hydra-gpui/assets/icons/hydra-logo.svg`, 55x49
  viewBox) is 24px wide, white.
- Hydra Cloud subscribers get an animated mark (`crates/hydra-gpui/src/cloud_mark.rs`):
  base fill #018a85 plus five drifting radial blobs (55x49 logo units):

  | Color   | Center  | Radius | Alpha |
  | ------- | ------- | ------ | ----- |
  | #00605e | (10,42) | 22     | 1     |
  | #00736b | (50,44) | 18     | 1     |
  | #1cecdd | (42,10) | 20     | 1     |
  | #67fcf7 | (18,18) | 14     | .95   |
  | #e5fffe | (30,26) | 9      | .9    |

  Each blob moves by `x = ax*sin(2*pi*fx*t + phi)`, `y = ay*sin(2*pi*fy*t + 1.3*phi)`,
  amplitudes 9-18 units, 0.07-0.15 Hz. Glow `drop-shadow(0 0 2.88px rgba(28,236,221,.35))`.
  Stops while the window is hidden and under reduced motion.

## 2. One menu surface for every list menu

Selects, dropdowns, context menus, profile filters, sidebar filter and
profile menus, library filter/sort/view menus (`crates/hydra-gpui/src/components/menu_surface.rs`).
The title-bar search dropdown keeps its own look.

- Box: radius 10, 4px padding, `rgba(18,18,20,.86)` + `backdrop-filter: blur(10px)`,
  1px white .10 border, shadow `0 8px 24px rgba(0,0,0,.45)`. Width 200-360px,
  scroll past 360px height, 6px from the trigger, 10px inside the window.
- Rows: 32px, 10px side padding, radius 6, 16px icon slot, 10px gap, 13px text,
  #d0d1d7 at rest, icons #8e919b, counts 12px #8e919b. Highlight: white .07,
  no transition, text and icon #f0f1f7. Submenu chevron 12px.
- Danger rows: #f2667f, highlighted #ff8a9e on `rgba(225,29,72,.16)`.
- Disabled rows opacity .5. Separators 1px white .07, 4px above/below, 10px inset.
  Group headings 12px/16px #8e919b, padding 8px 10px 4px.
- Checked rows: a `check-circle-fill` orb (#f0f1f7) in the icon slot (grows
  from scale .5 over 140ms; icon shrinks out over 100ms). Font weight never changes.
- Motion: open 140ms `cubic-bezier(.2,0,0,1)` from 4px above, scale .98,
  transparent; close 90ms `cubic-bezier(.4,0,1,1)` to scale .98, transparent.

## 3. Sidebar

The web sidebar's layout (fixed width, rail, library sections) is in
[web-shell.md](web-shell.md).

- Favorite glide (`crates/hydra-gpui/src/sidebar_favorite.rs`): the toggled
  row lifts (shadow `0 4px 14px rgba(0,0,0,.55)`, white .1 wash) and glides to
  its new place: 280ms + 0.15ms/px, max 420ms, other rows slide 300ms,
  easing `cubic-bezier(.22,1,.36,1)`. Heart pops at landing (180ms delay,
  350ms, from scale .4, spring `cubic-bezier(.34,1.96,.64,1)`). Skipped for
  more than 3 changes or reduced motion.
- Profile menu: no "Need help?" (Chatwoot) item. On the web the profile
  menu is the header's account menu.

## 4. Game page

- Review form stars are always #f0f1f7 (no red/amber/green by score).
- Hero art prefetch: 120ms hover on a card or sidebar row loads shop details
  and `/games/{shop}/{objectId}/assets` and decodes hero and logo. Max 2 at
  once, kept 20s.
- The trailer pauses while the page is hidden and resumes when it is back.

## 5. Chat

- Message menu gains "Copy" (`chat_window.copy`, `copy-16` icon) after React
  and Reply, before Report. Report is danger red with a line above it.

## 6. Profile image upload

- Size check after cropping (avatar 10 MiB, banner 20 MiB), modal stays open
  on failure, success toast only when saved. New `user_profile.*` keys:
  `image_too_large_avatar`, `image_too_large_banner`,
  `image_dimensions_too_large` (16384px per side), `image_unsupported`,
  `image_network_failure`, `image_server_rejected` ("(error {{status}})"),
  `image_subscription_required` (API codes `active-subscription-required` /
  `higher-tier-required`).

## 7. Help links

- Guide articles open `https://help.hydralauncher.gg/knowledge/article/<id>`
  in a new tab instead of the WorkWonders widget.

## Desktop-only feature over the API

- Feedback modal: title-bar bug button (24x24, signed-in only), 560px modal,
  three steps (kind, details, sent). `POST /feedback` with
  `{kind, title, descriptionHtml, hydraVersion, route, systemInfo {os, osVersion, arch, ...}}`.
  429 shows `feedback.rate_limited`, other failures `feedback.failed`.
- The details step takes up to 5 screenshots and videos (PNG, JPEG, WebP,
  GIF up to 10 MB; MP4, WebM, MOV up to 100 MB), picked, dropped or pasted,
  shown as 72px tiles. They go as `attachments: [{contentType, size}]`; each
  file is then PUT to its entry in the answer's `attachmentUploads`, side by
  side, with "Sending… N%" on the button. A failed upload still lands on the
  sent step, with `feedback.attachments_failed`. A browser port needs CORS on
  the feedback bucket for those PUTs.

## Removed in the desktop app (and here)

- Chatwoot support chat, the remote `external-resources/bundle.js`.
- WorkWonders changelog, mini, knowledge and feedback widgets, and the
  clickable version badge.
- Legacy cloud saves (Ludusavi backups).
- The sidebar update card.
