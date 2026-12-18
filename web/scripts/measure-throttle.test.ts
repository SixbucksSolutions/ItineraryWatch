import { describe, expect, it } from "vitest";

import { bytesPerSecond, holdBack, networkConditions, RAW, THROTTLE } from "./measure-throttle.ts";

describe("THROTTLE", () => {
  it("is Lighthouse's desktop preset adjusted for DevTools: 150ms, 9,216 Kbps, CPU 1x", () => {
    expect(RAW).toEqual({ rttMs: 40, throughputKbps: 10_240, cpuSlowdownMultiplier: 1 });
    expect(THROTTLE).toEqual({ latencyMs: 150, throughputKbps: 9216, cpuSlowdownMultiplier: 1 });
  });

  it("gives DevTools bytes a second, as Lighthouse's emulation does", () => {
    expect(bytesPerSecond(THROTTLE)).toBe(1_179_648);
    expect(networkConditions(THROTTLE)).toEqual({
      offline: false,
      latency: 150,
      downloadThroughput: 1_179_648,
      uploadThroughput: 1_179_648,
    });
  });

  it("holds a fulfilled answer back by the latency and the time its bytes take", () => {
    expect(holdBack(THROTTLE, 0)).toBe(150);
    expect(holdBack(THROTTLE, 1_179_648)).toBe(1150);
  });
});
