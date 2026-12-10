import { describe, expect, it } from "vitest";
import {
  formatBytesCompact,
  formatPercent,
  formatSpeedCompact,
  isNewerVersion,
  loadSeverity,
  memoryPercent,
} from "./format";

describe("format utilities", () => {
  it("maps load severities cleanly", () => {
    expect(loadSeverity(18)).toBe("normal");
    expect(loadSeverity(75)).toBe("warn");
    expect(loadSeverity(90)).toBe("crit");
  });

  it("computes clamped memory percentages", () => {
    expect(memoryPercent(0, 0)).toBe(0);
    expect(Math.round(memoryPercent(8, 16))).toBe(50);
    expect(memoryPercent(20, 16)).toBe(100);
  });

  it("formats compact bytes and speeds", () => {
    expect(formatBytesCompact(0)).toBe("0B");
    expect(formatBytesCompact(512 * 1024 * 1024)).toBe("512M");
    expect(formatBytesCompact(1.5 * 1024 * 1024 * 1024)).toBe("1.5G");
    expect(formatSpeedCompact(500)).toBe("0K");
    expect(formatSpeedCompact(512 * 1024)).toBe("512K");
    expect(formatSpeedCompact(2.4 * 1024 * 1024)).toBe("2.4M");
    expect(formatPercent(42.7)).toBe("43%");
  });

  it("compares semantic release versions safely", () => {
    expect(isNewerVersion("v0.2.0", "0.1.0")).toBe(true);
    expect(isNewerVersion("v1.0.0", "0.9.9")).toBe(true);
    expect(isNewerVersion("v0.2.0", "0.2.0")).toBe(false);
    expect(isNewerVersion("0.1.9", "0.2.0")).toBe(false);
    expect(isNewerVersion("not-a-version", "0.2.0")).toBe(false);
  });
});
