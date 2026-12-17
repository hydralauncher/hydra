# Web profile proofs of concept (CEF and WebView)

The profile page of `web/` (the React port of the desktop app) drawn by two
renderers, to compare them on Windows, Linux and macOS. Both load the same
page from the same local server; only the renderer differs.

| Branch                | Crate                   | Renderer                                     |
| --------------------- | ----------------------- | -------------------------------------------- |
| `poc/profile-web`     | `hydra-profile-web`     | none: the page and its server                |
| `poc/profile-webview` | `hydra-profile-webview` | wry: WebView2, WebKitGTK, WKWebView          |
| `poc/profile-cef`     | `hydra-profile-cef`     | cef-rs (CEF 158, Chromium bundled)           |

## How it works

- `web/embed.html` (`yarn build:embed`, output `web/dist-embed`) mounts the
  profile routes only (`/profile/:userId/:tab?/:itemId?`), without the site
  header, sidebar, footer or tab bar. The hero fills the page as in the GPUI
  profile (`web/src/embed/embed.scss`).
- `hydra-profile-web` serves that folder on `127.0.0.1` and forwards
  `/api/*` to the Hydra API (`MAIN_VITE_API_URL`, from `.env`) with a bearer
  token. It reads Hydra's session from a copy of the app's database and renews
  the access token in memory with `POST /auth/refresh`, so a running Hydra
  keeps its session and its database is never written.
- The page tells the host it is ready, and asks it to open pages outside the
  profile, with a JSON message: `window.ipc.postMessage` under wry, a
  `[hydra-host]` console line under CEF.

## Run

```sh
cd web && yarn && yarn build:embed && cd ..
cargo run -p hydra-profile-webview -- --user me --lang pt-BR
cargo run -p hydra-profile-cef -- --user me/reviews
```

- `--user` takes a user id or `me`, optionally with a tab (`me/missions`).
  Signed out (no Hydra session on this machine), use a public profile's id.
- `HYDRA_ACCESS_TOKEN` uses that token instead of Hydra's session.
- `HYDRA_PROFILE_DIST` points at another build of the page.
- Both print the time until the window and until the profile is ready.

### WebView

- Windows: WebView2 Runtime (installed with Windows 11).
- Linux: `libwebkit2gtk-4.1-dev` and `libgtk-3-dev`.
- macOS: nothing to install.
- wry 0.57 and tao 0.37 are the newest that share gtk 0.18 with
  `tray-icon` (hydra-gpui), so the workspace still resolves.

### CEF

- cef-dll-sys downloads the CEF build at compile time (about 400 MB
  unpacked) and copies the runtime next to the executable. It needs CMake and
  Ninja on `PATH` (`pip install cmake ninja` works).
- Windows: the executable embeds a manifest that declares Windows 10;
  without it the GPU process stops on start.
- macOS: CEF only runs from an app bundle with helper apps. Build it with
  cef-rs's bundler, which reads `[package.metadata.cef.bundle]`:

  ```sh
  cargo install cef --features build-util --bin bundle-cef-app
  bundle-cef-app hydra-profile-cef -o target/bundle
  open target/bundle/hydra-profile-cef.app
  ```

  Not built on a Mac yet.

## First numbers (Windows 11, debug hosts, `/profile/me`, 3 runs)

|                         | WebView2 (Edge 158) | CEF 158             |
| ----------------------- | ------------------- | ------------------- |
| Window shown            | ~200 ms             | ~260 ms             |
| Profile ready           | ~1.0 s              | ~2.4 s              |
| Processes               | 9                   | 8                   |
| Private memory, total   | ~520 MB             | ~620–680 MB         |
| Shipped runtime         | 0 (system)          | ~415 MB             |
| Web bundle              | 12 MB               | 12 MB               |
