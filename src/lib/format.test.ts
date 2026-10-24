import { describe, expect, it } from "vitest";

import {
  clamp,
  formatDate,
  formatDuration,
  formatRange,
  strategyLabel,
  strategySummary,
} from "../lib/format";

describe("formatDuration", () => {
  it("formats short and long durations", () => {
    expect(formatDuration(0)).toBe("0:00");
    expect(formatDuration(65_000)).toBe("1:05");
    expect(formatDuration(3_661_000)).toBe("1:01:01");
  });

  it("clamps invalid values", () => {
    expect(formatDuration(-1)).toBe("0:00");
    expect(formatDuration(Number.NaN)).toBe("0:00");
  });
});

describe("formatRange", () => {
  it("joins start and end", () => {
    expect(formatRange(0, 65_000)).toBe("0:00 – 1:05");
  });
});

describe("strategy labels", () => {
  it("labels each strategy", () => {
    expect(strategyLabel("chapter")).toBe("章节");
    expect(strategyLabel("page")).toBe("分 P");
    expect(strategyLabel("single")).toBe("整段");
  });

  it("summarizes a track list", () => {
    expect(strategySummary([{ strategy: "chapter" }])).toBe("按官方章节切分");
    expect(strategySummary([{ strategy: "page" }, { strategy: "page" }])).toBe(
      "按分 P 切分",
    );
    expect(strategySummary([{ strategy: "single" }])).toBe("整段音频");
  });
});

describe("formatDate and clamp", () => {
  it("returns an empty value for invalid dates", () => {
    expect(formatDate(0)).toBe("");
    expect(formatDate(Number.NaN)).toBe("");
  });

  it("clamps values", () => {
    expect(clamp(5, 0, 3)).toBe(3);
    expect(clamp(-1, 0, 3)).toBe(0);
    expect(clamp(2, 0, 3)).toBe(2);
  });
});
