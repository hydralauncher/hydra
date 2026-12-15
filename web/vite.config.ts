import react from "@vitejs/plugin-react";
import { resolve } from "node:path";
import { defineConfig, loadEnv, searchForWorkspaceRoot } from "vite";
import svgr from "vite-plugin-svgr";

export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, process.cwd(), "");
  const isEmbed = mode === "embed";
  const isProduction = mode === "production" || isEmbed;

  // In dev the API is reached through this server (`/api`), so the session
  // cookie is first-party to the app origin. Production calls the API host
  // directly; it must be same-site with the app for the cookie to be sent.
  const devApiTarget = env.HYDRA_DEV_API_TARGET;

  return {
    resolve: {
      alias: {
        "@renderer": resolve("src"),
        "@shared": resolve("shared"),
        "@types": resolve("types"),
        "@locales": resolve("locales"),
        "@main": resolve("src/platform/main"),
      },
    },
    build: {
      target: "es2022",
      sourcemap: !isProduction,
      outDir: isEmbed ? "dist-embed" : "dist",
      rolldownOptions: {
        input: isEmbed ? resolve("embed.html") : resolve("index.html"),
        output: {
          keepNames: !isProduction,
        },
      },
    },
    server: {
      port: 5180,
      strictPort: true,
      // The translations are the desktop app's own files, outside this folder.
      fs: {
        allow: [
          searchForWorkspaceRoot(process.cwd()),
          resolve("../assets/locales"),
        ],
      },
      proxy: devApiTarget
        ? {
            "/api": {
              target: devApiTarget,
              changeOrigin: true,
              secure: false,
              ws: true,
              rewrite: (path) => path.replace(/^\/api/, ""),
              // Through the proxy every call is same-origin, and browsers send
              // no Origin header on same-origin GETs. The API reads the session
              // cookie only with an allowed Origin, so add this server's own.
              // A cross-site request keeps its own Origin and is refused.
              configure: (proxy) => {
                proxy.on("proxyReq", (proxyReq, req) => {
                  if (req.headers.origin || !req.headers.host) return;
                  proxyReq.setHeader("origin", `http://${req.headers.host}`);
                });
              },
            },
          }
        : undefined,
    },
    plugins: [svgr(), react()],
  };
});
