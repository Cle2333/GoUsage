# 开发约束

## 构建与测试

```powershell
$env:APPDATA="$PWD\.appdata"
$env:NUGET_PACKAGES="$env:USERPROFILE\.nuget\packages"
Get-Process OpenCodeGoMonitor -ErrorAction SilentlyContinue | Stop-Process -Force
dotnet build OpenCodeGoMonitor.sln -c Debug --no-restore -p:UseSharedCompilation=false `
  -p:TargetPlatformSdkPath="C:\Program Files (x86)\Windows Kits\10\" `
  -p:TargetPlatformDisplayName="Windows 10.0.19041.0"
```

- 测试项目是 exe，直接运行 `tests\OpenCodeGoMonitor.Tests\bin\Debug\net8.0-windows\OpenCodeGoMonitor.Tests.exe`；`dotnet run --project` 在当前沙箱会报项目文件无效。
- 沙箱用户的 `UserProfile` 为空，DPAPI 往返用例会标记为跳过；正常账户下应全部通过，不能据此改加密实现。
- 真实接口测试需要 `$env:OPENCODE_GO_LIVE_TEST='1'` 和外网权限。
- 构建前先停掉正在运行的 `OpenCodeGoMonitor.exe`，否则会锁住 `bin` 下的 DLL。

## WPF 约束

- 图标一律使用 `App.xaml` 里的 `StreamGeometry` + `Path`。不要使用 `Segoe Fluent Icons` 等图标字体，缺少字体时按钮会显示方框。
- 主窗口是 `AllowsTransparency=True`、`WindowStyle=None`，缩放由 `MainWindow.xaml.cs` 的 `WM_NCHITTEST` / `WM_GETMINMAXINFO` 实现。修改尺寸限制时，必须同时改 XAML 的 `MinWidth/MaxWidth/MinHeight/MaxHeight` 和代码中的四个常量。
- 窗口限制是 DIP 尺寸：最小 `330×226`，最大 `640×360`。
- 三组额度要保持“标签行 + 进度条”作为整体垂直居中，不要把标签和进度条放进两个独立星号行，否则拉高窗口时两者会分离漂移。
- 额度标签行必须是三列：标签 `Auto`、重置倒计时 `*` 且 `TextTrimming=CharacterEllipsis`、百分比 `Auto`。不要改回叠加布局，最小宽度会重叠。
- 主窗口使用 `ShutdownMode=OnMainWindowClose`。托盘创建失败时关闭按钮必须真正关闭窗口，不能调用 `Hide()`，否则窗口和单实例锁会让程序无法恢复。
- 发布使用 self-contained 文件夹版本，禁止 `PublishSingleFile`。

## 数据与密钥

- Key 读取顺序为保存设置 → `OPENCODE_GO_API_KEY` → CC Switch 数据库。
- 设置窗口里 Key 输入框留空必须保留已保存的 Key；清空只能走 `SettingsStore.ClearStoredApiKey`，`SetStoredApiKey(settings, null)` 是 no-op。
- 设置文件读取失败时必须先备份为 `settings.json.corrupt-时间戳`，再回退默认值；否则窗口位置自动保存会覆盖原文件和其中的 DPAPI Key。
- 密钥、DPAPI 密文和请求头不得写入日志或测试输出。
- 修改额度解析时保留 `100,000,000 microcents = 1 USD` 的换算和向下取整规则。
