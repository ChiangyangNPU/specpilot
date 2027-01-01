# SpecPilot 多远程仓库同步指南

> 版本：1.0　作者：chiangyang　更新：2027-01-01
> 相关文档：[打包发布](打包发布.md)（CI 发布流程依赖双远程配置）

## 1. 概述

SpecPilot 代码同时托管在 **Gitee** 和 **GitHub** 两个远程仓库，本地分支统一为 `master`，分别推送为两个平台的分支名：

| 远程名 | 地址 | 协议 | 推送目标分支 |
|--------|------|------|--------------|
| `gitee` | `https://gitee.com/ChiangyangNPU/specpilot.git` | HTTPS | `master` |
| `github` | `git@github.com:ChiangyangNPU/specpilot.git` | SSH | `main` |

> 本地分支统一为 `master`，不需要改名。推送时通过 refspec 完成映射：
> Gitee 推 `master`，GitHub 推 `master:main`（本地 `master` → 远程 `main`）。

## 2. 远程配置

### 2.1 全新克隆后的初始化（重装/换机必看）

`git clone` 后默认只有 `origin` 一个远程，需要对齐为 `gitee` / `github` 两个：

```bash
# 1. 先看克隆自哪个平台（决定 origin 的去留）
git remote -v
#    克隆自 Gitee：origin 指向 gitee 地址 → 直接改名
#    克隆自 GitHub：origin 指向 github 地址 → 保留 origin 当 github，另加 gitee

# 2. 处理 origin
#    若克隆自 Gitee：
git remote rename origin gitee
#    若克隆自 GitHub（origin 已是 github 地址，按需改名）：
# git remote rename origin github

# 3. 添加另一个远程（克隆自 Gitee 时只需这步）
git remote add github git@github.com:ChiangyangNPU/specpilot.git
# git remote add gitee  https://gitee.com/ChiangyangNPU/specpilot.git   # 克隆自 GitHub 时

# 4. 核对最终结果，应有两行
git remote -v
```

> 若误配重复远程，用 `git remote remove <名字>` 删除后重来。
> 重新克隆后 git 别名（alias）不会带过来，需重新配置 `pushall`（见 §3）。

### 2.2 从零添加（本仓库当前配置基准）

```bash
git remote add gitee  https://gitee.com/ChiangyangNPU/specpilot.git
git remote add github git@github.com:ChiangyangNPU/specpilot.git

# 核对
git remote -v
```

### 认证方式

| 远程 | 认证方式 | 说明 |
|------|----------|------|
| `gitee` | HTTPS + 系统凭据管理 | 首次推送输入 Gitee 账号凭据，之后由系统凭据库保存 |
| `github` | SSH（`id_ed25519`） | 公钥已注册在 GitHub 账户；`ssh -T git@github.com` 输出 `Hi ChiangyangNPU!` 即正常 |

## 3. 日常用法（单推送 / 双推送）

| 命令 | 作用 |
|------|------|
| `git push gitee master` | **单推送**：只推 Gitee（`master`） |
| `git push github master:main` | **单推送**：只推 GitHub（本地 `master` → 远程 `main`） |
| `git pushall` | **双推送**：一键同时推两个仓库 |
| `git pushgitee` | 双推送配置的等价单推 Gitee 别名 |
| `git pushgithub` | 双推送配置的等价单推 GitHub 别名 |
| `git push gitee master --force-with-lease && git push github master:main --force-with-lease` | **强制双推送**（仅在确需重写历史时使用，优先 `--force-with-lease`） |

> 注意：Git 默认 `push.default=simple`，要求本地/远程分支同名才允许裸 `git push github`。
> 因 GitHub 侧分支名为 `main`（与本地 `master` 不同），单推 GitHub 必须带 `master:main` 映射。

### 分支映射原理（refspec）

`pushall` 别名 = 两条 push 串联：

```bash
git push gitee master && git push github master:main
```

| 写法 | refspec 含义 | 实际推送 |
|------|-------------|---------|
| `master` | `master:master` 的简写 | 本地 `master` → Gitee `master` |
| `master:main` | 冒号前是本地分支，冒号后是远程分支 | 本地 `master` → GitHub `main` |

