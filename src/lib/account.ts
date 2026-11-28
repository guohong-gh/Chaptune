import type { AccountProfile, AuthStatus } from "../types";

export interface AccountLoginState {
  stored: boolean;
  signedIn: boolean;
  loginFailed: boolean;
}

/**
 * 账号态以 auth 为准；只有 auth 尚未给出结论（isLogin 为 null）时，
 * 才用最近一次 profile 兜底，避免过期的 profile 把失效的 Cookie 顶成已登录。
 */
export function deriveAccountLoginState(
  auth: AuthStatus | null,
  profile: AccountProfile | null,
): AccountLoginState {
  return {
    stored: auth?.stored ?? profile?.stored ?? false,
    signedIn:
      auth?.isLogin === true ||
      (auth?.isLogin == null && profile?.isLogin === true),
    loginFailed:
      auth?.isLogin === false ||
      (auth?.isLogin == null && profile?.isLogin === false),
  };
}
