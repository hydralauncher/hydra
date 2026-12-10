const fs = require("node:fs");
const path = require("node:path");
const cp = require("node:child_process");
const os = require("node:os");

const root = path.resolve(__dirname, "..");
const source = path.join(root, "native", "torrent-bridge");
const manifest = require(path.join(source, "vcpkg.json"));
const baseline = manifest["builtin-baseline"];
const NOTICES = "THIRD_PARTY_NOTICES.txt";
const run = (command, args, options = {}) => {
  const result = cp.spawnSync(command, args, {
    cwd: root,
    stdio: "inherit",
    windowsHide: true,
    ...options,
  });
  if (result.error) throw result.error;
  if (result.status !== 0)
    throw new Error(`${command} failed (${result.status})`);
};

function resolveCmakeTools(vcpkgExecutable) {
  // vcpkg fetch prints the executable path after any download progress. Use
  // its tool bundle so CMake and CTest need not be installed on PATH.
  console.log("Resolving CMake through vcpkg...");
  const result = cp.spawnSync(vcpkgExecutable, ["fetch", "cmake"], {
    cwd: path.dirname(vcpkgExecutable),
    encoding: "utf8",
    stdio: ["ignore", "pipe", "inherit"],
    windowsHide: true,
  });
  if (result.error || result.status !== 0) {
    const reason =
      result.error?.message || result.stdout?.trim() || `exit ${result.status}`;
    throw new Error(`Unable to obtain CMake through vcpkg: ${reason}`);
  }
  const cmake = result.stdout.trim().split(/\r?\n/).at(-1);
  const ctest = path.join(
    path.dirname(cmake || ""),
    process.platform === "win32" ? "ctest.exe" : "ctest"
  );
  if (
    !cmake ||
    !path.isAbsolute(cmake) ||
    !fs.existsSync(cmake) ||
    !fs.existsSync(ctest)
  ) {
    throw new Error(
      `vcpkg returned an incomplete CMake/CTest bundle: ${result.stdout.trim()}`
    );
  }
  return { cmake, ctest };
}

function resolveGitExecutable() {
  const configured = process.env.HYDRA_GIT_EXECUTABLE;
  const candidates =
    process.platform === "win32"
      ? [
          path.join(
            process.env.ProgramFiles || String.raw`C:\Program Files`,
            "Git",
            "cmd",
            "git.exe"
          ),
        ]
      : ["/usr/bin/git", "/usr/local/bin/git", "/opt/homebrew/bin/git"];
  const executable = (configured ? [configured] : candidates).find(
    (candidate) => path.isAbsolute(candidate) && fs.existsSync(candidate)
  );
  if (!executable) {
    throw new Error(
      "Git was not found in a standard installation directory. Set HYDRA_GIT_EXECUTABLE to its absolute executable path."
    );
  }
  return executable;
}

function ensureVcpkg(cache) {
  const git = resolveGitExecutable();
  const vcpkg = path.join(cache, `v-${baseline.slice(0, 8)}`);
  if (!fs.existsSync(path.join(vcpkg, ".git"))) {
    fs.mkdirSync(vcpkg, { recursive: true });
    run(git, ["init", vcpkg]);
  }
  const current = cp.spawnSync(git, ["-C", vcpkg, "rev-parse", "HEAD"], {
    encoding: "utf8",
    windowsHide: true,
  });
  if (current.status !== 0 || current.stdout.trim() !== baseline) {
    run(git, [
      "-C",
      vcpkg,
      "fetch",
      "--depth=1",
      "https://github.com/microsoft/vcpkg.git",
      baseline,
    ]);
    run(git, ["-C", vcpkg, "checkout", "--detach", baseline]);
  }
  const executable = path.join(
    vcpkg,
    process.platform === "win32" ? "vcpkg.exe" : "vcpkg"
  );
  if (!fs.existsSync(executable)) {
    if (process.platform === "win32") {
      const cmd = path.join(
        process.env.SystemRoot || String.raw`C:\Windows`,
        "System32",
        "cmd.exe"
      );
      run(cmd, ["/d", "/c", "bootstrap-vcpkg.bat", "-disableMetrics"], {
        cwd: vcpkg,
      });
    } else {
      run(path.join(vcpkg, "bootstrap-vcpkg.sh"), ["-disableMetrics"]);
    }
  }
  return { vcpkg, executable };
}

