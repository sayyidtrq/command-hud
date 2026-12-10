export type Severity = "normal" | "warn" | "crit";

export function loadSeverity(percent: number): Severity {
  if (percent >= 90) return "crit";
  if (percent >= 75) return "warn";
  return "normal";
}

export function memoryPercent(used: number, total: number): number {
  if (total <= 0) return 0;
  return Math.min(100, Math.max(0, (used / total) * 100));
}

export function formatBytesCompact(bytes: number): string {
  if (bytes <= 0) return "0B";
  const units = ["B", "K", "M", "G", "T"];
  let val = bytes;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx++;
  }
  return val >= 100 || idx === 0
    ? `${Math.round(val)}${units[idx]}`
    : `${val.toFixed(1)}${units[idx]}`;
}

export function formatSpeedCompact(bytesPerSec: number): string {
  if (bytesPerSec < 1024) return "0K";
  const kb = bytesPerSec / 1024;
  if (kb < 1024) return `${Math.round(kb)}K`;
  const mb = kb / 1024;
  if (mb < 100) return `${mb.toFixed(1)}M`;
  return `${Math.round(mb)}M`;
}

export function formatPercent(val: number): string {
  const clamped = Math.min(100, Math.max(0, val));
  return `${Math.round(clamped)}%`;
}

export function isNewerVersion(latestTag: string, currentVersion: string): boolean {
  const parse = (v: string): [number, number, number] | null => {
    const clean = v.trim().replace(/^v/i, "").split("-")[0];
    const parts = clean.split(".");
    if (parts.length !== 3) return null;
    const nums = parts.map((p) => Number(p));
    if (nums.some((n) => !Number.isInteger(n) || n < 0)) return null;
    return [nums[0], nums[1], nums[2]];
  };
  const a = parse(latestTag);
  const b = parse(currentVersion);
  if (!a || !b) return false;
  for (let i = 0; i < 3; i++) {
    if (a[i] > b[i]) return true;
    if (a[i] < b[i]) return false;
  }
  return false;
}
