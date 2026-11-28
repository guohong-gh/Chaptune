import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { AppError, ResourceStats } from "../types";

const { commands } = vi.hoisted(() => ({
  commands: {
    getResourceStats: vi.fn(),
  },
}));

vi.mock("../lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/api")>();
  return { ...actual, commands };
});

import { ResourceDashboard } from "./ResourceDashboard";

const stats: ResourceStats = {
  sampledAtMs: 1_795_850_000_000,
  cpuPercent: 3.2,
  mainCpuPercent: 0.8,
  childCpuPercent: 2.4,
  memoryBytes: 343_932_928,
  mainMemoryBytes: 75_497_472,
  childMemoryBytes: 268_435_456,
  systemMemoryBytes: 17_179_869_184,
  processCount: 9,
  childProcessCount: 8,
  webviewProcessCount: 7,
  diskReadBytesPerSec: 0,
  diskWriteBytesPerSec: 12_288,
  uptimeSecs: 8_127,
};

beforeEach(() => {
  vi.clearAllMocks();
});

describe("ResourceDashboard", () => {
  it("renders CPU, memory, process tree and disk rates", async () => {
    commands.getResourceStats.mockResolvedValue(stats);
    render(<ResourceDashboard />);

    expect(await screen.findByText("3.2%")).toBeInTheDocument();
    expect(screen.getByText("328 MB")).toBeInTheDocument();
    expect(screen.getByText("9")).toBeInTheDocument();
    expect(screen.getByText("12 KB/s")).toBeInTheDocument();
    expect(screen.getByText("02:15:27")).toBeInTheDocument();
  });

  it("keeps the last sample visible when the command fails and recovers on retry", async () => {
    const error: AppError = {
      code: "INTERNAL_ERROR",
      message: "无法读取进程数据",
      retryable: true,
      retryAfterMs: null,
      traceId: "",
    };
    commands.getResourceStats
      .mockRejectedValueOnce(error)
      .mockResolvedValueOnce(stats);
    const user = userEvent.setup();
    render(<ResourceDashboard />);

    expect(await screen.findByText("无法读取进程数据")).toBeInTheDocument();
    await user.click(screen.getByText("重试"));
    await waitFor(() => {
      expect(screen.getByText("3.2%")).toBeInTheDocument();
    });
    expect(screen.queryByText("无法读取进程数据")).not.toBeInTheDocument();
  });

  it("stops polling after pause and resumes on demand", async () => {
    commands.getResourceStats.mockResolvedValue(stats);
    const user = userEvent.setup();
    render(<ResourceDashboard />);
    await screen.findByText("3.2%");
    expect(commands.getResourceStats).toHaveBeenCalledTimes(1);

    await user.click(screen.getByText("暂停"));
    expect(screen.getByText("已暂停")).toBeInTheDocument();
    await user.click(screen.getByText("继续"));
    await waitFor(() => {
      expect(commands.getResourceStats).toHaveBeenCalledTimes(2);
    });
  });
});