function discoverVisualStudioGenerator() {
  const vswhere = path.join(
    process.env["ProgramFiles(x86)"] || String.raw`C:\Program Files (x86)`,
    "Microsoft Visual Studio",
    "Installer",
    "vswhere.exe"
  );
  const discovery = cp.spawnSync(
    vswhere,
    [
      "-latest",
      "-products",
      "*",
      "-requires",
      "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
      "-format",
      "json",
    ],
    { encoding: "utf8", windowsHide: true }
  );
  if (discovery.error || discovery.status !== 0) {
    throw new Error(
      "Install Visual Studio C++ Build Tools with the Desktop development with C++ workload."
    );
  }
  const installation = JSON.parse(discovery.stdout)[0];
  if (!installation?.catalog?.productLineVersion) {
    throw new Error(
      "No Visual Studio C++ toolchain found. Install the Desktop development with C++ workload."
    );
  }
  return `Visual Studio ${installation.installationVersion.split(".")[0]} ${installation.catalog.productLineVersion}`;
}

function getGeneratorArgs(arch) {
  if (process.platform !== "win32") return [];
  const generator =
    process.env.CMAKE_GENERATOR || discoverVisualStudioGenerator();
  const args = ["-G", generator];
  if (generator.startsWith("Visual Studio ")) {
    args.push("-A", arch === "arm64" ? "ARM64" : "x64");
  }
  return args;
}

function copyRuntimeLibraries(stage, output) {
  for (const dir of ["bin", "lib"]) {
    const location = path.join(stage, dir);
    if (!fs.existsSync(location)) continue;
    for (const name of fs.readdirSync(location)) {
      if (/\.(dll|dylib|so)(\.\d+)*$/.test(name))
        fs.copyFileSync(path.join(location, name), path.join(output, name));
    }
  }
}

// One notice file for every port built into the bridge. Ports with the same
// license text (all of Boost, for one) share a section; vcpkg-* ports are
// build helpers and ship nothing.
function writeDependencyNotices(installed, triplet, file) {
  const share = path.join(installed, triplet, "share");
  const portsByText = new Map();
  for (const name of fs.readdirSync(share).sort()) {
    const copyright = path.join(share, name, "copyright");
    if (name.startsWith("vcpkg-") || !fs.existsSync(copyright)) continue;
    const text = fs
      .readFileSync(copyright, "utf8")
      .replace(/\r\n?/g, "\n")
      .trim();
    portsByText.set(text, [...(portsByText.get(text) ?? []), name]);
  }
  const rule = "=".repeat(72);
  const sections = [...portsByText].map(
    ([text, names]) => `${rule}\n${names.join(", ")}\n${rule}\n\n${text}\n`
  );
  fs.writeFileSync(
    file,
    [`Third-party notices for the libtorrent bridge (${triplet}).\n`]
      .concat(sections)
      .join("\n")
  );
}

// Where the bridge's runtime files go, with the dependency manifest.
function prepareTorrentBridgeOutput() {
  const output = path.join(root, "hydra-native");
  fs.mkdirSync(output, { recursive: true });
  // Older builds wrote one notice file per port.
  fs.rmSync(path.join(output, "licenses"), { recursive: true, force: true });
  fs.copyFileSync(
    path.join(source, "vcpkg.json"),
    path.join(output, "torrent-dependencies.json")
  );
  return output;
}

