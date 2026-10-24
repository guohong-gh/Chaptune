import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { ErrorBanner } from "./ErrorBanner";

const baseError = {
  code: "NETWORK_ERROR",
  message: "网络异常，请检查连接后重试",
  retryable: true,
  retryAfterMs: null,
  traceId: "1234567890",
};

describe("ErrorBanner", () => {
  it("renders the message and code and invokes retry", async () => {
    const onRetry = vi.fn();
    render(
      <ErrorBanner
        error={baseError}
        onRetry={onRetry}
        onClose={() => undefined}
      />,
    );
    expect(screen.getByRole("alert")).toHaveTextContent("网络异常");
    expect(screen.getByRole("alert")).toHaveTextContent("12345678");
    await userEvent.click(screen.getByRole("button", { name: "重试" }));
    expect(onRetry).toHaveBeenCalledOnce();
  });

  it("does not show retry for a non-retryable error", () => {
    render(
      <ErrorBanner
        error={{ ...baseError, retryable: false }}
        onRetry={() => undefined}
      />,
    );
    expect(screen.queryByRole("button", { name: "重试" })).toBeNull();
  });
});
