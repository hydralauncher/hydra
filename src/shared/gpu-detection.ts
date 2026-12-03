import type { SystemGpu } from "@types";
import { cleanGpuRendererName } from "./gpu-tiers.js";

export const GPU_VENDOR_NAMES: Record<number, string> = {
  0x10de: "NVIDIA",
  0x1002: "AMD",
  0x8086: "Intel",
  0x106b: "Apple",
};

/** Software renderers, not real GPUs */
export const isUsefulGpuName = (name: string | null | undefined): boolean =>
  Boolean(name) &&
  !/basic render|basic display|llvmpipe|swiftshader|software/i.test(name!);

/** A GPU as Chromium reports it (`app.getGPUInfo().gpuDevice`) */
export interface PciGpuDevice {
  vendorId?: number;
  deviceId?: number;
  deviceString?: string;
  active?: boolean;
}

export interface NvidiaSmiGpu {
  name: string;
  vramGb: number | null;
  deviceId: number | null;
}

/** A card from /sys/class/drm with the VRAM its driver reports */
export interface SysfsGpu {
  vendorId: number;
  deviceId: number;
  vramGb: number;
}

/**
 * nvidia-smi's `pci.device_id` packs both ids, device first: "0x1C0310DE" is
 * device 0x1C03 from vendor 0x10DE.
 */
export const parseNvidiaPciDeviceId = (value: string): number | null => {
  const packed = Number.parseInt(value.trim(), 16);
  if (!Number.isFinite(packed) || packed <= 0) return null;
  return (packed >>> 16) & 0xffff;
};

const takeFirst = <T>(
  items: T[],
  used: Set<number>,
  match: (item: T) => boolean
) => {
  const index = items.findIndex((item, i) => !used.has(i) && match(item));
  if (index < 0) return null;
  used.add(index);
  return items[index];
};

/**
 * Builds the GPU list on Linux. Each card Chromium sees is matched to its own
 * nvidia-smi and sysfs entry by PCI id, so an integrated and a dedicated card
 * from the same vendor never share VRAM, and two NVIDIA cards stay two cards.
 */
export const mergeLinuxGpus = ({
  devices,
  glRenderer,
  nvidiaSmi,
  sysfs,
}: {
  devices: PciGpuDevice[];
  glRenderer: string | null;
  nvidiaSmi: NvidiaSmiGpu[];
  sysfs: SysfsGpu[];
}): SystemGpu[] => {
  const usedNvidia = new Set<number>();
  const usedSysfs = new Set<number>();
  const gpus: SystemGpu[] = [];

  for (const device of devices) {
    const { vendorId, deviceId } = device;
    if (!vendorId || !deviceId) continue;

    const nvidia =
      vendorId === 0x10de
        ? takeFirst(nvidiaSmi, usedNvidia, (gpu) => gpu.deviceId === deviceId)
        : null;
    const drm = takeFirst(
      sysfs,
      usedSysfs,
      (gpu) => gpu.vendorId === vendorId && gpu.deviceId === deviceId
    );

    // Linux often leaves deviceString empty; the GL renderer names the
    // active card only
    const rendererName =
      device.active && isUsefulGpuName(glRenderer) ? glRenderer : null;
    const name =
      nvidia?.name ??
      (isUsefulGpuName(device.deviceString) ? device.deviceString : null) ??
      rendererName;
    if (!name) continue;

    gpus.push({
      name: cleanGpuRendererName(name),
      vendor: GPU_VENDOR_NAMES[vendorId] ?? null,
      vramGb: nvidia?.vramGb ?? drm?.vramGb ?? null,
    });
  }

  // NVIDIA cards Chromium did not list (e.g. a dGPU it is not using)
  nvidiaSmi.forEach((gpu, index) => {
    if (usedNvidia.has(index)) return;
    gpus.push({ name: gpu.name, vendor: "NVIDIA", vramGb: gpu.vramGb });
  });

  if (gpus.length === 0 && isUsefulGpuName(glRenderer)) {
    const active = devices.find((device) => device.active);
    gpus.push({
      name: cleanGpuRendererName(glRenderer!),
      vendor: GPU_VENDOR_NAMES[active?.vendorId ?? -1] ?? null,
      vramGb: null,
    });
  }

  return gpus;
};
