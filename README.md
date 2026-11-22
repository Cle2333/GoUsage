# OpenCode Go 额度悬浮监视器

读取 OpenCode Go 的额度数据，在桌面右下角显示一个可拖动、可缩放的悬浮卡片，并常驻系统托盘。
用 **Tauri 2 + 原生 TypeScript** 实现，支持 macOS 与 Windows。

## 功能

- 显示 5 小时、本周、本月的已用百分比、进度条和重置倒计时。
- 按 15 秒到 5 分钟的间隔自动刷新，也可手动刷新。
- 拖动顶部标题栏移动窗口，拖动四边或四角缩放窗口。
- 尺寸限制为 330×226 到 640×360，缩放时文字、倒计时和进度条不会重叠。
- 记住窗口位置和尺寸。
- 支持窗口不透明度、开机启动和托盘菜单。
- **默认不置顶**，需要时可在设置里开启「始终显示在最上层」。
- API Key 只保存在本机，明文存于设置目录，文件权限 0600（仅当前用户可读）。

## 数据来源

额度来自 OpenCode 控制台接口：

```text
GET https://opencode.ai/console/api/go/status
Authorization: Bearer <API Key>
```

接口中的金额单位是 microcents，`100,000,000 microcents = 1 USD`。
请求由 Rust 侧发出，Key 不会进入前端页面。

## Key 读取顺序

1. 本机保存的 Key。
2. 环境变量 `OPENCODE_GO_API_KEY`。
3. CC Switch 数据库 `~/.cc-switch/cc-switch.db` 中的 OpenCode 配置。

设置窗口只显示 Key 的来源，不会回显明文。输入框留空保存时会保留已保存的 Key；自动发现成功时也可以直接留空保存。要删除本机保存的 Key，请使用「清除已保存的 Key」按钮，保存后生效。

## 运行

需要 Node 18+ 与 Rust 1.77+。

```bash
npm install
npm run tauri dev
```

首次运行 `tauri dev` 时会编译 Rust 依赖，需要几分钟。

### 无 Key 时查看界面

没有 API Key 时可以用假数据在浏览器里调样式：

```bash
VITE_MOCK=1 npm run dev
# 打开 http://localhost:1420/
```

mock 数据只在开发模式动态加载，不会进入生产构建。

### 构建安装包

```bash
npm run tauri build
```

产物在 `src-tauri/target/release/bundle/`：

- macOS：`macos/OpenCode Go Monitor.app`、`dmg/`
- Windows：`msi/`、`nsis/`
- Linux：`appimage/`、`deb/`

### 自动发布

打 tag 会触发 `.github/workflows/release.yml`，在 macOS（arm64 + x64）、Windows、Linux 上并行构建，并创建 draft release：

```bash
git tag v1.0.0
git push origin v1.0.0
```

工作流先跑测试（`cargo test` + `vitest` + `tsc`），失败就不打包。

## 操作

- 拖动顶部标题栏：移动窗口。
- 拖动窗口边缘或角落：调整大小。
- 右上角滑杆图标：打开设置。
- 右上角减号：隐藏到托盘。
- 右下角环形箭头：立即刷新。
- 双击托盘图标：显示或隐藏窗口。
- 托盘右键菜单：刷新、设置、退出。

## 设置与隐私

设置文件位置：

```text
macOS   ~/Library/Application Support/ai.opencode.gomonitor/settings.json
Windows %APPDATA%\OpenCodeGoMonitor\settings.json
```

Key 明文存在设置目录下的 `api-key.txt`，权限 `0600`（仅当前用户可读写）。它不写入 `settings.json`、不进日志、不进前端。数据请求只发送到 `opencode.ai`。

之所以不用 macOS 钥匙串：钥匙串会在每次访问时弹授权框，无人应答就永久阻塞，把整个 UI 冻死。这个 Key 只是额度查询凭证，明文 + 0600 的取舍更符合实际使用。

如果设置文件损坏，程序会在启动时提示，并把原文件备份为同目录下的 `settings.json.corrupt-时间戳`，然后使用默认设置启动。

## 测试

```bash
# 后端：解析、HTTP 状态映射、Key 解析、设置读写、窗口几何（50 个用例）
cd src-tauri && cargo test

# 前端：展示格式化（19 个断言）
npm test

# 类型检查
npm run build
```

## 项目结构

```text
src/                     前端（原生 TypeScript + Vite，双入口）
  main.ts                主卡片：刷新循环、拖动、缩放
  settings.ts            设置窗口
  lib/backend.ts         命令的类型化封装
  lib/format.ts          百分比 / 倒计时 / 金额格式化
  ui/card.ts             卡片结构与渲染
src-tauri/src/           Rust 后端
  parser.rs              响应解析与金额换算
  client.rs              HTTP 请求与状态码映射
  apikey.rs              Key 解析顺序
  ccswitch.rs            读 CC Switch 的 SQLite 库
  settings.rs            设置读写与损坏备份
  secret.rs              API Key 的本地文件存储
  window_state.rs        窗口位置恢复与尺寸夹取
  commands.rs            暴露给前端的命令
scripts/make-icons.py    生成应用图标与托盘图标
```

原 .NET 8 + WPF 实现保留在 `dotnet-wpf` 分支，master 不含 C# 代码：

```bash
git show dotnet-wpf:README.md          # 旧版说明
git log --oneline dotnet-wpf           # 旧版历史
```

## 已知限制

- 需要能访问 `opencode.ai`；被代理或防火墙拦截时卡片会显示连接失败。
- 额度接口由 OpenCode 提供，字段或地址变化后需要同步调整 `parser.rs`。
- **不迁移旧版的 DPAPI 密文**：原版把加密 Key 存在 `settings.json` 的 `protectedApiKey` 字段里，新版不读取该字段。Key 会从环境变量或 CC Switch 自动找回；否则需在设置里重填一次。
- Windows 侧代码未在 Windows 上编译验证过（开发环境为 macOS），首次在 Windows 构建时如遇依赖版本问题需微调。
- 窗口不透明度通过根元素 CSS 实现，视觉结果与原版 `Window.Opacity` 一致，但技术上不是同一个 API。
- `npm run tauri dev` 下无法注册开机启动项（没有打包的 app bundle），构建成应用后才生效。
