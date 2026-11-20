# OpenCode Go 额度悬浮监视器

Windows 桌面小工具，用 WPF 实现。它读取 OpenCode Go 的额度数据，在桌面右下角显示一个可拖动、可缩放的悬浮卡片，并常驻系统托盘。

## 功能

- 显示 5 小时、本周、本月的已用百分比、进度条和重置倒计时。
- 按 15 秒到 5 分钟的间隔自动刷新，也可手动刷新。
- 拖动顶部标题栏移动窗口，拖动四边或四角缩放窗口。
- 尺寸限制为 330×226 到 640×360，缩放时文字、倒计时和进度条不会重叠。
- 记住窗口位置和尺寸。
- 支持始终置顶、窗口不透明度、开机启动和托盘菜单。
- API Key 只保存在本机，使用 Windows DPAPI 加密。

## 数据来源

额度来自 OpenCode 控制台接口：

```text
GET https://opencode.ai/console/api/go/status
Authorization: Bearer <API Key>
```

接口中的金额单位是 microcents，`100,000,000 microcents = 1 USD`。

## Key 读取顺序

1. 设置窗口中保存的 Key。
2. 环境变量 `OPENCODE_GO_API_KEY`。
3. CC Switch 数据库 `C:\Users\<用户>\.cc-switch\cc-switch.db` 中的 OpenCode 配置。

设置窗口只显示 Key 的来源，不会回显明文。输入框留空保存时会保留已保存的 Key；自动发现成功时也可以直接留空保存。要删除本机保存的 Key，请使用“清除已保存的 Key”按钮，保存后生效。

## 运行

需要 .NET 8 Desktop Runtime。开发环境可直接运行：

```powershell
dotnet build OpenCodeGoMonitor.sln -c Release
dotnet run --project src/OpenCodeGoMonitor/OpenCodeGoMonitor.csproj
```

生成解压即用的 x64 文件夹版本：

```powershell
dotnet publish src/OpenCodeGoMonitor/OpenCodeGoMonitor.csproj -c Release -r win-x64 --self-contained true -p:PublishSingleFile=false -o publish/win-x64
```

不要使用 `PublishSingleFile`。单文件模式启动时需要把原生库解压到临时目录，失败时窗口可能完全不出现。

## 操作

- 拖动顶部标题栏：移动窗口。
- 拖动窗口边缘或角落：调整大小。
- 右上角滑杆图标：打开设置。
- 右上角减号：隐藏到托盘。
- 右下角环形箭头：立即刷新。
- 双击托盘图标：显示或隐藏窗口。
- 托盘右键菜单：刷新、设置、退出。

## 设置与隐私

配置文件位于：

```text
%LOCALAPPDATA%\OpenCodeGoMonitor\settings.json
```

API Key 通过当前 Windows 用户的 DPAPI 加密后写入，不会以明文保存，也不会写入日志。数据请求只发送到 `opencode.ai`。

如果设置文件损坏，程序会在启动时提示，并把原文件备份为同目录下的 `settings.json.corrupt-时间戳`，然后使用默认设置启动。

## 测试

```powershell
dotnet build OpenCodeGoMonitor.sln -c Debug
& .\tests\OpenCodeGoMonitor.Tests\bin\Debug\net8.0-windows\OpenCodeGoMonitor.Tests.exe
```

设置 `OPENCODE_GO_LIVE_TEST=1` 后运行同一测试程序，会额外请求真实额度接口。测试输出只显示百分比和来源，不显示 Key。没有 DPAPI 或 CC Switch 数据的环境会把对应用例计为“跳过”，不计入通过。

## 已知限制

- 需要能访问 `opencode.ai`；被代理或防火墙拦截时卡片会显示连接失败。
- 额度接口由 OpenCode 提供，字段或地址变化后需要同步调整解析代码。
- DPAPI 加密与当前 Windows 用户绑定，迁移到其他用户账户后需要重新填写 Key。
