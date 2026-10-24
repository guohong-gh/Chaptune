import { describe, expect, it } from "vitest";

import { toAppError } from "../lib/api";

describe("toAppError", () => {
  it("keeps a structured backend error", () => {
    expect(
      toAppError({
        code: "AUTH_REQUIRED",
        message: "需要登录",
        retryable: false,
        retryAfterMs: null,
        traceId: "abc",
      }),
    ).toEqual({
      code: "AUTH_REQUIRED",
      message: "需要登录",
      retryable: false,
      retryAfterMs: null,
      traceId: "abc",
    });
  });

  it("normalizes native errors and unknown values", () => {
    expect(toAppError(new Error("boom"))).toMatchObject({
      code: "INTERNAL_ERROR",
      message: "boom",
    });
    expect(toAppError("oops")).toMatchObject({
      code: "INTERNAL_ERROR",
      message: "发生未知错误",
    });
  });
});
