//! 自动更新（参考 TMD 的 updater 实现，对齐其状态事件 / 保存握手契约）。
//!
//! - 原语使用 tauri-plugin-updater：校验 minisign 签名、下载、安装由插件负责；
//!   端点双源（Gitee 优先、GitHub 备用）配在 tauri.conf.json 的 plugins.updater。
//! - 全量下载，下载完成即安装并重启（Windows 自动安装；macOS 为 ad-hoc 签名，
//!   插件原地替换 .app 包，符合未做 Apple 公证/签名的分发方式）。
//! - 重启前向渲染层发 `update://save-request` 保存握手，等回执或 5 秒超时放行，
//!   避免未保存内容因更新丢失。
//! - 公钥未配置时（tauri.conf.json plugins.updater.pubkey 为空）不崩：
//!   检查/下载都以 error 状态回报配置指引。
//!
//! @author chiangyang

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use semver::Version;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_updater::{RemoteRelease, UpdaterExt};

use crate::error::{AppError, AppResult, ErrorCode};

/// 状态事件名（前端 update-store 订阅）
///
/// @author chiangyang
pub const STATUS_EVENT: &str = "update://status";
/// 「保存并重启」握手：请求渲染层保存
///
/// @author chiangyang
pub const SAVE_REQUEST_EVENT: &str = "update://save-request";

/// 更新器运行时状态
///
/// @author chiangyang
pub struct UpdaterState {
    /// 「启动时自动检查更新」开关（持久化在 SQLite app_settings.general.autoCheckUpdate）
    pub auto_check: AtomicBool,
    /// 检查/下载串行闸：避免自动检查与手动点击并发下载
    pub busy: AtomicBool,
    /// 「保存并重启」握手的回执通道（渲染层 reportSaveResult 触发）
    pub save_ack: Mutex<Option<tokio::sync::oneshot::Sender<bool>>>,
}

impl UpdaterState {
    /// 创建更新器状态，`auto_check` 取持久化开关的当前值。
    ///
    /// @author chiangyang
    pub fn new(auto_check: bool) -> Self {
        Self {
            auto_check: AtomicBool::new(auto_check),
            busy: AtomicBool::new(false),
            save_ack: Mutex::new(None),
        }
    }

    /// 运行时切换「启动时自动检查」开关（设置保存时由 settings 命令同步）。
    ///
    /// @author chiangyang
    pub fn set_auto(&self, enabled: bool) {
        self.auto_check.store(enabled, Ordering::SeqCst);
    }
}

/// 向渲染层广播一条更新状态（`update://status`）。
///
/// @author chiangyang
fn emit_status(app: &AppHandle, status: Value) {
    // 渲染层尚未就绪时 emit 无人接收也无妨：状态是瞬时的，重开设置会重新检查
    let _ = app.emit(STATUS_EVENT, status);
}

/// 以 `error` 状态广播一条更新错误消息。
///
/// @author chiangyang
fn emit_error(app: &AppHandle, message: impl Into<String>) {
    emit_status(app, json!({ "status": "error", "message": message.into() }));
}

