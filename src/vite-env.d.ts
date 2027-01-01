/**
 * Vite 环境类型声明：引入 `vite/client` 类型，并声明由构建注入的 `__APP_VERSION__` 全局常量。
 *
 * @author chiangyang
 */
/// <reference types="vite/client" />

/**
 * 由 vite.config.ts 注入，来源 package.json 的 version。
 *
 * @author chiangyang
 */
declare const __APP_VERSION__: string;
