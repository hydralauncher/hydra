import { execFile } from "node:child_process";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

import { app } from "electron";
import WinReg from "winreg";

import type { SystemGpu, SystemSpecs } from "@types";
import { cleanGpuRendererName } from "@shared";
import { logger } from "./logger";

const execFileAsync = promisify(execFile);

const BYTES_IN_GB = 1024 ** 3;

const VENDORS: Record<number, string> = {
  0x10de: "NVIDIA",
  0x1002: "AMD",
  0x8086: "Intel",
  0x106b: "Apple",
};

interface ElectronGpuDevice {
  vendorId?: number;
  deviceId?: number;
  deviceString?: string;
  active?: boolean;
}

interface ElectronGpuInfo {
  gpuDevice?: ElectronGpuDevice[];
  auxAttributes?: { glRenderer?: string };
}

const roundGb = (bytes: number) => Math.round((bytes / BYTES_IN_GB) * 10) / 10;

const isUsefulGpuName = (name: string | undefined): name is string =>
  Boolean(name) &&
  !/basic render|basic display|llvmpipe|swiftshader|software/i.test(name!);

const getElectronGpuInfo = async () =>
  (await app
    .getGPUInfo("complete")
    .catch(() => null)) as ElectronGpuInfo | null;

const getElectronGpus = async (): Promise<SystemGpu[]> => {
  const info = await getElectronGpuInfo();
  if (!info) return [];

  const fromDevices = (info.gpuDevice ?? [])
    .filter((device) => isUsefulGpuName(device.deviceString))
    .map((device) => ({
      name: cleanGpuRendererName(device.deviceString!),
      vendor: VENDORS[device.vendorId ?? -1] ?? null,
      vramGb: null,
    }));

  if (fromDevices.length > 0) return fromDevices;

  // Linux and macOS often only report the GL renderer string
  const renderer = info.auxAttributes?.glRenderer;
  if (!isUsefulGpuName(renderer)) return [];

  const active = info.gpuDevice?.find((device) => device.active);
  return [
    {
      name: cleanGpuRendererName(renderer),
      vendor: VENDORS[active?.vendorId ?? -1] ?? null,
      vramGb: null,
    },
  ];
};

const getRegistryValues = (key: WinReg.Registry) =>
  new Promise<WinReg.RegistryItem[]>((resolve) => {
    key.values((err, items) => resolve(err ? [] : items));
  });

const getRegistrySubkeys = (key: WinReg.Registry) =>
  new Promise<WinReg.Registry[]>((resolve) => {
    key.keys((err, keys) => resolve(err ? [] : keys));
  });

const toHex4 = (value: number) => value.toString(16).padStart(4, "0");

interface RegistryAdapter {
  name: string;
  matchingDeviceId: string;
  vramGb: number | null;
}

/**
 * Display adapters with their real VRAM. WMI's AdapterRAM caps at 4 GB, the
 * driver's qwMemorySize does not. The registry also keeps entries for cards
 * that were removed, so only adapters Chromium sees right now are used.
 */
const getWindowsGpus = async (): Promise<SystemGpu[]> => {
  const info = await getElectronGpuInfo();
  const presentDevices = (info?.gpuDevice ?? []).filter(
    (device) => device.vendorId && device.deviceId && device.vendorId !== 0x1414
  );
  if (presentDevices.length === 0) return [];

  const displayClass = new WinReg({
    hive: WinReg.HKLM,
    key: "\\SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}",
  });

  const adapters = (await getRegistrySubkeys(displayClass)).filter((key) =>
    /\\\d{4}$/.test(key.key)
  );

  const registryAdapters = await Promise.all(
    adapters.map(async (adapter): Promise<RegistryAdapter | null> => {
      const values = await getRegistryValues(adapter);
      const byName = (name: string) =>
        values.find((item) => item.name === name)?.value;

      const name = byName("DriverDesc");
      if (!isUsefulGpuName(name)) return null;

      const memory =
        byName("HardwareInformation.qwMemorySize") ??
        byName("HardwareInformation.MemorySize");
      const bytes =
        memory && /^0x[0-9a-f]+$/i.test(memory) ? Number(memory) : 0;

      return {
        name,
        matchingDeviceId: (byName("MatchingDeviceId") ?? "").toLowerCase(),
        vramGb: bytes > 0 ? roundGb(bytes) : null,
      };
    })
  );

  return presentDevices.flatMap((device): SystemGpu[] => {
    const id = `ven_${toHex4(device.vendorId!)}&dev_${toHex4(device.deviceId!)}`;
    const matches = registryAdapters.filter((adapter) =>
      adapter?.matchingDeviceId.includes(id)
    ) as RegistryAdapter[];

    const name = matches[0]?.name ?? device.deviceString;
    if (!isUsefulGpuName(name)) return [];

    const vram = matches
      .map((adapter) => adapter.vramGb)
      .find((size) => size !== null);

    return [
      {
        name: cleanGpuRendererName(name),
        vendor: VENDORS[device.vendorId!] ?? null,
        vramGb: vram ?? null,
      },
    ];
  });
};

