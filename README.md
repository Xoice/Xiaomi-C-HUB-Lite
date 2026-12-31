# 小米音箱控制 (Xiaomi C-HUB Lite) — REDMI 电脑音箱 2 Pro 轻量替代版

> 专为 REDMI 电脑音箱 2 Pro 打造的轻量第三方客户端，替代臃肿的官方 Xiaomi C-HUB（Rust 原生 GUI，安装包仅 1.7 MB）。
>
> ⚠️ **非官方第三方开源项目**，与小米官方无关。兼容官方 C-HUB 的 B03 协议音箱。

[![License: MITNC-1.1](https://img.shields.io/badge/License-MITNC--1.1-red.svg)](LICENSE)
![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20%2B%20macOS-brightgreen.svg)
![Language](https://img.shields.io/badge/Language-Rust-orange.svg)

![界面预览](docs/images/screenshot.png)

## 为什么选择它？

如果你也在忍受官方 **Xiaomi C-HUB** 动辄几百 MB 内存占用、安装包庞大、后台高频轮询导致系统卡顿，这个项目就是为你准备的。

| 对比项 | 官方 Xiaomi C-HUB | 小米音箱控制（本项目） |
|---|---|---|
| 技术栈 | Electron + Vue + 完整浏览器内核 | Rust 原生 (`eframe/egui`) + 直接 Win32 HID |
| 安装包体积 | 110 MB+ | **约 1.7 MB** |
| 主程序体积 | 200 MB+（含 asar） | **约 3.2 MB 单文件** |
| 托盘后台内存 | 300 MB+（多进程） | **隐藏到托盘后工作集仅约 4~8 MB、CPU 0%** |
| 硬件状态轮询 | 每秒全量轮询，HID 报错频繁重试 | **窗口可见时 500ms 温和同步，隐藏到托盘零轮询** |
| 权限要求 | 官方包默认要求 | **安装免管理员权限（UAC 零弹窗）** |

## 功能一览

- **17 档真实音量（0~16）**：离散档位精确调节（百分比等比显示），单击/拖动音量条、一键静音与原档位恢复；**支持与音箱实体音量旋钮双向同步**。
- **输入源切换**：USB / 蓝牙 / AUX 一键切换；当你在音箱上手动按键切换通道（USB 模式 `PID D003` ↔ 蓝牙模式 `PID D004`）时，软件自动感知并重新连接。
- **音效模式**：均衡全频、强劲低音、纯净人声、震撼游戏、沉浸影院 5 种模式一键切换；支持音效提示音开关。支持「均衡器」折叠面板进行 10 段（-6 ~ +6 dB）精细调节。
- **通电与提示音管理**：可关闭「通道提示音」（支持小/默认/大三档音量），解决音箱插排通电时自动播报“USB通道”的困扰；另有「开机/关机提示音」开关。设置保存在音箱固件中，关闭一次长期生效。
- **灯光效果**：RGB 灯效总开关、6 种灯效（拾音律动2.0 / 时尚霓虹2.0 / 星空闪烁 / 梦幻极光2.0 / 温暖炉火2.0 / 纯色呼吸2.0）、亮度滑条（10%~100%）、灯效提示音开关。
- **系统托盘**：常驻右下角托盘；左键单击/双击快速呼出窗口；右键菜单可快速静音、调音量、切音效、开关灯光、彻底退出。
- **冲突处理**：启动自动检测官方 `Xiaomi C-HUB.exe` 后台进程，弹窗提示可一键结束后台占用，避免两个软件争抢 HID 通道。
- **断连自愈**：HID 句柄独占于后台 Worker 线程，读写出错自动重试，意外断开按指数退避自动恢复连接。

## 兼容设备与限制

- **支持**：REDMI 电脑音箱 2 Pro **B03 固件版本**。
  - 已内置全部 8 个官方 B03 产品 PID：`0xD003`、`0xD004`、`0xD00B`、`0xD00C`（国行）/ `0xD007`、`0xD008`（海外英文版）/ `0xD009`、`0xD00A`（带低音炮套装版）。
  - 控制接口：USB 复合设备中的厂商自定义 HID（接口 `MI_04`，UsagePage `0xFF00`、Usage `0x55AA`）。
- **限制说明**：
  - **灯效/音效/输入源控制必须插 USB 线（这是硬件和官方原版的共同限制，并非本软件没做）**：音箱的灯效、音效、输入源控制协议走 USB HID 接口（MI_04）。拔掉 USB 线只用蓝牙时，音箱只向电脑暴露标准蓝牙的 A2DP（听歌）、AVRCP（媒体/音量控制）和 Hands-Free（通话），**没有任何自定义灯效/音效控制通道**。经实测和官方程序协议核对，**官方原版 Xiaomi C-HUB 在纯蓝牙（无 USB 线）下同样只能显示未连接，无法调整灯效和音效**（这部分私有蓝牙控制不在官方电脑客户端能力范围内）。
  - **纯蓝牙（无 USB 线）下能调什么**：只有**音量**可通过 Windows 系统音量条调节（走标准蓝牙 AVRCP 协议双向同步：调电脑音量音箱跟着变，转音箱旋钮电脑音量也同步）。想改灯效、音效或切输入源，仍需插回 USB 线（听歌依然可以用蓝牙通道，只要 USB 线插着即可）。
  - 音量只有 17 档是**音箱固件本身的协议限制**（原 App 的 1% 步进只是界面插值显示，发到音箱的依然是 `round(e/6)`），本软件选择真实呈现 17 档。
  - 早期 **B02 固件**使用老式 7 字节帧协议，本版本暂未适配（界面会显示未连接，不会乱发帧损坏设备）。

## macOS 下载与安装

前往右侧 **[Releases](../../releases)** 页面下载 `XiaomiSpeakerControl-macOS-universal-*.zip`（同时支持 Apple 芯片 M 系列与 Intel Mac）：

1. 解压后得到 `XiaomiSpeakerControl.app`（系统显示名为「小米音箱控制」），将其拖入「应用程序」文件夹。
2. 首次运行由于未使用 Apple 开发者证书公证，系统可能提示无法验证开发者：
   - 推荐方式：在「应用程序」中**右键点击该应用图标 → 选择「打开」**，在弹窗中再点「打开」；
   - 若提示「App 已损坏」或直接拦截，打开「终端」执行：
     ```sh
     xattr -cr /Applications/XiaomiSpeakerControl.app
     ```
     然后再双击打开。
3. 用 USB 数据线连接音箱（灯效/音效/输入源控制走 USB HID，与 Windows 一致），在 macOS「系统设置 → 声音 → 输出」中选择该音箱作为外置耳机输出。

## macOS 自行编译

安装 Xcode 命令行工具（`xcode-select --install`）和 [Rust](https://rustup.rs/)，然后在项目根目录执行：

```sh
rustup update stable
cargo +stable run --release --locked
```

运行 `sh installer/package-macos.sh` 可生成本机签名的 `target/release/小米音箱控制.app`。

用 USB 数据线连接音箱。macOS 通过 IOKit 直接访问第 4 号 USB 接口，保留系统音频和媒体按键功能。若接口被占用，请手动退出其他音箱控制程序。可运行 `cargo +stable run --example knob_watch` 单独检查连接，运行前请先退出主程序。

点击菜单栏图标可显示或隐藏面板、调整设置或退出。配置保存在 `~/Library/Application Support/Xiaomi-C-HUB-Lite/config.json`。上面的体积和内存数据来自 Windows 版本。

## 均衡器（EQ）说明

- 点击音效模式下方的「均衡器 · 10 段」可展开/收起折叠面板（默认收起，保持界面简洁）。
- 支持 10 个频段（31Hz ~ 16kHz）在 **-6 ~ +6 dB** 范围内调节，实时预览 EQ 折线，点击「重置」一键恢复平直。

![均衡器界面](docs/images/screenshot_eq.png)

- 按官方固件逻辑，**31Hz / 63Hz 低频段在接入低音炮（低音炮套装）时才解锁调节**；未接低音炮时保持固件原值不动。
- 注意：切换「音效模式」预设时，音箱固件会自动覆盖当前 EQ 曲线为该预设的内置曲线。

## Windows 下载与安装

前往右侧 **[Releases](../../releases)** 页面下载最新版本的 `XiaomiSpeakerControl-Setup-x.x.x.exe`：

1. 双击运行安装程序，按简体中文向导选择目录即可（默认安装在 `%LOCALAPPDATA%\Programs\XiaomiSpeakerControl`，无需管理员权限）。
2. 安装完成后会自动创建桌面快捷方式与开始菜单项，可在 Windows「设置 → 应用」中正常卸载。
3. 首次打开若弹出「检测到官方控制程序」，点击「关闭官方程序并继续」即可结束官方后台占用（不会删除或损坏你电脑上的官方软件）。

## Windows 从源码编译

环境要求：Windows 10/11、Rust 稳定版工具链（推荐 `stable-x86_64-pc-windows-msvc` 或 `gnu` 均可直接编译，无需任何第三方 C 库，不依赖 hidapi C 库）。

```bash
git clone https://github.com/Xoice/Xiaomi-C-HUB-Lite.git
cd Xiaomi-C-HUB-Lite
cargo build --release
```

编译产物位于 `target/release/xiaomi-speaker-control.exe`（单文件、纯静态运行，只依赖 Windows 系统自带 DLL），直接拷贝到任意目录运行即可。

### 打包安装程序（可选）

如果你希望像发布页那样生成 NSIS 安装包：

1. 安装 NSIS 3（需含 `SimpChinese` 语言包，官方 NSIS 3.x 默认自带）并确保 `makensis.exe` 在 PATH 中。
2. 先执行 `cargo build --release`。
3. 执行：
   ```bash
   makensis.exe /INPUTCHARSET UTF8 installer/setup.nsi
   ```
4. 生成的安装包位于 `installer/out/` 目录。

## 逆向协议简析（HID）

出于社区互助目的，本项目用到的 B03 通信协议要点公开如下（详见 [docs/PROTOCOL.md](docs/PROTOCOL.md)）：

- **设备识别**：厂商 `VID = 0x2717`，过滤 `usage_page = 0xFF00` 且 `usage = 0x55AA` 的 MI_04 接口（避开 `0x000C` 的多媒体键接口）。
- **读状态（Feature Report，129 字节）**：首字节 report id 为 `0`，发送 `BaseQuery` 帧 `A5 5A FC 03 90 03 00 16`，随后 `HidD_GetFeature` 读回全量状态线性表。
- **写参数（Output Report，257 字节）**：首字节 report id 为 `0`，发送 `A5 5A FC 03 <param> 02 <value> 16`，无回包。
- **安全提醒**：该固件 HID 接口对非标帧敏感，乱发变体帧可能导致 HID 卡死并连带拖慢系统 USB 音频滑块，因此本软件严格只发送官方规范帧。

## 贡献者

- [@Xoice](https://github.com/Xoice)：项目作者，协议逆向、Rust 客户端、Windows 版本与界面。
- [@komorebi64](https://github.com/komorebi64)：macOS 平台适配（IOKit USB HID 后端、菜单栏托盘与应用打包，PR #1）。

## 免责声明（Disclaimer）

- 本项目为个人学习与开源社区项目，通过对 HID 通信协议的逆向分析独立编写，**与小米公司（Xiaomi Inc.）、REDMI 及其关联公司没有任何官方隶属、授权或赞助关系**。
- 小米、REDMI、Xiaomi C-HUB 及相关商标、原版应用图标的版权归其原权利人所有。本仓库内图标仅用于说明兼容目标设备之用途。
- 使用者自行承担固件版本差异带来的风险。本项目按「原样」提供，不对因使用本软件造成的任何直接或间接损失承担责任。

## 开源许可（License）

本项目采用 **MITNC-1.1（MIT + No Capture License）** 许可协议，完整条款见根目录 [LICENSE](LICENSE) 文件。

- **普通用户和开发者完全自由**：你可以自由使用、复制、修改、分发、二次开发甚至商业使用本项目，与 MIT 协议几乎一致。
- **禁止「Excluded Party」（AI 捕获型厂商）使用**：依据协议第 2 条（No Capture Exclusion），明确保留所有文本与数据挖掘（TDM）权利，拒绝受排除条款约束的 AI 公司（包括但不限于 Anthropic 等满足第 2(a) 条定义的实体）及其爬虫、管道、模型或代理对本项目进行抓取、摄入、训练、微调、评估、基准测试或其他任何形式的利用（Excluded Uses）。
- **不影响个人使用 AI 工具**：协议第 2(d) 条明确保护普通非受限用户把本代码交给自己的 AI 编程助手做会话级推理辅助（前提是该服务不保留代码用于训练）。
