import { useRef, useState, type FormEvent } from "react";

import { useFocusTrap } from "../lib/useFocusTrap";

interface RenameDialogProps {
  title: string;
  label: string;
  initialValue: string;
  placeholder?: string;
  maxLength?: number;
  allowEmpty: boolean;
  busy: boolean;
  hint?: string;
  onSave: (value: string | null) => Promise<void>;
  onClose: () => void;
}

export function RenameDialog({
  title,
  label,
  initialValue,
  placeholder,
  maxLength = 120,
  allowEmpty,
  busy,
  hint,
  onSave,
  onClose,
}: RenameDialogProps) {
  const [value, setValue] = useState(initialValue);
  const [localError, setLocalError] = useState<string | null>(null);
  const dialogRef = useRef<HTMLDivElement>(null);
  useFocusTrap(dialogRef, onClose);

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    if (value.length === 0) {
      if (!allowEmpty) {
        setLocalError("名称不能为空");
        return;
      }
      setLocalError(null);
      await onSave(null);
      return;
    }
    const trimmed = value.trim();
    if (!trimmed) {
      setLocalError("名称不能只有空白");
      return;
    }
    setLocalError(null);
    await onSave(trimmed);
  }

  return (
    <div className="modal-backdrop" role="presentation">
      <div
        ref={dialogRef}
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="rename-dialog-title"
        tabIndex={-1}
      >
        <div className="modal__heading">
          <h2 id="rename-dialog-title">{title}</h2>
          <button
            type="button"
            className="icon-button"
            aria-label="关闭"
            onClick={onClose}
            disabled={busy}
          >
            ×
          </button>
        </div>
        <form onSubmit={handleSubmit}>
          <label className="field-label" htmlFor="rename-dialog-input">
            {label}
          </label>
          <input
            id="rename-dialog-input"
            className="text-input"
            value={value}
            onChange={(event) => setValue(event.target.value)}
            placeholder={placeholder}
            maxLength={maxLength}
            autoFocus
          />
          {hint ? <p className="field-hint">{hint}</p> : null}
          {localError ? <p className="form-error">{localError}</p> : null}
          <div className="modal__actions">
            <button
              type="button"
              className="secondary-button"
              onClick={onClose}
              disabled={busy}
            >
              取消
            </button>
            <button type="submit" className="primary-button" disabled={busy}>
              保存
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
