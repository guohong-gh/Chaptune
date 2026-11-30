import { useEffect, useRef, type RefObject } from "react";

const FOCUSABLE_SELECTOR = [
  "a[href]",
  "button:not([disabled])",
  "textarea:not([disabled])",
  "input:not([disabled])",
  "select:not([disabled])",
  '[tabindex]:not([tabindex="-1"])',
].join(",");

/**
 * 对话框焦点陷阱：打开时把焦点收进容器，Tab/Shift+Tab 在容器内首尾回绕，
 * Esc 触发关闭，卸载时把焦点还给打开前的元素。
 *
 * 背景没有改成 `inert`——Tauri 的应用外壳里没有第二层可交互页面，
 * 焦点循环就足以挡住 Tab 逃逸，改动面也更小。
 */
export function useFocusTrap<T extends HTMLElement>(
  containerRef: RefObject<T | null>,
  onEscape?: () => void,
) {
  // 用 ref 存回调，避免调用方每次渲染传新箭头函数时反复重建事件监听与焦点。
  const escapeRef = useRef(onEscape);
  escapeRef.current = onEscape;

  useEffect(() => {
    const container = containerRef.current;
    if (!container) {
      return;
    }
    // 闭包里要用非空引用：TS 不会把上面的收窄带进 handleKeyDown。
    const root: HTMLElement = container;

    const restoreTo =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const focusables = () =>
      Array.from(root.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR));

    if (!root.contains(document.activeElement)) {
      (focusables()[0] ?? root).focus();
    }

    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        event.preventDefault();
        escapeRef.current?.();
        return;
      }
      if (event.key !== "Tab") {
        return;
      }
      const items = focusables();
      if (items.length === 0) {
        event.preventDefault();
        root.focus();
        return;
      }
      const first = items[0];
      const last = items[items.length - 1];
      const active = document.activeElement;
      if (event.shiftKey) {
        if (active === first || !root.contains(active)) {
          event.preventDefault();
          last.focus();
        }
        return;
      }
      if (active === last || !root.contains(active)) {
        event.preventDefault();
        first.focus();
      }
    }

    root.addEventListener("keydown", handleKeyDown);
    return () => {
      root.removeEventListener("keydown", handleKeyDown);
      restoreTo?.focus();
    };
  }, [containerRef]);
}