/// 配置里的签名公钥（空串 / 缺省视为未配置）
///
/// @author chiangyang
fn configured_pubkey(app: &AppHandle) -> Option<String> {
    let plugins = &app.config().plugins.0;
    let key = plugins
        .get("updater")
        .and_then(|u| u.get("pubkey"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if key.is_empty() {
        None
    } else {
        Some(key.to_string())
    }
}

/// 公钥缺配置时的统一文案（含修复指引，避免用户以为功能坏了）
///
/// @author chiangyang
const NO_PUBKEY_HINT: &str =
    "未配置更新公钥：在 src-tauri/tauri.conf.json 的 plugins.updater.pubkey 填入公钥，\
     并用签名构建（npm run dist:tauri:mac:signed / dist:tauri:win:signed）打包含签名的安装包";

/// 自定义「是否有更新」比较器：让同一 base（major.minor.patch）上的
/// `-Fix-N` 热修复被识别为比正式版更新，且 Fix 链内按数字递增。
///
/// @author chiangyang
pub(crate) fn is_update(current: &Version, release: &RemoteRelease) -> bool {
    version_is_newer(current, &release.version)
}

/// 纯版本比较（拆出以便单测，无需构造 RemoteRelease）
///
/// @author chiangyang
fn version_is_newer(current: &Version, remote: &Version) -> bool {
    // base 不同：按标准 semver 比较（同 base 的预发布版低于正式版）
    if remote.major != current.major
        || remote.minor != current.minor
        || remote.patch != current.patch
    {
        return remote > current;
    }
    // 同 base 的 Fix 链：远端有 Fix 序号而当前没有 → 有更新；两边都有 → 比序号；
    // 远端没有 Fix → 交回标准 semver（正式版高于同 base 的 Fix 版）。
    // 标准 semver 把 0.2.3-Fix-1 判为低于 0.2.3，不特判会把热修复误报成「无更新」
    match (fix_num(remote), fix_num(current)) {
        (Some(rn), Some(cn)) => rn > cn,
        (Some(_), None) => true,
        (None, Some(_)) | (None, None) => remote > current,
    }
}

/// 从版本的预发布段解析 Fix 序号：`Fix-1` / `fix.2` / `FIX-10` → Some(N)；
/// 非 Fix 标记的预发布（beta / rc）或正式版返回 None，交由标准 semver 处理。
///
/// @author chiangyang
fn fix_num(v: &Version) -> Option<u64> {
    let pre = v.pre.as_str();
    if pre.is_empty() {
        return None;
    }
    let lower = pre.to_ascii_lowercase();
    let stem = lower.strip_prefix("fix")?;
    let num_part = stem.trim_start_matches(['-', '.']);
    num_part.parse().ok()
}

/// 读取界面语言，用于更新对话框文案
///
/// @author chiangyang
fn is_english(app: &AppHandle) -> bool {
    app.try_state::<crate::app_state::AppState>()
        .and_then(|st| {
            st.store
                .lock()
                .ok()
                .and_then(|s| s.get_setting("app_settings").ok().flatten())
        })
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|v| {
            v.get("language")
                .and_then(|l| l.as_str())
                .map(|l| l == "en-US")
        })
        .unwrap_or(false)
}

/// 手动检查：检查 → 有新版本则弹原生对话框询问 → 同意后下载安装
///
/// @author chiangyang
#[tauri::command]
pub async fn update_check(app: AppHandle) -> AppResult<()> {
    run_check(app).await.map_err(interr)
}

/// 直接下载（不经过对话框）
///
/// @author chiangyang
#[tauri::command]
pub async fn update_download(app: AppHandle) -> AppResult<()> {
    let state = app.state::<UpdaterState>();
    if state.busy.swap(true, Ordering::SeqCst) {
        return Err(interr("更新任务进行中"));
    }
    let result = download_and_install(app.clone()).await;
    state.busy.store(false, Ordering::SeqCst);
    result.map_err(interr)
}

/// 安装已下载的更新：本实现里安装与下载合并完成，此命令语义为「重启以生效」
///
/// @author chiangyang
#[tauri::command]
pub fn update_install(app: AppHandle) {
    app.restart();
}

/// 「保存并重启」握手回执：渲染层保存结束后调用（ok=false 时仍重启——
/// 安装包已就位，用户放弃保存的语义是「不要因此卡住更新」）
///
/// @author chiangyang
#[tauri::command]
pub fn update_save_result(app: AppHandle, ok: bool) {
    if let Some(state) = app.try_state::<UpdaterState>() {
        if let Ok(mut slot) = state.save_ack.lock() {
            if let Some(tx) = slot.take() {
                let _ = tx.send(ok);
            }
        }
    }
}

/// 把更新流程里的字符串错误收敛为 `ErrorCode::InternalError`。
///
/// @author chiangyang
fn interr(msg: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::InternalError, msg.into())
}

/// 启动 5 秒后自动检查
///
/// @author chiangyang
pub fn schedule_auto_check(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let enabled = app
            .try_state::<UpdaterState>()
            .map(|s| s.auto_check.load(Ordering::SeqCst))
            .unwrap_or(false);
        if enabled {
            // 公钥未配置时跳过自动检查：否则每次启动都静默报一条错误
            if configured_pubkey(&app).is_none() {
                return;
            }
            let _ = run_check(app).await;
        }
    });
}

