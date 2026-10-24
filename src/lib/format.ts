import type { TrackStrategy } from "../types";

export function formatDuration(ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) {
    return "0:00";
  }
  const totalSeconds = Math.floor(ms / 1000);
  const seconds = totalSeconds % 60;
  const totalMinutes = Math.floor(totalSeconds / 60);
  if (totalMinutes < 60) {
    return `${totalMinutes}:${String(seconds).padStart(2, "0")}`;
  }
  const hours = Math.floor(totalMinutes / 60);
  const minutes = totalMinutes % 60;
  return `${hours}:${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
}

export function formatRange(startMs: number, endMs: number): string {
  return `${formatDuration(startMs)} – ${formatDuration(endMs)}`;
}

export function strategyLabel(strategy: TrackStrategy): string {
  switch (strategy) {
    case "chapter":
      return "章节";
    case "page":
      return "分 P";
    case "single":
      return "整段";
  }
}

export function strategySummary(tracks: { strategy: TrackStrategy }[]): string {
  if (tracks.some((track) => track.strategy === "chapter")) {
    return "按官方章节切分";
  }
  if (tracks.length > 1) {
    return "按分 P 切分";
  }
  return "整段音频";
}

export function formatDate(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) {
    return "";
  }
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) {
    return "";
  }
  return new Intl.DateTimeFormat("zh-CN", {
    month: "2-digit",
    day: "2-digit",
  }).format(date);
}

export function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}
