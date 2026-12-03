import assert from "node:assert/strict";
import { describe, it } from "node:test";

import type { SystemSpecs } from "@types";
import {
  cleanGpuRendererName,
  getGpuScore,
  isIntegratedGpu,
} from "./gpu-tiers.js";
import { evaluateCompatibility } from "./hardware-compatibility.js";
import { parseRequirements } from "./requirements-parser.js";

const MODERN_MINIMUM = `<strong>Minimum:</strong><br><ul class="bb_ul"><li>Requires a 64-bit processor and operating system<br></li><li><strong>OS *:</strong> Windows 10 64-bit<br></li><li><strong>Processor:</strong> Intel Core i5-4460 / AMD FX-6300<br></li><li><strong>Memory:</strong> 8 GB RAM<br></li><li><strong>Graphics:</strong> NVIDIA GeForce GTX 960 2GB / AMD Radeon R7 370 2GB<br></li><li><strong>DirectX:</strong> Version 11<br></li><li><strong>Storage:</strong> 50 GB available space</li></ul>`;

const OLD_MINIMUM = `<strong>Minimum:</strong><br>\t\t\t\t\t\t\t\t<ul class="bb_ul"><li><strong>OS:</strong> Windows XP/Vista/7<br></li><li><strong>Processor:</strong> 2.0 GHz<br></li><li><strong>Memory:</strong> 1024 MB RAM<br></li><li><strong>Graphics:</strong> DirectX 9 compatible card with 256 MB<br></li><li><strong>Storage:</strong> 2 GB available space</li></ul>`;

const HEAVY_MINIMUM = `<strong>Minimum:</strong><br><ul class="bb_ul"><li><strong>OS:</strong> Windows 10 64-bit<br></li><li><strong>Memory:</strong> 16 GB RAM<br></li><li><strong>Graphics:</strong> NVIDIA GeForce RTX 2060 Super or AMD Radeon RX 5700 XT (8 GB VRAM)<br></li></ul>`;

const specs = (overrides: Partial<SystemSpecs> = {}): SystemSpecs => ({
  platform: "win32",
  arch: "x64",
  totalMemoryGb: 15.8,
  cpuModel: "Intel Core i5-10400F",
  cpuCores: 12,
  gpus: [{ name: "NVIDIA GeForce GTX 1060 6GB", vendor: "NVIDIA", vramGb: 6 }],
  ...overrides,
});

describe("parseRequirements", () => {
  it("reads RAM, VRAM, GPUs and 64-bit from a modern Steam block", () => {
    const parsed = parseRequirements(MODERN_MINIMUM);

    assert.equal(parsed.ramGb, 8);
    // "GTX 960 2GB" names the model variant, not a separate VRAM requirement
    assert.equal(parsed.vramGb, null);
    assert.equal(parsed.is64BitOnly, true);
    assert.deepEqual(parsed.gpuNames, [
      "NVIDIA GeForce GTX 960 2GB",
      "AMD Radeon R7 370 2GB",
    ]);
  });

  it("converts MB to GB and ignores generic GPU descriptions", () => {
    const parsed = parseRequirements(OLD_MINIMUM);

    assert.equal(parsed.ramGb, 1);
    assert.equal(parsed.vramGb, 0.25);
    assert.equal(parsed.is64BitOnly, false);
    assert.deepEqual(
      parsed.gpuNames.map((name) => getGpuScore(name)),
      [null]
    );
  });

  it("splits alternatives joined by 'or' and drops parentheses", () => {
    const parsed = parseRequirements(HEAVY_MINIMUM);

    assert.equal(parsed.ramGb, 16);
    assert.equal(parsed.vramGb, 8);
    assert.deepEqual(parsed.gpuNames, [
      "NVIDIA GeForce RTX 2060 Super",
      "AMD Radeon RX 5700 XT",
    ]);
  });

  it("does not read 'GTX 960M' as 960 MB of VRAM", () => {
    const parsed = parseRequirements(
      "<li><strong>Graphics:</strong> GeForce GTX 960M</li>"
    );
    assert.equal(parsed.vramGb, null);
  });

  it("reads VRAM only when it is phrased as memory", () => {
    assert.equal(
      parseRequirements(
        "<li><strong>Graphics:</strong> Nvidia GTX 970 / RX 480 / Intel Arc A380 (4GB+ of VRAM)</li>"
      ).vramGb,
      4
    );
    assert.equal(
      parseRequirements(
        "<li><strong>Graphics:</strong> GeForce GTX 1060 6GB or Radeon RX 580 8GB or Arc A380</li>"
      ).vramGb,
      null
    );
    assert.equal(
      parseRequirements("<li><strong>VRAM:</strong> 2 GB</li>").vramGb,
      2
    );
  });

  it("keeps a size-only note that names a GPU variant", () => {
    const parsed = parseRequirements(
      "<li><strong>Graphics:</strong> NVIDIA GeForce GTX 1060 (3GB) / AMD RX 580 (4 GB)</li>"
    );
    assert.deepEqual(parsed.gpuNames, [
      "NVIDIA GeForce GTX 1060 3GB",
      "AMD RX 580 4 GB",
    ]);
    assert.equal(getGpuScore(parsed.gpuNames[0]), getGpuScore("GTX 1060 3GB"));
    assert.ok(getGpuScore("GTX 1060 3GB")! < getGpuScore("GTX 1060")!);
  });

  it("returns empty data for empty HTML", () => {
    assert.deepEqual(parseRequirements(""), {
      ramGb: null,
      vramGb: null,
      gpuNames: [],
      is64BitOnly: false,
    });
  });
});