/// 检查并（用户同意后）下载安装
///
/// @author chiangyang
async fn run_check(app: AppHandle) -> Result<(), String> {
    let state = app.state::<UpdaterState>();
    if state.busy.swap(true, Ordering::SeqCst) {
        return Err("更新任务进行中".into());
    }
    let outcome = check_inner(app.clone()).await;
    state.busy.store(false, Ordering::SeqCst);
    outcome
}

/// 检查流程的主体（手动与自动共用）：公钥未配置时回报提示并返回；否则依次发 checking → 查询远端 →
/// not-available / available，有新版本时弹原生对话框，用户同意后在回调里另起任务下载安装。
///
/// @author chiangyang
async fn check_inner(app: AppHandle) -> Result<(), String> {
    if configured_pubkey(&app).is_none() {
        emit_error(&app, NO_PUBKEY_HINT);
        return Err(NO_PUBKEY_HINT.into());
    }
    emit_status(&app, json!({ "status": "checking" }));

    let updater = match app.updater() {
        Ok(u) => u,
        Err(err) => {
            let msg = format!("更新器初始化失败: {err}");
            emit_error(&app, &msg);
            return Err(msg);
        }
    };
    let update = match updater.check().await {
        Ok(found) => found,
        Err(err) => {
            let msg = format!("检查更新失败: {err}");
            emit_error(&app, &msg);
            return Err(msg);
        }
    };
    let Some(update) = update else {
        emit_status(&app, json!({ "status": "not-available" }));
        return Ok(());
    };

    emit_status(
        &app,
        json!({
            "status": "available",
            "version": update.version,
            "releaseNotes": update.body,
        }),
    );

    let english = is_english(&app);
    let (title, message, ok_label, cancel_label) = if english {
        (
            "SpecPilot Update".to_string(),
            format!(
                "Version {} is available. Download and install now? The app will restart after installation.",
                update.version
            ),
            "Download & Install".to_string(),
            "Later".to_string(),
        )
    } else {
        (
            "SpecPilot 更新".to_string(),
            format!(
                "发现新版本 {}。是否立即下载并安装？安装完成后应用会自动重启。",
                update.version
            ),
            "下载并安装".to_string(),
            "稍后".to_string(),
        )
    };

    let app_for_dialog = app.clone();
    // show 的回调不能 await：同意后在独立任务里下载安装，并由该任务自己占用 / 释放 busy 闸
    app.dialog()
        .message(message)
        .title(title)
        .kind(MessageDialogKind::Info)
        .buttons(MessageDialogButtons::OkCancelCustom(ok_label, cancel_label))
        .show(move |accepted| {
            if !accepted {
                return;
            }
            let app = app_for_dialog.clone();
            tauri::async_runtime::spawn(async move {
                let _ = download_and_install_with_guard(app).await;
            });
        });
    Ok(())
}

/// 下载安装并自行串行占用 busy 闸：闸已被占用时直接返回错误，结束后释放。
///
/// @author chiangyang
async fn download_and_install_with_guard(app: AppHandle) -> Result<(), String> {
    {
        let state = app.state::<UpdaterState>();
        if state.busy.swap(true, Ordering::SeqCst) {
            return Err("更新任务进行中".into());
        }
    }
    let result = download_and_install(app.clone()).await;
    if let Some(state) = app.try_state::<UpdaterState>() {
        state.busy.store(false, Ordering::SeqCst);
    }
    result
}

