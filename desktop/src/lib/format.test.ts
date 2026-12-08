import { describe, expect, it } from "vitest";
import { formatClock, formatDuration, hotkeyParts, startOfDay } from "./format";

describe("durations", () => {
  it("formats clocks and durations", () => {
    expect(formatClock(0)).toBe("0:00");
    expect(formatClock(75.9)).toBe("1:15");
    expect(formatClock(-3)).toBe("0:00");
    expect(formatDuration(12)).toBe("12s");
    expect(formatDuration(95)).toBe("1m 35s");
    expect(formatDuration(4500)).toBe("1h 15m");
  });
});

describe("days", () => {
  const now = new Date(2026, 8, 17, 12, 0, 0).getTime();
  it("finds the start of the local day", () => {
    expect(startOfDay(now)).toBe(new Date(2026, 8, 17).getTime());
  });
});

describe("hotkeys", () => {
  it("splits single-modifier and combined hotkeys", () => {
    expect(hotkeyParts("Fn")).toEqual(["fn"]);
    expect(hotkeyParts("RightCommand")).toEqual(["Right ⌘"]);
    expect(hotkeyParts("Ctrl+Space")).toHaveLength(2);
  });
});