describe("getGpuScore", () => {
  it("ranks NVIDIA generations in order", () => {
    const order = [
      "GeForce GTX 660",
      "GeForce GTX 960",
      "GeForce GTX 1060",
      "GeForce RTX 2060",
      "GeForce RTX 3070",
      "GeForce RTX 4080",
    ].map((name) => getGpuScore(name)!);

    for (let i = 1; i < order.length; i++) {
      assert.ok(order[i] > order[i - 1], `${i}: ${order}`);
    }
  });

  it("ranks AMD cards against NVIDIA equivalents", () => {
    const rx580 = getGpuScore("AMD Radeon RX 580")!;
    const gtx1060 = getGpuScore("NVIDIA GeForce GTX 1060")!;
    assert.ok(Math.abs(rx580 - gtx1060) <= 15);

    assert.ok(getGpuScore("Radeon RX 6700 XT")! > getGpuScore("RX 5700")!);
    assert.ok(getGpuScore("Radeon R9 280X")! > getGpuScore("Radeon R7 260X")!);
  });

  it("does not mistake Intel HD Graphics for an AMD HD card", () => {
    const hd4000 = getGpuScore("Intel(R) HD Graphics 4000")!;
    const uhd630 = getGpuScore("Intel(R) UHD Graphics 630")!;
    const irisXe = getGpuScore("Intel(R) Iris(R) Xe Graphics")!;
    assert.ok(hd4000 < uhd630 && uhd630 < irisXe);
    assert.ok(hd4000 < getGpuScore("AMD Radeon HD 7970")!);
    assert.ok(getGpuScore("Intel Arc A770")! > getGpuScore("GTX 1060")!);
    assert.ok(getGpuScore("Intel(R) Arc(TM) Graphics")! > irisXe);
  });

  it("treats integrated Vega and MX laptop chips as entry level", () => {
    const vega10 = getGpuScore("AMD Radeon(TM) RX Vega 10 Graphics")!;
    assert.ok(vega10 < getGpuScore("GTX 1050")!);
    assert.ok(getGpuScore("AMD Radeon RX Vega 64")! > getGpuScore("GTX 1070")!);
    assert.ok(getGpuScore("NVIDIA GeForce MX550")! < getGpuScore("GTX 1650")!);
    assert.ok(getGpuScore("NVIDIA GeForce MX350")! < getGpuScore("GTX 1050")!);
  });

  const near = (a: string, b: string, tolerance = 0.15) => {
    const sa = getGpuScore(a)!;
    const sb = getGpuScore(b)!;
    assert.ok(
      Math.abs(sa - sb) / Math.max(sa, sb) <= tolerance,
      `${a} (${sa}) vs ${b} (${sb})`
    );
  };

  it("matches modern AMD cards with their NVIDIA equivalents", () => {
    near("AMD Radeon RX 5600 XT", "NVIDIA GeForce RTX 2060");
    near("AMD Radeon RX 5700 XT", "NVIDIA GeForce RTX 2070");
    near("AMD Radeon RX 6600", "NVIDIA GeForce RTX 3060");
    near("AMD Radeon RX 6700 XT", "NVIDIA GeForce RTX 3070");
    near("AMD Radeon RX 7600", "NVIDIA GeForce RTX 4060");
    near("AMD Radeon RX 7800 XT", "NVIDIA GeForce RTX 4070");
    near("AMD Radeon RX 7900 XTX", "NVIDIA GeForce RTX 4080");
    near("AMD Radeon RX 9070 XT", "NVIDIA GeForce RTX 5070 Ti");
    assert.ok(getGpuScore("RX 9070 XT")! > getGpuScore("RX 9060 XT")!);
  });

  it("scores laptop chips separately from desktop ones", () => {
    near("AMD Radeon RX 6600M", "NVIDIA GeForce RTX 3060 Laptop GPU");
    assert.ok(
      getGpuScore("NVIDIA GeForce RTX 3060 Laptop GPU")! <
        getGpuScore("NVIDIA GeForce RTX 3060")!
    );
    assert.ok(
      getGpuScore("GeForce GTX 1060 with Max-Q Design")! <
        getGpuScore("GeForce GTX 1060")!
    );
    assert.ok(
      getGpuScore("AMD Radeon RX 7600M XT")! > getGpuScore("RX 7600M")!
    );
  });

  it("knows AMD integrated graphics and the Steam Deck", () => {
    const vega8 = getGpuScore("AMD Radeon(TM) Vega 8 Graphics")!;
    const r680m = getGpuScore("AMD Radeon 680M")!;
    const r780m = getGpuScore("AMD Radeon 780M Graphics")!;
    assert.ok(vega8 < r680m && r680m < r780m);
    assert.ok(getGpuScore("AMD Custom GPU 0405")! > vega8);
    assert.notEqual(getGpuScore("AMD Radeon VII"), null);
    // Generic iGPU names carry no model, so the check is skipped
    assert.equal(getGpuScore("AMD Radeon(TM) Graphics"), null);
  });

  it("places the laptop RTX 2050 below a GTX 1060", () => {
    assert.ok(
      getGpuScore("NVIDIA GeForce RTX 2050")! < getGpuScore("GTX 1060")!
    );
    assert.ok(
      getGpuScore("NVIDIA GeForce RTX 2050")! > getGpuScore("GTX 960")!
    );
    assert.ok(
      Math.abs(getGpuScore("RTX 2050")! - getGpuScore("Intel Arc A380")!) <= 5
    );
  });

  it("tells integrated GPUs from dedicated ones", () => {
    for (const name of [
      "Intel(R) UHD Graphics 630",
      "Intel(R) Iris(R) Xe Graphics",
      "Intel(R) HD Graphics 4000",
      "Intel(R) Arc(TM) Graphics",
      "AMD Radeon(TM) Graphics",
      "AMD Radeon 780M Graphics",
      "AMD Radeon(TM) Vega 8 Graphics",
      "AMD Custom GPU 0405",
      "Apple M2",
    ]) {
      assert.equal(isIntegratedGpu(name), true, name);
    }
    for (const name of [
      "NVIDIA GeForce RTX 2050",
      "AMD Radeon RX 6700 XT",
      "AMD Radeon RX 7600M XT",
      "AMD Radeon RX Vega 64",
      "AMD Radeon HD 7970",
      "Intel(R) Arc(TM) A770 Graphics",
    ]) {
      assert.equal(isIntegratedGpu(name), false, name);
    }
  });

  it("returns null for names it cannot place", () => {
    assert.equal(getGpuScore("DirectX 11 compatible card"), null);
    assert.equal(getGpuScore("Microsoft Basic Render Driver"), null);
    assert.equal(getGpuScore(""), null);
  });
});