> 记忆口诀：**冒号前是本地，冒号后是远程**。
> 两边分支同名时可简写；不同名时（GitHub 侧叫 `main`）必须写全 `master:main`。
> 本项目 Gitee 侧叫 `master`、GitHub 侧叫 `main`，所以只有 GitHub 那条带映射。

### 别名配置（本地 git config，不随仓库分发）

```bash
git config alias.pushall '!git push gitee master && git push github master:main'
git config alias.pushgitee '!git push gitee master'
git config alias.pushgithub '!git push github master:main'
```

- `git pushall`：`git push gitee master` 成功后才继续推 GitHub（`&&` 串联）。
- 两处均为 `Everything up-to-date` 即表示两边已同步。
- 只改了一个平台/网络只通一个平台时用单推送命令，避免另一个失败卡住。

### 提交前门禁（pre-commit hook）

仓库内 `.githooks/pre-commit` 在提交前执行与 CI 对齐的轻量检查：
- 暂存区有 `src-tauri/**/*.rs` 改动 → `cargo fmt --manifest-path src-tauri/Cargo.toml --check`
- 暂存区有前端/脚本改动（`.ts/.tsx/.mjs/.json` 等）→ `npx tsc --noEmit`

启用（`npm install` 的 `prepare` 脚本会自动执行）：

```bash
git config core.hooksPath .githooks
```

跳过检查：`git commit --no-verify`（不建议；CI 仍会跑 fmt/clippy/tsc）。

## 4. 首次推送（参考步骤，等确认后再执行）

```bash
# 1. 初始提交（确认所有文件后）
git add -A
git commit -m "chore: initial commit"

# 2. 推 Gitee（master）
git push -u gitee master

# 3. 推 GitHub（本地 master → 远程 main）
git push -u github master:main
```

之后日常同步即可使用 `git pushall`。

## 5. 常见问题排查

### 5.1 GitHub 认证失败

症状：`fatal: Authentication failed for 'https://github.com/...'`

解决：改用 SSH 认证（本机 `id_ed25519` 已注册 GitHub）：

```bash
git remote set-url github git@github.com:ChiangyangNPU/specpilot.git
ssh -T git@github.com   # 输出 "Hi ChiangyangNPU!" 即认证成功
```

### 5.2 GitHub 分支映射错误

症状：`error: src refspec master does not match any` 或推到了错误分支。

检查本地分支是否为 `master`（`git branch --show-current`），确认使用 `git push github master:main`；不要省略 `:main`。

### 5.3 国内网络无法访问 GitHub

症状：`Failed to connect to github.com port 443` / SSH 超时。

解决：开启代理/VPN 后为 git 配置代理（按本机代理端口调整）：

```bash
git config --global http.proxy http://127.0.0.1:7890
# 无需代理时移除：
# git config --global --unset http.proxy
```

SSH 通道同样受网络影响，必要时在 `~/.ssh/config` 中添加：

```
Host github.com
  HostName ssh.github.com
  Port 443
```

### 5.4 GitHub 大文件超限（100MB）

GitHub 拒绝超过 100MB 的文件（且扫描全部历史），Gitee 仅警告。构建产物目录（`dist/`、`target/`、`node_modules/`、`.release-notes.md`）已在 `.gitignore`；不要把安装包、私钥或本地数据库提交进仓库。

### 5.5 发版后 Gitee master 领先本地（分叉）

`release.yml` 的发布 job 会向 Gitee `master` 推送一个 `releases/latest.json` 元数据提交，导致 Gitee 远端领先本地。下次 `git pushall` 前先合并：

```bash
git pull gitee master --no-rebase
git pushall
```

> 更新元数据提交只改 `releases/latest.json`，merge 冲突时保留远端最新版本即可。

---

> **版本历史**
>
> - 2027-01-01　初版（SpecPilot：Gitee master / GitHub main 双推送、单推送命令、pre-commit 门禁与发版元数据分叉说明）
