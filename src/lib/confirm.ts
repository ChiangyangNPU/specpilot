// 危险操作二次确认助手：统一走浏览器/WebView 的 confirm 对话框，便于测试与替换。
export function confirmDanger(message: string): boolean {
  return window.confirm(message);
}