describe("evaluateCompatibility", () => {
  // Real Steam minimums, checked against an i5-12450H + RTX 2050 4GB laptop
  const rtx2050Laptop = specs({
    totalMemoryGb: 15.8,
    gpus: [{ name: "NVIDIA GeForce RTX 2050", vendor: "NVIDIA", vramGb: 4 }],
  });

  it("passes Baldur's Gate 3 on an RTX 2050 laptop", () => {
    const bg3 = `<ul class="bb_ul"><li>Requires a 64-bit processor and operating system<br></li><li><strong>OS:</strong> Windows 10 64-bit<br></li><li><strong>Memory:</strong> 8 GB RAM<br></li><li><strong>Graphics:</strong> Nvidia GTX 970 / RX 480 / Intel Arc A380 / Qualcomm Adreno X1 (4GB+ of VRAM)<br></li></ul>`;
    assert.equal(
      evaluateCompatibility(rtx2050Laptop, parseRequirements(bg3)),
      "compatible"
    );
  });

  it("passes Cyberpunk 2077 on an RTX 2050 through its Arc A380 option", () => {
    // The 6GB/8GB in the model names is not a VRAM requirement, and any listed
    // GPU is enough: the RTX 2050 matches the Arc A380 alternative
    const cyberpunk = `<ul class="bb_ul"><li><strong>Memory:</strong> 12 GB RAM<br></li><li><strong>Graphics:</strong> GeForce GTX 1060 6GB or Radeon RX 580 8GB or Arc A380<br></li></ul>`;
    const parsed = parseRequirements(cyberpunk);
    assert.equal(parsed.vramGb, null);
    assert.equal(evaluateCompatibility(rtx2050Laptop, parsed), "compatible");
  });

  it("flags Black Myth: Wukong as below the minimum on an RTX 2050", () => {
    const wukong = `<ul class="bb_ul"><li><strong>Memory:</strong> 16 GB RAM<br></li><li><strong>Graphics:</strong> NVIDIA GeForce GTX 1060 6GB / AMD Radeon RX 580 8GB<br></li></ul>`;
    assert.equal(
      evaluateCompatibility(rtx2050Laptop, parseRequirements(wukong)),
      "below_minimum"
    );
  });

  it("fails Monster Hunter Wilds on an RTX 2050: too far below", () => {
    const wilds = `<ul class="bb_ul"><li><strong>Memory:</strong> 16 GB RAM<br></li><li><strong>Graphics:</strong> NVIDIA GeForce GTX 1660 Super (VRAM 6GB), AMD Radeon RX 5500 XT (VRAM 6GB)<br></li></ul>`;
    const parsed = parseRequirements(wilds);
    assert.equal(parsed.vramGb, 6);
    assert.equal(evaluateCompatibility(rtx2050Laptop, parsed), "incompatible");
  });

  it("passes an AMD card against its NVIDIA equivalent", () => {
    const rx6700xt = specs({
      gpus: [{ name: "AMD Radeon RX 6700 XT", vendor: "AMD", vramGb: 12 }],
    });
    const needs3070 = `<li><strong>Graphics:</strong> NVIDIA GeForce RTX 3070</li>`;
    assert.equal(
      evaluateCompatibility(rx6700xt, parseRequirements(needs3070)),
      "compatible"
    );
  });

  it("marks RAM somewhat under the minimum as below, not failing", () => {
    assert.equal(
      evaluateCompatibility(
        specs({ totalMemoryGb: 11.8 }),
        parseRequirements("<li><strong>Memory:</strong> 16 GB RAM</li>")
      ),
      "below_minimum"
    );
  });

  it("passes a PC that meets the minimum", () => {
    assert.equal(
      evaluateCompatibility(specs(), parseRequirements(MODERN_MINIMUM)),
      "compatible"
    );
  });

  it("fails when RAM is below the minimum", () => {
    assert.equal(
      evaluateCompatibility(
        specs({ totalMemoryGb: 7.8 }),
        parseRequirements(HEAVY_MINIMUM)
      ),
      "incompatible"
    );
  });

  it("allows installed RAM reported slightly below its label", () => {
    assert.equal(
      evaluateCompatibility(
        specs({ totalMemoryGb: 7.8 }),
        parseRequirements(MODERN_MINIMUM)
      ),
      "compatible"
    );
  });

  it("fails when the GPU is weaker than every listed alternative", () => {
    assert.equal(
      evaluateCompatibility(
        specs({
          totalMemoryGb: 32,
          gpus: [{ name: "GeForce GTX 1060", vendor: "NVIDIA", vramGb: 6 }],
        }),
        parseRequirements(HEAVY_MINIMUM)
      ),
      "incompatible"
    );
  });

  it("fails a 64-bit game on a 32-bit system", () => {
    assert.equal(
      evaluateCompatibility(
        specs({ arch: "ia32" }),
        parseRequirements(MODERN_MINIMUM)
      ),
      "incompatible"
    );
  });

  it("skips the GPU check when the user's GPU is unknown", () => {
    assert.equal(
      evaluateCompatibility(
        specs({
          totalMemoryGb: 32,
          gpus: [{ name: "Some Future GPU", vendor: null, vramGb: null }],
        }),
        parseRequirements(HEAVY_MINIMUM)
      ),
      "compatible"
    );
  });

  it("passes a GTX 1060 (3GB) requirement on an RTX 2050", () => {
    const needs3gb = `<li><strong>Graphics:</strong> NVIDIA GeForce GTX 1060 (3GB)</li>`;
    assert.equal(
      evaluateCompatibility(rtx2050Laptop, parseRequirements(needs3gb)),
      "compatible"
    );
  });

  it("does not combine the speed of one card with the memory of another", () => {
    const fastSmallAndSlowLarge = specs({
      totalMemoryGb: 32,
      gpus: [
        { name: "NVIDIA GeForce RTX 3060", vendor: "NVIDIA", vramGb: 2 },
        { name: "NVIDIA GeForce GTX 750 Ti", vendor: "NVIDIA", vramGb: 8 },
      ],
    });
    const needs = `<li><strong>Graphics:</strong> NVIDIA GeForce GTX 1060 (6 GB VRAM)</li>`;
    assert.equal(
      evaluateCompatibility(fastSmallAndSlowLarge, parseRequirements(needs)),
      "incompatible"
    );
  });

  it("uses the best single card when several qualify", () => {
    const igpuAndDgpu = specs({
      totalMemoryGb: 16,
      gpus: [
        { name: "Intel(R) UHD Graphics", vendor: "Intel", vramGb: 0.1 },
        {
          name: "NVIDIA GeForce RTX 3060 Laptop GPU",
          vendor: "NVIDIA",
          vramGb: 6,
        },
      ],
    });
    const needs = `<li><strong>Graphics:</strong> GTX 1060 (4 GB VRAM)</li>`;
    assert.equal(
      evaluateCompatibility(igpuAndDgpu, parseRequirements(needs)),
      "compatible"
    );
  });

  it("does not let a generic iGPU name pass games the known dGPU fails", () => {
    const genericIgpuAndWeakDgpu = specs({
      totalMemoryGb: 16,
      gpus: [
        { name: "AMD Radeon(TM) Graphics", vendor: "AMD", vramGb: 0.5 },
        {
          name: "NVIDIA GeForce RTX 3050 Laptop GPU",
          vendor: "NVIDIA",
          vramGb: 4,
        },
      ],
    });
    const needs2060 = `<li><strong>Graphics:</strong> NVIDIA GeForce RTX 2060</li>`;
    assert.equal(
      evaluateCompatibility(
        genericIgpuAndWeakDgpu,
        parseRequirements(needs2060)
      ),
      "incompatible"
    );
  });

  it("ignores the reserved memory of integrated graphics", () => {
    const steamDeck = specs({
      totalMemoryGb: 15.6,
      gpus: [{ name: "AMD Custom GPU 0405", vendor: "AMD", vramGb: 1 }],
    });
    const needs = `<li><strong>Graphics:</strong> GeForce GTX 750 Ti, 2 GB VRAM</li>`;
    assert.equal(
      evaluateCompatibility(steamDeck, parseRequirements(needs)),
      "compatible"
    );
  });

  it("is unknown when there is nothing to check", () => {
    assert.equal(evaluateCompatibility(specs(), null), "unknown");
    assert.equal(
      evaluateCompatibility(
        specs({ totalMemoryGb: 0, gpus: [] }),
        parseRequirements(OLD_MINIMUM)
      ),
      "unknown"
    );
  });
});