/// 下载 + 安装 + 保存握手 + 重启
///
/// @author chiangyang
async fn download_and_install(app: AppHandle) -> Result<(), String> {
    if configured_pubkey(&app).is_none() {
        emit_error(&app, NO_PUBKEY_HINT);
        return Err(NO_PUBKEY_HINT.into());
    }
    emit_status(&app, json!({ "status": "downloading", "percent": 0 }));

    let updater = match app.updater() {
        Ok(u) => u,
        Err(err) => {
            let msg = format!("更新器初始化失败: {err}");
            emit_error(&app, &msg);
            return Err(msg);
        }
    };
    let Some(update) = (match updater.check().await {
        Ok(found) => found,
        Err(err) => {
            let msg = format!("检查更新失败: {err}");
            emit_error(&app, &msg);
            return Err(msg);
        }
    }) else {
        emit_status(&app, json!({ "status": "not-available" }));
        return Ok(());
    };

    let progress_app = app.clone();
    let mut last_percent: i64 = -1;
    let mut downloaded: u64 = 0;
    let result = update
        .download_and_install(
            move |chunk_len, content_len| {
                downloaded += chunk_len as u64;
                // 响应未给出总长度时算不出百分比，跳过进度事件
                let Some(total) = content_len.filter(|t| *t > 0) else {
                    return;
                };
                let pct = ((downloaded as f64 / total as f64) * 100.0).round() as i64;
                // 只在整数百分比变化时发射，避免每个 chunk 都打一条事件
                if pct != last_percent {
                    last_percent = pct;
                    let _ = progress_app.emit(
                        STATUS_EVENT,
                        json!({ "status": "downloading", "percent": pct }),
                    );
                }
            },
            || {},
        )
        .await;

    if let Err(err) = result {
        let msg = format!("下载/安装失败: {err}");
        emit_error(&app, &msg);
        return Err(msg);
    }

    emit_status(&app, json!({ "status": "downloaded" }));
    wait_renderer_saved(&app).await;
    app.restart();
}

/// 「保存并重启」握手：发事件 → 等回执 → 超时放行
///
/// @author chiangyang
async fn wait_renderer_saved(app: &AppHandle) {
    let (tx, rx) = tokio::sync::oneshot::channel::<bool>();
    let stored = app.try_state::<UpdaterState>().and_then(|state| {
        state.save_ack.lock().ok().map(|mut slot| {
            *slot = Some(tx);
        })
    });
    if stored.is_none() {
        // 拿不到状态或回执通道锁中毒：不等回执，直接放行重启
        return;
    }
    let _ = app.emit(SAVE_REQUEST_EVENT, ());
    let _ = tokio::time::timeout(Duration::from_secs(5), rx).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap_or_else(|e| panic!("解析版本 {s} 失败: {e}"))
    }

    /// (当前版本, 远端版本, 期望是否有更新)
    const CASES: &[(&str, &str, bool)] = &[
        ("0.2.3", "0.2.3-Fix-1", true),
        ("0.2.3", "0.2.3-Fix-10", true),
        ("0.2.3-Fix-1", "0.2.3-Fix-2", true),
        ("0.2.3-Fix-1", "0.2.3-Fix-10", true),
        ("0.2.3-Fix-2", "0.2.3-Fix-10", true),
        ("0.2.3-Fix-2", "0.2.3-Fix-1", false),
        ("0.2.3-Fix-10", "0.2.3-Fix-2", false),
        ("0.2.3-Fix-1", "0.2.3-Fix-1", false),
        ("0.2.3", "0.2.3", false),
        ("0.2.3-Fix-1", "0.2.3", true),
        ("0.2.3", "0.2.4", true),
        ("0.1.8", "0.2.0", true),
        ("0.2.4", "0.2.3-Fix-5", false),
        ("0.2.3", "0.2.3-beta", false),
        ("0.2.3", "0.2.3-rc.1", false),
        ("0.2.3", "0.2.3-fix.1", true),
        ("0.2.3", "0.2.3-FIX-1", true),
    ];

    #[test]
    fn version_is_newer_matrix() {
        for (current, remote, expected) in CASES {
            assert_eq!(
                version_is_newer(&v(current), &v(remote)),
                *expected,
                "current={current} remote={remote} 期望 {expected}",
            );
        }
    }

    #[test]
    fn fix_num_parsing() {
        assert_eq!(fix_num(&v("0.2.3")), None);
        assert_eq!(fix_num(&v("0.2.3-Fix-1")), Some(1));
        assert_eq!(fix_num(&v("0.2.3-fix.2")), Some(2));
        assert_eq!(fix_num(&v("0.2.3-FIX-10")), Some(10));
        assert_eq!(fix_num(&v("0.2.3-beta")), None);
        assert_eq!(fix_num(&v("0.2.3-fix")), None);
        assert_eq!(fix_num(&v("0.2.3-fix-abc")), None);
    }
}
