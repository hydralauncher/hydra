import { execFile } from "node:child_process";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

import { app } from "electron";
import WinReg from "winreg";

import type { SystemGpu, SystemSpecs } from "@types";
import {
  cleanGpuRendererName,
  GPU_VENDOR_NAMES as VENDORS,
  isUsefulGpuName,
  mergeLinuxGpus,
  parseNvidiaPciDeviceId,
  type NvidiaSmiGpu,
  type PciGpuDevice,
  type SysfsGpu,
} from "@shared";
import { logger } from "./logger";

const execFileAsync = promisify(execFile);

const BYTES_IN_GB = 1024 ** 3;
const BYTES_IN_MB = 1024 ** 2;
/** nvidia-smi can hang on broken drivers; never let it hold detection up */
const NVIDIA_SMI_TIMEOUT_MS = 3_000;
/** Microsoft Basic Render Driver, a software adapter */
const MICROSOFT_VENDOR_ID = 0x1414;

interface ElectronGpuInfo {
  gpuDevice?: PciGpuDevice[];
  auxAttributes?: { glRenderer?: string };
}

const roundGb = (bytes: number) => Math.round((bytes / BYTES_IN_GB) * 10) / 10;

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
  if (!renderer || !isUsefulGpuName(renderer)) return [];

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
    (device) =>
      device.vendorId &&
      device.deviceId &&
      device.vendorId !== MICROSOFT_VENDOR_ID
  );
  if (presentDevices.length === 0) return [];

  const displayClass = new WinReg({
    hive: WinReg.HKLM,
    key: String.raw`\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}`,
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
      if (!name || !isUsefulGpuName(name)) return null;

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
    if (!name || !isUsefulGpuName(name)) return [];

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

const getNvidiaSmiGpus = async (): Promise<NvidiaSmiGpu[]> => {
  try {
    const { stdout } = await execFileAsync(
      "nvidia-smi",
      [
        "--query-gpu=name,memory.total,pci.device_id",
        "--format=csv,noheader,nounits",
      ],
      { timeout: NVIDIA_SMI_TIMEOUT_MS }
    );

    return stdout
      .split("\n")
      .map((line) => line.split(",").map((part) => part.trim()))
      .filter(([name]) => Boolean(name))
      .map(([name, memoryMb, pciDeviceId]) => ({
        name,
        vramGb:
          Number(memoryMb) > 0 ? roundGb(Number(memoryMb) * BYTES_IN_MB) : null,
        deviceId: pciDeviceId ? parseNvidiaPciDeviceId(pciDeviceId) : null,
      }));
  } catch {
    return [];
  }
};

const readSysfsHex = async (file: string) =>
  Number.parseInt((await fs.readFile(file, "utf8").catch(() => "")).trim(), 16);

/** AMD (and some Intel) drivers expose VRAM in sysfs */
const getLinuxSysfsGpus = async (): Promise<SysfsGpu[]> => {
  const drm = "/sys/class/drm";
  const cards = await fs.readdir(drm).catch(() => [] as string[]);

  const results = await Promise.all(
    cards
      .filter((card) => /^card\d+$/.test(card))
      .map(async (card): Promise<SysfsGpu | null> => {
        const device = path.join(drm, card, "device");
        const [vendorId, deviceId, vram] = await Promise.all([
          readSysfsHex(path.join(device, "vendor")),
          readSysfsHex(path.join(device, "device")),
          fs
            .readFile(path.join(device, "mem_info_vram_total"), "utf8")
            .catch(() => ""),
        ]);

        const bytes = Number(vram.trim());
        if (!bytes || !vendorId || !deviceId) return null;

        return { vendorId, deviceId, vramGb: roundGb(bytes) };
      })
  );

  return results.filter((result): result is SysfsGpu => result !== null);
};

const getLinuxGpus = async (): Promise<SystemGpu[]> => {
  const [info, nvidiaSmi, sysfs] = await Promise.all([
    getElectronGpuInfo(),
    getNvidiaSmiGpus(),
    getLinuxSysfsGpus(),
  ]);

  return mergeLinuxGpus({
    devices: info?.gpuDevice ?? [],
    glRenderer: info?.auxAttributes?.glRenderer ?? null,
    nvidiaSmi,
    sysfs,
  });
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
