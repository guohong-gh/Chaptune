import { useCallback, useEffect, useId, useRef, useState } from "react";

import { commands, toAppError } from "../lib/api";
import type { ResourceStats } from "../types";

const HISTORY_LIMIT = 60;
const SAMPLE_INTERVAL_MS = 1000;

interface Sample {
  atMs: number;
  cpuPercent: number;
  memoryBytes: number;
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return "0 B";
  }
  const units = ["B", "KB", "MB", "GB", "TB"];
  const index = Math.min(
    units.length - 1,
    Math.floor(Math.log(bytes) / Math.log(1024)),
  );
  const value = bytes / 1024 ** index;
  const digits = index === 0 || value >= 10 ? 0 : 1;
  return `${value.toFixed(digits)} ${units[index]}`;
}

function formatRate(bytesPerSec: number): string {
  return `${formatBytes(bytesPerSec)}/s`;
}

function formatPercent(value: number): string {
  if (!Number.isFinite(value) || value < 0) {
    return "0.0%";
  }
  return `${value.toFixed(1)}%`;
}

function formatUptime(totalSecs: number): string {
  const total = Math.max(0, Math.floor(totalSecs));
  const seconds = total % 60;
  const minutes = Math.floor(total / 60) % 60;
  const hours = Math.floor(total / 3600) % 24;
  const days = Math.floor(total / 86400);
  const time = `${String(hours).padStart(2, "0")}:${String(minutes).padStart(
    2,
    "0",
  )}:${String(seconds).padStart(2, "0")}`;
  return days > 0 ? `${days} 天 ${time}` : time;
}

function formatSampleTime(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) {
    return "--:--:--";
  }
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) {
    return "--:--:--";
  }
  return new Intl.DateTimeFormat("zh-CN", {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  }).format(date);
}

function clampPercent(value: number): number {
  return Math.min(100, Math.max(0, value));
}

function Meter({ value }: { value: number }) {
  return (
    <div className="resource-meter" aria-hidden="true">
      <span style={{ width: `${clampPercent(value)}%` }} />
    </div>
  );
}

function Sparkline({
  values,
  max,
  tone,
  label,
}: {
  values: number[];
  max: number;
  tone: "cpu" | "memory";
  label: string;
}) {
  const gradientId = useId().replace(/:/g, "");
  const width = 360;
  const height = 76;
  const data = values.length > 1 ? values : [0, values[0] ?? 0];
  const top = Math.max(max, ...data, 1);
  const step = width / Math.max(data.length - 1, 1);
  const points = data.map((value, index) => {
    const x = index * step;
    const y = height - (Math.max(0, value) / top) * height;
    return `${x.toFixed(2)},${y.toFixed(2)}`;
  });
  const line = `M${points.join(" L")}`;
  const area = `M0,${height} L${points.join(" L")} L${width},${height} Z`;

  return (
    <svg
      className={`resource-sparkline resource-sparkline--${tone}`}
      viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="none"
      role="img"
      aria-label={label}
    >
      <defs>
        <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="currentColor" stopOpacity="0.2" />
          <stop offset="100%" stopColor="currentColor" stopOpacity="0" />
        </linearGradient>
      </defs>
      <path d={area} fill={`url(#${gradientId})`} />
      <path d={line} className="resource-sparkline__line" />
    </svg>
  );
}

