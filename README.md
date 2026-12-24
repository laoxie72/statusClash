# StatusClash

Windows x64 上的 Clash Verge 实时流量悬浮窗。解压后双击 `statusClash.exe` 即可运行。程序仅手动启动，不注册开机启动项。

[下载 Windows x64 版](https://github.com/laoxie72/statusClash/releases/latest) · [Apache License 2.0](LICENSE)

## 界面预览

| 实际运行 | 双图表示例（模拟数据） |
| :---: | :---: |
| ![实际运行中的 Google 延迟与分流统计](assets/attached.png) | ![两张独立缩放的流量曲线](assets/preview.png) |

上图显示 Proxy，下图显示 Direct。蓝色和绿色曲线表示下载，紫色和橙色曲线表示上传。两张图分别按最近 60 秒的流量自动缩放，比较速度时请看数字。

## 快速开始

1. 在 Windows 上打开 Clash Verge Rev，开启系统代理并显示主窗口。
2. 下载 Release 中的 `StatusClash-0.2.3-win-x64.zip`，解压并双击 `statusClash.exe`。
3. 如果没有看到面板，检查系统托盘的「显示悬浮窗」是否勾选，并确认 Clash Verge 主窗口没有最小化。

已在 Clash Verge Rev 2.6.0 和 Mihomo 1.19.35 上测试。需要本地命名管道控制接口。

## 切换悬浮窗位置

点击系统托盘的蓝绿波形图标，切换「固定在 Clash」。切换立即生效，不重置流量统计。

| 开关 | 位置 | Clash Verge 最小化或隐藏时 |
| --- | --- | --- |
| 开启（默认） | 跟随 Clash Verge 主窗口右下角 | 随主窗口隐藏，恢复后再次显示 |
| 关闭 | 桌面自由拖动，保持置顶 | 保持显示 |

跟随模式保留鼠标穿透。桌面模式下，在面板任意位置按住鼠标左键 150 毫秒即可使用 Windows 原生窗口拖动，松开自动保存位置。首次使用时面板出现在主屏工作区右下角，显示器断开时会调整到可见区域。取消勾选「显示悬浮窗」可在任一模式下隐藏面板。

托盘还可控制 Google 连通性检测或退出程序。三项开关会保存在 `%LOCALAPPDATA%\StatusClash\settings.json`，下次启动自动恢复。隐藏不会暂停采集。两张图独立缩放，左侧下载、右侧上传，标题右侧为累计上下行总量。速率与总量按 1024 进位。底部时钟显示已记录的监控时长，程序退出期间不计时。

### 连通性

默认约每 5 秒经本机 Mihomo 的 HTTP 代理请求一次 `https://www.google.com/generate_204`，仅当 Windows 手动代理的 HTTPS 地址与本机 mixed-port 匹配时发出请求。采用当前 Clash 分流规则，未强制选定节点。每次新建连接，显示请求到收到 HTTP 204 的耗时，包含代理、TLS 及服务响应时间。探测本身会产生少量流量，可能计入统计。

| 显示 | 含义 |
| --- | --- |
| 绿色 / 橙色 ms | 成功，500 ms 起显示橙色 |
| Offline | Google 探测超时、连接失败或未返回 204，不代表所有网站不可用 |
| Checking / Disabled | 等待检测 / 已停用探测 |
| No proxy | 未找到匹配的本机代理配置 |
| Paused / Retrying / Error | 系统代理已关闭 / 正在重连内核 / 采集器已停止 |

## 从源码运行

在登录 Clash Verge 的同一个 Windows 用户下，进入项目目录执行以下 PowerShell 命令。从源码构建需要 Rust 2024 工具链及 Windows 链接器，GNU 工具链还需 windres，MSVC 需 rc.exe。直接运行发布版无需安装 Rust。

```powershell
cargo build --release --locked
.\target\release\statusClash.exe
```

加 `--console` 可持续运行控制台版，按 Ctrl+C 退出。加 `--seconds 15` 可限时采样，从零开始，不读写统计文件。同一用户只能运行一个持续监控实例，重复启动时新进程自动退出。限时采样可独立运行。

## 统计范围

- 读取当前用户的 Windows 手动系统代理开关 ProxyEnable。流量采集仅依据开关，Google 检测另行核对代理地址。PAC、独立 TUN 和绕过 Mihomo 的直连流量不在本版监控范围内。系统代理开启期间统计所有经过该内核的连接。
- 从 Clash Verge Rev 的 clash-verge.yaml 发现本地命名管道。每 250 ms 读取 /connections，每 30 秒更新 /proxies 出口类型。按连接 ID 计算增量，依据 chains 首项对应的实际出口分类。约每秒输出上下行 B/s 和累计字节数，保留最近 60 秒的速率记录。
- Unknown 表示内核总量中尚未归类的部分，可能来自短连接、关闭前的末尾流量或未知出口。Excess 表示分类值暂时超出内核值的部分。两者分别按上下行核对后相加。
- 首次采样及内核计数回退时重建基线。代理关闭后保留结果，再次开启清零。轮询间隔内的快速开关可能漏检。
- 持续模式约每秒保存汇总值、计时时长、开关和注册表时间戳到 `%LOCALAPPDATA%\StatusClash\session.json`，不保存连接明细。重启时若代理仍开启且 Internet Settings 注册表项时间戳未变，则恢复累计值。其他网络设置变动也可能阻止恢复。无法补算启动前或程序退出期间的流量，强制退出可能丢失最近一次未保存的增量。

## 验证

```powershell
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets
```

交互式桌面可另行运行 `cargo test --locked move_resize_minimize_restore -- --ignored`，通过临时窗口验证吸附、移动、缩放、隐藏与恢复。