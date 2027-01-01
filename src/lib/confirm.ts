/**
 * 危险操作二次确认助手：统一走浏览器/WebView 的 confirm 对话框，便于测试与替换。
 *
 * @author chiangyang
 */

/**
 * 弹出确认框询问用户是否执行危险操作。
 *
 * @param message 确认框提示文案
 * @returns 用户点击「确定」返回 true
 *
 * @author chiangyang
 */
export function confirmDanger(message: string): boolean {
  return window.confirm(message);
}
