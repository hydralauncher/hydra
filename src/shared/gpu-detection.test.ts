import assert from "node:assert/strict";
import { describe, it } from "node:test";

import { mergeLinuxGpus, parseNvidiaPciDeviceId } from "./gpu-detection.js";

const AMD = 0x1002;
const NVIDIA = 0x10de;
const INTEL = 0x8086;

describe("parseNvidiaPciDeviceId", () => {
  it("takes the device id from the packed value", () => {
    assert.equal(parseNvidiaPciDeviceId("0x1C0310DE"), 0x1c03);
    assert.equal(parseNvidiaPciDeviceId(" 0x25A010DE "), 0x25a0);
  });

  it("returns null for anything else", () => {
    assert.equal(parseNvidiaPciDeviceId("[N/A]"), null);
    assert.equal(parseNvidiaPciDeviceId(""), null);
  });
});

describe("mergeLinuxGpus", () => {
  it("gives each AMD card its own VRAM", () => {
    const gpus = mergeLinuxGpus({
      devices: [
        { vendorId: AMD, deviceId: 0x15bf, active: false },
        { vendorId: AMD, deviceId: 0x73df, active: true },
      ],
      glRenderer: "AMD Radeon RX 6700 XT (radeonsi, navi22, LLVM 15.0.7)",
      nvidiaSmi: [],
      // The iGPU's small carve-out comes first, as card0
      sysfs: [
        { vendorId: AMD, deviceId: 0x15bf, vramGb: 0.5 },
        { vendorId: AMD, deviceId: 0x73df, vramGb: 12 },
      ],
    });

    assert.deepEqual(gpus, [
      { name: "AMD Radeon RX 6700 XT", vendor: "AMD", vramGb: 12 },
    ]);
  });

  it("keeps two NVIDIA cards as two cards", () => {
    const gpus = mergeLinuxGpus({
      devices: [
        { vendorId: NVIDIA, deviceId: 0x2484 },
        { vendorId: NVIDIA, deviceId: 0x1c03 },
      ],
      glRenderer: null,
      nvidiaSmi: [
        { name: "NVIDIA GeForce GTX 1060 6GB", vramGb: 6, deviceId: 0x1c03 },
        { name: "NVIDIA GeForce RTX 3070", vramGb: 8, deviceId: 0x2484 },
      ],
      sysfs: [],
    });

    assert.deepEqual(
      gpus.map((gpu) => [gpu.name, gpu.vramGb]),
      [
        ["NVIDIA GeForce RTX 3070", 8],
        ["NVIDIA GeForce GTX 1060 6GB", 6],
      ]
    );
  });

  it("names an unnamed Intel iGPU from the GL renderer and adds an idle NVIDIA dGPU", () => {
    const gpus = mergeLinuxGpus({
      devices: [{ vendorId: INTEL, deviceId: 0x9a49, active: true }],
      glRenderer: "Mesa Intel(R) Xe Graphics (TGL GT2)",
      nvidiaSmi: [
        {
          name: "NVIDIA GeForce RTX 3050 Laptop GPU",
          vramGb: 4,
          deviceId: 0x25a2,
        },
      ],
      sysfs: [],
    });

    assert.deepEqual(
      gpus.map((gpu) => gpu.name),
      ["Intel(R) Xe Graphics", "NVIDIA GeForce RTX 3050 Laptop GPU"]
    );
  });

  it("falls back to the GL renderer when Chromium lists no device ids", () => {
    const gpus = mergeLinuxGpus({
      devices: [],
      glRenderer: "AMD Custom GPU 0405 (radeonsi, vangogh, LLVM 15.0.7)",
      nvidiaSmi: [],
      sysfs: [],
    });
    assert.deepEqual(gpus, [
      { name: "AMD Custom GPU 0405", vendor: null, vramGb: null },
    ]);
  });

  it("ignores software renderers", () => {
    const gpus = mergeLinuxGpus({
      devices: [],
      glRenderer: "llvmpipe (LLVM 15.0.7, 256 bits)",
      nvidiaSmi: [],
      sysfs: [],
    });
    assert.deepEqual(gpus, []);
  });
});
