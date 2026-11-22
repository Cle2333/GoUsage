# 开发约束

## 构建与测试

```bash
cd src-tauri && cargo test      # 后端 50 个用例
npm test                        # 前端格式化断言
npm run build                   # tsc 类型检查 + vite 构建
npm run tauri dev               # 跑应用
```

- Rust 工具链装了但不在默认 PATH，命令前加 `export PATH="$HOME/.cargo/bin:$PATH"`。
- 国内网络下 rustup 与 cargo 需要走镜像（USTC / rsproxy），否则 `static.rust-lang.org` 只有几百字节每秒。
- `cargo test` 要能重复跑：测试不能复用生产钥匙串条目（`OpenCodeGoMonitor` / `api-key`），否则会删掉用户真实保存的 Key。用 `OpenCodeGoMonitor-tests` 之类的独立条目（`SecretStore::with_names`）。
- 测试前先确认没有已安装版本在后台运行（`~/Applications/OpenCode Go Monitor.app --minimized`）。单实例插件会让新进程立即退出，看起来像启动失败。
- `npm run icons` 会同时写 `assets/tray.png` 和 `src-tauri/icons/tray.png`，不要手工复制。

## 窗口尺寸

最小 `330×226`，最大 `640×360`。**四个尺寸值必须三处同步**：

1. `src-tauri/tauri.conf.json` 的 `minWidth` / `minHeight` / `maxWidth` / `maxHeight`
2. `src-tauri/src/window_state.rs` 的 `MIN_WINDOW_WIDTH` 等四个常量
3. `src/styles/app.css` 的 `--min-width` 等四个自定义属性

## 界面约束

- 图标一律用 `src/ui/icons.ts` 里的内联 SVG 路径（来自原 XAML 的 StreamGeometry）。**不要用图标字体**：缺字体时按钮会显示方框。
- 三组额度由 `src/ui/card.ts` 的同一个 `createMeter` 生成，不要在 HTML 里手写三段重复块。
- 额度标签行必须是三列网格：标签 `auto` / 倒计时 `1fr` 且 `text-overflow: ellipsis` / 百分比 `auto`。改成叠加布局后最小宽度会重叠。
- 每组「标签行 + 进度条」是 `flex: 1 1 0` 且 `min-height: 31px`，作为整体在剩余高度里等比伸缩。不要在父级拆成两个独立行。
- 进度条填充宽度取 `max(高度, 宽度 × 比例)`，保证极小比例也可见。
- 8 位十六进制颜色不能直接从 XAML 抄：XAML 是 `#AARRGGBB`，CSS 是 `#RRGGBBAA`。一律写 `rgba()`。

## 窗口行为

- 关闭主窗口 = 隐藏到托盘，不退出进程（`on_window_event` 里 `prevent_close`）。
- 退出只能走托盘菜单「退出」（`app.exit(0)`），或托盘创建失败时第一次关闭就真关。
- **`RunEvent::ExitRequested` 不能无条件 `prevent_exit()`**：`app.exit(code)` 也会触发这个事件（`code` 为 `Some`），无条件拦截会让托盘「退出」失效、进程杀不掉。规则是只在 `code.is_none()`（窗口全被销毁）时拦，见 `should_stay_resident` 和它的两个测试。
- macOS 用 `ActivationPolicy::Accessory` 隐藏 Dock 图标；Windows 用 `skipTaskbar`。
- 托盘图标在 macOS 用 `icons/tray.png` + `icon_as_template(true)`，图形必须是纯黑 + alpha。
- 托盘菜单顶部三行用量摘要由 `tray_summary.rs` 生成，文案必须与 `src/lib/format.ts` 逐字一致（同一份信息在两处展示，措辞不同会让用户以为是两个数）。`TrayIcon` 没有菜单 getter，句柄存在 `AppState.tray_summary_items` 里。
- **不要**在 `tauri.conf.json` 里再配 `app.trayIcon`：会和代码里的 `TrayIconBuilder` 重复创建。
- 窗口阴影用 CSS `box-shadow`，`tauri.conf.json` 里 `shadow: false`；原生矩形阴影配圆角卡片会露出直角。
- 窗口不透明度作用在 `.card` 的 CSS `opacity` 上（Tauri 没有 `set_opacity`）。
- 设置窗跟随主窗口的置顶状态，不要固定 `always_on_top(true)`，否则它会长期压在其他应用之上。
- 托盘创建失败时**不能只打日志**：主窗口 `skipTaskbar` + 关闭即隐藏会让进程彻底不可达。`AppState.tray_ready` 记录托盘状态，关闭处理器与 `hide_main_window` 都依赖它退化。
- 窗口几何要在 `onMoved`/`onResized` 里防抖保存。**不能用 `beforeunload`**：关闭走的是 `prevent_close` + `hide()`，页面不会卸载。