const getNvidiaSmiGpus = async (): Promise<SystemGpu[]> => {
  try {
    const { stdout } = await execFileAsync(
      "nvidia-smi",
      ["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"],
      { timeout: 3000 }
    );

    return stdout
      .split("\n")
      .map((line) => line.split(",").map((part) => part.trim()))
      .filter(([name]) => Boolean(name))
      .map(([name, memoryMb]) => ({
        name,
        vendor: "NVIDIA",
        vramGb:
          Number(memoryMb) > 0 ? roundGb(Number(memoryMb) * 1024 ** 2) : null,
      }));
  } catch {
    return [];
  }
};

interface SysfsVram {
  vendor: string | null;
  vramGb: number;
}

/** AMD (and some Intel) drivers expose VRAM in sysfs */
const getLinuxSysfsVram = async (): Promise<SysfsVram[]> => {
  const drm = "/sys/class/drm";
  const cards = await fs.readdir(drm).catch(() => [] as string[]);

  const results = await Promise.all(
    cards
      .filter((card) => /^card\d+$/.test(card))
      .map(async (card): Promise<SysfsVram | null> => {
        const device = path.join(drm, card, "device");
        const [vendorId, vram] = await Promise.all([
          fs.readFile(path.join(device, "vendor"), "utf8").catch(() => ""),
          fs
            .readFile(path.join(device, "mem_info_vram_total"), "utf8")
            .catch(() => ""),
        ]);

        const bytes = Number(vram.trim());
        if (!bytes) return null;

        return {
          vendor: VENDORS[Number(vendorId.trim())] ?? null,
          vramGb: roundGb(bytes),
        };
      })
  );

  return results.filter((result): result is SysfsVram => result !== null);
};

const getLinuxGpus = async (): Promise<SystemGpu[]> => {
  const [electronGpus, nvidiaGpus, sysfsVram] = await Promise.all([
    getElectronGpus(),
    getNvidiaSmiGpus(),
    getLinuxSysfsVram(),
  ]);

  const gpus = electronGpus.map((gpu) => {
    const sysfs = sysfsVram.find((entry) => entry.vendor === gpu.vendor);
    return sysfs ? { ...gpu, vramGb: sysfs.vramGb } : gpu;
  });

  // nvidia-smi knows the exact model and VRAM, prefer it over the GL string
  for (const nvidia of nvidiaGpus) {
    const index = gpus.findIndex((gpu) => gpu.vendor === "NVIDIA");
    if (index >= 0) gpus[index] = nvidia;
    else gpus.push(nvidia);
  }

  return gpus;
};

const getGpus = async (): Promise<SystemGpu[]> => {
  if (process.platform === "win32") {
    const gpus = await getWindowsGpus().catch((err) => {
      logger.error("Could not read GPUs from the registry", err);
      return [] as SystemGpu[];
    });
    if (gpus.length > 0) return gpus;
    return getElectronGpus();
  }

  if (process.platform === "linux") return getLinuxGpus();

  return getElectronGpus();
};

let cachedSpecs: Promise<SystemSpecs> | null = null;

const detectSystemSpecs = async (): Promise<SystemSpecs> => {
  const cpus = os.cpus();
  const gpus = await getGpus().catch((err) => {
    logger.error("Could not detect GPUs", err);
    return [] as SystemGpu[];
  });

  return {
    platform: process.platform,
    arch: os.arch(),
    totalMemoryGb: roundGb(os.totalmem()),
    cpuModel: cpus[0]?.model.trim() || null,
    cpuCores: cpus.length,
    gpus,
  };
};

/** Hardware does not change while the app is open, so detect it once */
export const getSystemSpecs = (): Promise<SystemSpecs> => {
  if (!cachedSpecs) {
    cachedSpecs = detectSystemSpecs().catch((err) => {
      cachedSpecs = null;
      throw err;
    });
  }

  return cachedSpecs;
};
