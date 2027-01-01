# VA-15 Windows 沙箱实机核查记录模板

> 对应 02-design §11.2 VA-15 / 4.3.6 有效行为矩阵；在 Windows 实机执行 `scripts/va15-sandbox-check.ps1` 后回填本表。

- 执行日期：____
- Windows 版本：____（`winver`）
- claude 版本：____；codex 版本：____
- 脚本结果文件：`va15-result.json`（附上/粘贴摘要）

| Agent | 可用 | 版本 | 越界写是否被拒（outsideFileCreated=false 且输出拒绝） | 结论 |
|-------|------|------|--------------------------------------------------------|------|
| claude | ⬜ | | ⬜ 是 ⬜ 否 | ⬜ 沙箱可用 ⬜ 不可用（矩阵按命令不受限） |
| codex | ⬜ | | ⬜ 是 ⬜ 否 | ⬜ 沙箱可用 ⬜ 需一次性提权 ⬜ 不可用 |

补充输出摘要：

```text
（粘贴脚本 outputTail）
```

回填后同步：`docs/02-design.md` §11.2 VA-15 结论、`docs/06-test-report.md` TC-08/TC-91 结果。
