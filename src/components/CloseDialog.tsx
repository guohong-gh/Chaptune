import { useState } from "react";

import type { CloseAction } from "../types";

interface CloseDialogProps {
  onChoose: (action: CloseAction, remember: boolean) => void;
  onCancel: () => void;
}

export function CloseDialog({ onChoose, onCancel }: CloseDialogProps) {
  const [remember, setRemember] = useState(false);

  return (
    <div className="modal-backdrop" role="presentation">
      <div
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="close-dialog-title"
      >
        <div className="modal__heading">
          <h2 id="close-dialog-title">关闭聆章</h2>
          <button
            type="button"
            className="icon-button"
            aria-label="关闭"
            onClick={onCancel}
          >
            ×
          </button>
        </div>
        <p className="modal__subtitle">
          收进托盘后音乐不中断，随时从托盘图标恢复；退出程序会结束本次播放。
        </p>
        <label className="switch-row">
          <input
            type="checkbox"
            checked={remember}
            onChange={(event) => setRemember(event.target.checked)}
          />
          <span>记住我的选择（之后按同样方式关闭）</span>
        </label>
        <div className="modal__actions">
          <button type="button" className="button button--ghost" onClick={onCancel}>
            取消
          </button>
          <button
            type="button"
            className="button button--danger-ghost"
            onClick={() => onChoose("quit", remember)}
          >
            退出程序
          </button>
          <button
            type="button"
            className="button button--accent"
            onClick={() => onChoose("tray", remember)}
          >
            收进托盘
          </button>
        </div>
      </div>
    </div>
  );
}
