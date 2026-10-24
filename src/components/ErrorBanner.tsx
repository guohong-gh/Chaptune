import type { AppError } from "../types";

interface ErrorBannerProps {
  error: AppError | null;
  onRetry?: () => void;
  onClose?: () => void;
}

export function ErrorBanner({ error, onRetry, onClose }: ErrorBannerProps) {
  if (!error) {
    return null;
  }
  return (
    <div className="error-banner" role="alert">
      <div className="error-banner__body">
        <strong>{error.message}</strong>
        <span className="error-banner__code">
          {error.code}
          {error.traceId ? ` · ${error.traceId.slice(0, 8)}` : ""}
        </span>
      </div>
      <div className="error-banner__actions">
        {error.retryable && onRetry ? (
          <button type="button" className="button button--small" onClick={onRetry}>
            重试
          </button>
        ) : null}
        {onClose ? (
          <button
            type="button"
            className="icon-button"
            aria-label="关闭错误提示"
            onClick={onClose}
          >
            ×
          </button>
        ) : null}
      </div>
    </div>
  );
}