describe("cleanGpuRendererName", () => {
  it("cleans Linux GL renderer strings", () => {
    assert.equal(
      cleanGpuRendererName("NVIDIA GeForce GTX 1060 6GB/PCIe/SSE2"),
      "NVIDIA GeForce GTX 1060 6GB"
    );
    assert.equal(
      cleanGpuRendererName("Mesa Intel(R) UHD Graphics 620 (KBL GT2)"),
      "Intel(R) UHD Graphics 620"
    );
    assert.equal(
      cleanGpuRendererName(
        "AMD Radeon RX 580 Series (radeonsi, polaris10, LLVM 15.0.7, DRM 3.49)"
      ),
      "AMD Radeon RX 580 Series"
    );
  });

  it("unwraps ANGLE strings", () => {
    assert.equal(
      cleanGpuRendererName(
        "ANGLE (NVIDIA, NVIDIA GeForce RTX 3060 Direct3D11 vs_5_0 ps_5_0, D3D11)"
      ),
      "NVIDIA GeForce RTX 3060"
    );
    assert.equal(
      cleanGpuRendererName(
        "ANGLE (Apple, ANGLE Metal Renderer: Apple M1, Unspecified Version)"
      ),
      "Apple M1"
    );
  });

  it("leaves Apple GPUs unscored so the GPU check is skipped", () => {
    assert.equal(getGpuScore("Apple M1"), null);
  });
});