function getTriplet() {
  if (!["x64", "arm64"].includes(process.arch))
    throw new Error(`Unsupported architecture: ${process.arch}`);
  const platform = {
    win32: "windows-static",
    linux: "linux",
    darwin: "osx",
  }[process.platform];
  if (!platform) throw new Error(`Unsupported platform: ${process.platform}`);
  return `${process.arch}-${platform}`;
}

// Keep the pinned vcpkg checkout intact. An overlay affects only Hydra's
// Linux native build and keeps the patch in the normal prebuilt input hash.
function getOpenSslOverlayArgs(vcpkg, build) {
  if (process.platform !== "linux") return [];
  const overlay = path.join(build, "overlay-ports");
  const port = path.join(overlay, "openssl");
  fs.rmSync(overlay, { recursive: true, force: true });
  fs.mkdirSync(overlay, { recursive: true });
  fs.cpSync(path.join(vcpkg, "ports", "openssl"), port, { recursive: true });
  const patchName = "openssl-permissive-sha1-policy.patch";
  fs.copyFileSync(path.join(source, patchName), path.join(port, patchName));
  const portfile = path.join(port, "portfile.cmake");
  const original = fs.readFileSync(portfile, "utf8");
  const anchor = "    PATCHES\n";
  if (original.split(anchor).length !== 2) {
    throw new Error("The pinned OpenSSL port changed; review the policy patch.");
  }
  fs.writeFileSync(
    portfile,
    original.replace(anchor, `${anchor}        ${patchName}\n`)
  );
  return [`-DVCPKG_OVERLAY_PORTS=${overlay}`];
}

// Builds, tests and stages the bridge. Returns where its files landed.
function compileTorrentBridge() {
  const triplet = getTriplet();
  // The manifest baseline pins libtorrent, Boost, OpenSSL and WebRTC.
  const cache =
    process.env.HYDRA_NATIVE_CACHE ||
    path.join(os.homedir(), ".cache", "hydra");
  const { vcpkg, executable } = ensureVcpkg(cache);
  const { cmake, ctest } = resolveCmakeTools(executable);
  const build = path.join(
    source,
    "build",
    `${triplet}-${baseline.slice(0, 8)}`
  );
  const stage = path.join(build, "stage");
  const installed = path.join(cache, `i-${baseline.slice(0, 8)}`);
  run(cmake, [
    "--fresh",
    "-S",
    source,
    "-B",
    build,
    ...getGeneratorArgs(process.arch),
    ...getOpenSslOverlayArgs(vcpkg, build),
    `-DCMAKE_TOOLCHAIN_FILE=${path.join(vcpkg, "scripts", "buildsystems", "vcpkg.cmake")}`,
    `-DVCPKG_INSTALLED_DIR=${installed}`,
    `-DVCPKG_TARGET_TRIPLET=${triplet}`,
    "-DCMAKE_BUILD_TYPE=Release",
    `-DHYDRA_TORRENT_SANITIZE=${process.env.HYDRA_TORRENT_SANITIZE === "1" ? "ON" : "OFF"}`,
    `-DCMAKE_INSTALL_PREFIX=${stage}`,
  ]);
  run(cmake, ["--build", build, "--config", "Release", "--parallel"]);
  run(ctest, ["--test-dir", build, "-C", "Release", "--output-on-failure"]);
  run(cmake, ["--install", build, "--config", "Release"]);
  return { triplet, stage, installed };
}

function buildTorrentBridge() {
  const { triplet, stage, installed } = compileTorrentBridge();
  const output = prepareTorrentBridgeOutput();
  copyRuntimeLibraries(stage, output);
  writeDependencyNotices(installed, triplet, path.join(output, NOTICES));
  return path.join(stage, "lib");
}

module.exports = {
  root,
  source,
  getTriplet,
  compileTorrentBridge,
  NOTICES,
  copyRuntimeLibraries,
  writeDependencyNotices,
  prepareTorrentBridgeOutput,
  buildTorrentBridge,
};
if (require.main === module) buildTorrentBridge();