## 数据与密钥

- Key 读取顺序：系统凭据库 → `OPENCODE_GO_API_KEY` → CC Switch 数据库。
- 凭据库访问必须有超时 + 熔断：macOS 的钥匙串授权框无人应答时调用会永久阻塞，把整个 UI 一起冻住。`secret.rs` 每次访问限时 2 秒，连续 3 次失败后本次运行内直接跳过（`is_circuit_open`），退化为从环境变量 / CC Switch 找 Key。
- Key 明文只在 Rust 侧存在，永远不序列化给前端。`detect_key` 只回来源标签。
- 错误统一序列化为 `{ kind, message }`，中文文案只在 Rust 维护一份。
- 设置文件读取失败时必须先备份为 `settings.json.corrupt-时间戳`，再回退默认值；否则窗口位置自动保存会覆盖原文件。
- 保持 `100,000,000 microcents = 1 USD` 的换算和向下取整规则。
- 保存设置前必须先请求一次额度接口验证 Key，失败时一个字段都不写。
- 设置窗 Key 输入框留空必须保留已保存的 Key；清空只能走 `clear_api_key`。

## 前端

- 不要在模块顶层调用 `getCurrentWindow()` 等 Tauri API：浏览器里跑会直接抛错，页面白屏。放进函数里并 `catch`；需要无条件调用的地方先用 `isTauriRuntime()` 判断。
- 事件监听要在第一次 `await refresh()` **之前**注册。Tauri 事件不缓冲，放在 await 之后会漏掉启动期间的 `settings-changed` / `tray-refresh`。
- 进度条用百分比宽度（`max(x%, var(--bar-height))`），不要写死像素：窗口缩放时浏览器会自动重排。`usedFraction <= 0` 时必须设 `0%`，原实现就是直接 return 不画。
- 事件监听、命令调用失败都要 `catch`，保证非 Tauri 环境（浏览器调样式）也能渲染。
- mock 数据在 `src/lib/mock.ts`，只在 `VITE_MOCK=1` 时通过变量路径动态导入；不要写成字面量 `import("./mock.ts")`，否则会被打进生产包。
- 环境变量必须用点号访问 `import.meta.env.VITE_MOCK`：方括号写法 `["VITE_MOCK"]` 会阻断 Vite 的构建期替换。
- mock 只能在 `vite dev` 下用，`vite build` 产物里没有 `mock.ts`（`@vite-ignore` 的必然结果）。用浏览器验证界面要起 dev server。

## 原 .NET 实现

原来的 .NET 8 + WPF 实现放在 `dotnet-wpf` 分支（分支头 `44eaa73`），master 上不含 C# 代码。需要对照旧行为时切过去看：

```bash
git show dotnet-wpf:src/OpenCodeGoMonitor.Core/Services/GoStatusParser.cs
```

不要在这里提交对旧实现的修复；新实现的行为以 master 上的 `cargo test` / `npm test` 为准。
