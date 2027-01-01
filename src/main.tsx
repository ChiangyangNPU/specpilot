import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./styles/tokens.css";

// 平台类：自绘标题栏据此决定 macOS 红绿灯留白 / Windows 自绘窗口按钮
const isMac = /Mac/i.test(navigator.userAgent);
document.documentElement.classList.add(isMac ? "platform-mac" : "platform-win");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