export function ResourceDashboard() {
  const [stats, setStats] = useState<ResourceStats | null>(null);
  const [samples, setSamples] = useState<Sample[]>([]);
  const [paused, setPaused] = useState(false);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const mountedRef = useRef(true);
  const inFlightRef = useRef(false);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const readStats = useCallback(async () => {
    if (inFlightRef.current) {
      return;
    }
    inFlightRef.current = true;
    setRefreshing(true);
    try {
      const next = await commands.getResourceStats();
      if (!mountedRef.current) {
        return;
      }
      setStats(next);
      setError(null);
      setSamples((previous) => {
        const latest = previous.at(-1);
        if (latest?.atMs === next.sampledAtMs) {
          return previous;
        }
        return [
          ...previous,
          {
            atMs: next.sampledAtMs,
            cpuPercent: next.cpuPercent,
            memoryBytes: next.memoryBytes,
          },
        ].slice(-HISTORY_LIMIT);
      });
    } catch (cause) {
      if (mountedRef.current) {
        setError(toAppError(cause).message);
      }
    } finally {
      inFlightRef.current = false;
      if (mountedRef.current) {
        setLoading(false);
        setRefreshing(false);
      }
    }
  }, []);

  useEffect(() => {
    if (paused) {
      return;
    }
    void readStats();
    const timer = window.setInterval(() => {
      if (document.visibilityState !== "hidden") {
        void readStats();
      }
    }, SAMPLE_INTERVAL_MS);
    return () => {
      window.clearInterval(timer);
    };
  }, [paused, readStats]);

  const memoryShare =
    stats && stats.systemMemoryBytes > 0
      ? (stats.memoryBytes / stats.systemMemoryBytes) * 100
      : 0;
  const cpuValues = samples.map((sample) => sample.cpuPercent);
  const memoryValues = samples.map((sample) => sample.memoryBytes);
  const cpuPeak = Math.max(1, ...cpuValues);
  const cpuScale = Math.max(2, cpuPeak * 1.3);
  const memoryPeak = Math.max(1, ...memoryValues);
  const memoryScale = memoryPeak * 1.3;

  return (
    <section className="resource-view" aria-labelledby="resource-heading">
      <div className="feed-heading resource-heading">
        <div>
          <p className="feed-heading__eyebrow">来源 · 本机</p>
          <h2 id="resource-heading">运行状态</h2>
          <p className="feed-heading__meta">
            每秒采样 · 包含聆章主进程与 WebView2 子进程
          </p>
        </div>
        <div className="resource-heading__actions">
          <span
            className={`resource-live${paused ? " resource-live--paused" : ""}`}
          >
            <span className="resource-live__dot" aria-hidden="true" />
            {paused ? "已暂停" : "实时"}
          </span>
          <button
            type="button"
            className="button button--ghost button--small"
            onClick={() => setPaused((value) => !value)}
          >
            {paused ? "继续" : "暂停"}
          </button>
          <button
            type="button"
            className="button button--ghost button--small"
            onClick={() => void readStats()}
            disabled={refreshing}
          >
            刷新
          </button>
        </div>
      </div>

      {error ? (
        <div className="resource-error" role="alert">
          <span>{error}</span>
          <button
            type="button"
            className="button button--ghost button--small"
            onClick={() => void readStats()}
          >
            重试
          </button>
        </div>
      ) : null}

      {!stats ? (
        <p className="feed-note">{loading ? "正在读取进程数据…" : "暂无采样数据"}</p>
      ) : (
        <>
          <div className="resource-summary">
            <article className="resource-summary__item">
              <span className="resource-summary__label">CPU · 整机占比</span>
              <strong className="resource-summary__value">
                {formatPercent(stats.cpuPercent)}
              </strong>
              <p>
                主进程 {formatPercent(stats.mainCpuPercent)} · 子进程{" "}
                {formatPercent(stats.childCpuPercent)}
              </p>
              <Meter value={stats.cpuPercent} />
            </article>

            <article className="resource-summary__item">
              <span className="resource-summary__label">内存 · 工作集</span>
              <strong className="resource-summary__value">
                {formatBytes(stats.memoryBytes)}
              </strong>
              <p>
                占整机 {formatPercent(memoryShare)} · 主{" "}
                {formatBytes(stats.mainMemoryBytes)} / 子{" "}
                {formatBytes(stats.childMemoryBytes)}
              </p>
              <Meter value={memoryShare} />
            </article>

            <article className="resource-summary__item resource-summary__item--uptime">
              <span className="resource-summary__label">运行时长</span>
              <strong className="resource-summary__value">
                {formatUptime(stats.uptimeSecs)}
              </strong>
              <p>本次启动以来</p>
            </article>
          </div>

          <div className="resource-grid">
            <article className="resource-card">
              <span className="resource-card__label">进程树</span>
              <strong>{stats.processCount}</strong>
              <p>
                1 个主进程 + {stats.childProcessCount} 个子进程
              </p>
              <span className="resource-card__foot">
                {stats.webviewProcessCount} 个 WebView2
              </span>
            </article>

            <article className="resource-card">
              <span className="resource-card__label">磁盘读</span>
              <strong>{formatRate(stats.diskReadBytesPerSec)}</strong>
              <p>本次采样区间</p>
            </article>

            <article className="resource-card">
              <span className="resource-card__label">磁盘写</span>
              <strong>{formatRate(stats.diskWriteBytesPerSec)}</strong>
              <p>本次采样区间</p>
            </article>

            <article className="resource-card">
              <span className="resource-card__label">最近采样</span>
              <strong>{formatSampleTime(stats.sampledAtMs)}</strong>
              <p>每 {SAMPLE_INTERVAL_MS / 1000} 秒刷新</p>
            </article>
          </div>

          <div className="resource-charts">
            <article className="resource-chart">
              <div className="resource-chart__head">
                <span>CPU 趋势</span>
                <span>近 60 秒 · 峰值 {formatPercent(cpuPeak)}</span>
              </div>
              <Sparkline
                values={cpuValues}
                max={cpuScale}
                tone="cpu"
                label="CPU 使用率趋势"
              />
              <p className="resource-chart__foot">
                当前 {formatPercent(stats.cpuPercent)}
              </p>
            </article>

            <article className="resource-chart">
              <div className="resource-chart__head">
                <span>内存趋势</span>
                <span>近 60 秒 · 工作集</span>
              </div>
              <Sparkline
                values={memoryValues}
                max={memoryScale}
                tone="memory"
                label="内存占用趋势"
              />
              <p className="resource-chart__foot">
                当前 {formatBytes(stats.memoryBytes)} · 峰值{" "}
                {formatBytes(memoryPeak)}
              </p>
            </article>
          </div>

          <p className="resource-note">
            只统计聆章主进程及其子进程；网络、GPU 和系统其他程序不在本页采集。
          </p>
        </>
      )}
    </section>
  );
}
