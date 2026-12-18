// The throttling `measure.ts` applies to every run, cold and warm alike (E0.12-T02-S01, D246).
// RFC 2119 keywords; the capitals are load-bearing.
//
// **The values are Lighthouse's desktop preset, adjusted as Lighthouse adjusts them for DevTools
// throttling**, with no Lighthouse dependency. `docs/runs/v0.12-beautification.md` says where each
// number comes from; this module holds them and the arithmetic, so that a test pins both.

/** Where the preset was read, written into the record. */
export const LIGHTHOUSE_SOURCE = {
  release: "v13.9.0",
  releaseUrl: "https://github.com/GoogleChrome/lighthouse/releases/tag/v13.9.0",
  presetFile: "core/config/desktop-config.js",
  presetUrl:
    "https://github.com/GoogleChrome/lighthouse/blob/v13.9.0/core/config/desktop-config.js",
  constantsFile: "core/config/constants.js",
  constantsUrl: "https://github.com/GoogleChrome/lighthouse/blob/v13.9.0/core/config/constants.js",
  valuesPackage: "@paulirish/trace_engine 0.0.72",
  valuesFile: "models/trace/lantern/simulation/Constants.js",
  conversionFile: "core/lib/emulation.js",
  conversionUrl: "https://github.com/GoogleChrome/lighthouse/blob/v13.9.0/core/lib/emulation.js",
} as const;

/** `desktopDense4G` as Lighthouse 13.9.0 holds it: the values its simulation reads. */
export const RAW = { rttMs: 40, throughputKbps: 10 * 1024, cpuSlowdownMultiplier: 1 } as const;

/** Lighthouse's `DEVTOOLS_RTT_ADJUSTMENT_FACTOR`. */
export const RTT_ADJUSTMENT_FACTOR = 3.75;

/** Lighthouse's `DEVTOOLS_THROUGHPUT_ADJUSTMENT_FACTOR`. */
export const THROUGHPUT_ADJUSTMENT_FACTOR = 0.9;

/** The conditions applied through the Chrome DevTools Protocol. */
export interface Throttle {
  /** The latency added to each request, in milliseconds. */
  readonly latencyMs: number;
  /** The throughput each way, in Kbps as Lighthouse counts it: 1,024 bits a Kbps. */
  readonly throughputKbps: number;
  /** The CPU slowdown: 1 is none. */
  readonly cpuSlowdownMultiplier: number;
}

/** The raw preset's values, adjusted for DevTools' throttling: 150ms and 9,216 Kbps, CPU 1x. */
export const THROTTLE: Throttle = {
  latencyMs: Math.round(RAW.rttMs * RTT_ADJUSTMENT_FACTOR),
  throughputKbps: Math.round(RAW.throughputKbps * THROUGHPUT_ADJUSTMENT_FACTOR),
  cpuSlowdownMultiplier: RAW.cpuSlowdownMultiplier,
};

/**
 * The bytes a second `throttle`'s throughput is, as Lighthouse converts it
 * (`core/lib/emulation.js`: `Math.floor(Kbps * 1024 / 8)`).
 */
export function bytesPerSecond(throttle: Readonly<Throttle>): number {
  return Math.floor((throttle.throughputKbps * 1024) / 8);
}

/** The arguments of `Network.emulateNetworkConditions` for `throttle`. */
export function networkConditions(throttle: Readonly<Throttle>): {
  readonly offline: boolean;
  readonly latency: number;
  readonly downloadThroughput: number;
  readonly uploadThroughput: number;
} {
  const rate = bytesPerSecond(throttle);
  return {
    offline: false,
    latency: throttle.latencyMs,
    downloadThroughput: rate,
    uploadThroughput: rate,
  };
}

/**
 * How long a fulfilled answer of `bytes` is held back, in milliseconds: the latency, and the time
 * its bytes take at the throughput. **CDP's network emulation does not apply to a request the
 * Fetch domain fulfils** (found by this story's probe), so the fakes give it themselves.
 */
export function holdBack(throttle: Readonly<Throttle>, bytes: number): number {
  return Math.round(throttle.latencyMs + (bytes / bytesPerSecond(throttle)) * 1000);
}
