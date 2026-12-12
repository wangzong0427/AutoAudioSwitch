# AutoAudioSwitch

Windows x64 托盘工具，用 Rust、Win32、Direct2D 和 DirectWrite 实现。依据前台进程切换系统默认播放设备和录音设备。无需安装 WebView 或 .NET。

## 第一次使用

1. 从 [GitHub Releases](https://github.com/wangzong0427/AutoAudioSwitch/releases/latest) 下载 `AutoAudioSwitch.exe`，放在有写权限的固定目录，双击启动。第一次运行会打开设置，自动切换默认关闭。
2. 选择「默认输出」和「默认麦克风」。当前台应用没有匹配的规则时，程序使用这两个选项。
3. 预置的 `cs2.exe` 规则中，点击耳机旁的选择框选游戏输出。再选择麦克风，或保留「不切换」。两个方向独立处理。「不切换」表示保持当前设备，离开应用后由新规则决定。若想始终保留手动选择的麦克风，桌面和游戏两处都选「不切换」。
4. 开启「自动切换」。设置更改会自动写入 EXE 同目录的 `config.json`。关闭设置窗口后程序仍在托盘运行。再次启动同一个程序会打开设置。
5. 给游戏和语音软件选择系统默认设备。明确绑定物理设备、使用独立通信设备或在启动时锁定设备的程序可能不会跟随切换。此工具改变全系统默认设备，其他使用系统默认设备的应用也会受影响。

## 托盘操作

| 操作 | 功能 |
| --- | --- |
| 悬停 | 查看状态、当前输出和麦克风 |
| 单击左键 | 分别手动选择设备，当前设备排在前面。单击会等待系统双击判定时间 |
| 双击左键 | 打开设置 |
| 单击右键 | 暂停或恢复自动切换、打开设置、退出 |

绿色表示运行，黄色表示暂停，红色表示设备异常。暂停或退出时保留当前设备。手动调整一个方向时，该方向暂时不执行自动规则，直到前台应用变化或重新应用配置。设置中的「管理托盘设备」只控制快捷列表的可见性。

## 应用和延迟

- 「添加规则」可选择运行中的进程或浏览 EXE。按文件名匹配，同名程序共用一条规则。用箭头或鼠标滚轮浏览规则和设备。可用 Tab 切换控件，Enter 确认，Esc 返回或关闭。
- 进入指定应用默认延迟 200 ms，回到未指定的应用默认延迟 800 ms。调整范围 0 至 10000 ms。快速切换前台会取消之前的等待。托盘弹窗不触发桌面规则，打开设置视作回到桌面。
- 按系统端点 ID 保存选择。指定设备离线时不主动切换该方向，Windows 可能自行选择其他设备。设备重新上线时重试。重新安装驱动或更换接口后，如果端点 ID 改变，请重新选择。
- 开机自启由当前用户的 Run 注册表项控制。移动 EXE 前请先关掉开机自启，移动后重新开启。删除程序前亦请关闭自启并从托盘退出。
- 使用 IPolicyConfig 设置 Console 和 Multimedia 两个角色，不直接设置 Communications。该接口未公开，兼容性依赖 Windows 版本。代码中的 COM 方法顺序参考 [PolicyConfig.h](https://github.com/LizardByte/Sunshine/blob/master/src/platform/windows/PolicyConfig.h)。

## 构建与验证

使用 Windows x64、Rust 1.93 MSVC、Visual Studio C++ 构建工具和 Windows SDK（rc.exe）。

```powershell
cargo fmt --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release
cargo build --locked --release
.\target\release\auto-audio-switch.exe --settings
```

测试需要 Windows Audio 服务。测试枚举真实端点和通知接口，模拟默认设备写入，检查规则、延迟取消、消息分发和两种缩放下的界面渲染。测试不会主动修改系统默认设备。设置环境变量 AAS_PREVIEW=1 后运行测试，会在 target 下保存示例 BMP。

## 自动发布

先将 `Cargo.toml` 和 `Cargo.lock` 的版本更新并提交，再推送对应版本标签，例如 `git tag v0.1.0` 和 `git push origin v0.1.0`。GitHub Actions 在 Windows x64 构建、测试后发布 EXE 和 SHA-256 校验文件。标签必须与包版本一致。普通分支推送不会发布，在 Actions 页面手动选择分支运行可验证构建。云端跳过依赖 Windows 音频服务的端点测试，本地仍运行完整测试。

## 实机验收

1. 记下原来的默认播放和录音设备。选定桌面和游戏设备，启用自动切换。
2. 进入 CS2，检查系统默认输出和实际游戏声音。Alt+Tab 回到桌面后检查音响是否恢复。快速来回切换验证延迟取消。
3. 麦克风分别测试「不切换」和指定设备。测试手动覆盖、暂停、设备拔插和重新连接。
4. 正式使用前检查自启、不同显示器缩放以及软件重启后规则是否保留。
