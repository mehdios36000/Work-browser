import { describe, expect, it } from "vitest";
import {
  computeDrawerWidth,
  formatBytes,
  formatCountdown,
  formatGb,
  hostFromUrl,
} from "./utils";

describe("utils", () => {
  it("formats MB and GB", () => {
    expect(formatGb(512.4)).toBe("512 MB");
    expect(formatGb(2048)).toBe("2.0 GB");
  });

  it("formats byte sizes cleanly", () => {
    expect(formatBytes(null)).toBe("");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(2048)).toBe("2.0 KB");
    expect(formatBytes(5 * 1024 * 1024)).toBe("5.0 MB");
  });

  it("extracts hosts without www prefix", () => {
    expect(hostFromUrl("https://www.github.com/tauri-apps/tauri")).toBe("github.com");
    expect(hostFromUrl("not-a-url")).toBe("not-a-url");
  });

  it("formats countdown timer strings", () => {
    expect(formatCountdown(0)).toBe("00:00");
    expect(formatCountdown(125)).toBe("02:05");
    expect(formatCountdown(-5)).toBe("00:00");
  });

  it("computes drawer width for closed, normal, and wide states", () => {
    expect(computeDrawerWidth(1280, false, false)).toBe(0);
    const normal = computeDrawerWidth(1280, true, false);
    const wide = computeDrawerWidth(1280, true, true);
    expect(normal).toBeGreaterThanOrEqual(460);
    expect(wide).toBeGreaterThan(normal);
  });
});
