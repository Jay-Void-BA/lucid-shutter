# 清醒快门 / Lucid Shutter

<p align="center">
  <img src="assets/icon.png" alt="Lucid Shutter Icon" width="160" />
</p>

> **欢迎来到 SOMNA-LABS 梦境校准实验设施。**
> 您的手持记录相机仅用于监测正常疗程进度。请沿着洁净的瓷砖池廊与无尽的微黄回廊稳步前行，保持呼吸平稳，**切勿过度关注墙体接缝、标牌措辞或您身后的空间变化**。
>
> *Welcome to the SOMNA-LABS Dream Calibration Facility. Your handheld camera is provided strictly to log therapeutic progress. Please ignore any unusual architectural seams.*

**《清醒快门 / Lucid Shutter》** 是一款基于 **Rust + Bevy 0.15** 打造的第一人称 3D **后室（Backrooms）× 池核（Poolrooms）× 阈限空间**探索解谜游戏，原生跨平台支持 **Windows / macOS / Linux / Android / iOS**。

---

## 核心特色 / Key Features

- **动态编织的 3D 阈限空间（Backrooms Level 0 & Poolrooms Level 37）**
  - 实时流式生成瓷砖波光浅水池廊、潮湿发黄几何壁纸与吊顶荧光灯回廊，以及潜藏在表层之后的不寻常设施区域。
  - 每个新房间都拥有可见的 **Weaving（空间编织）** 具象化过程——敏锐的观察者甚至能在建筑彻底凝固前捕捉到破绽。
- **非欧几里得空间诡异感 / Non-Euclidean Spatial Unease**
  - 走廊会呼吸、视线之外的物体会悄悄挪动、回头时身后的房间可能已悄然改观，某些长廊甚至会不动声色地折叠回原点。
- **A.R.I.A. 在线监管与实时对讲交互**
  - 设施监管 AI **A.R.I.A.** 将通过顶部的对讲广播持续“安抚”并点评您的一举一动。
  - 您随时可以按 `T`（或点击 `回怼 / COMMS`）通过快捷反驳或自由输入直接与监管者对话。
- **手持「清醒相机」取证系统**
  - 举起相机瞄准可疑目标并按下快门，指认物理异常、空间折叠、正在生成的建筑穿帮或荒诞逻辑铭牌；误拍正常设施将推高梦境同化度。
- **拟真人体体力与生理反馈**
  - 冲刺消耗体力并拉升心率（BPM），站立静止的回气速度远高于慢走；冲刺后存在短促喘息滞后，低体力触发乳酸减速，力竭后需恢复至阈值方可再次冲刺，并伴随镜头呼吸晃动与心跳音效。
- **离线高难度模式 + 玩家自带外部 AI（零内置密钥）**
  - 开箱即用离线模式（含正常混淆道具与更隐蔽的异常分布，考验真正观察力）。
  - 也可在设置中接入您自己的 **OpenAI 兼容接口（含本地 Ollama / LM Studio）、OpenRouter、Google Gemini、Anthropic Claude**，同时支持 **API Key** 与 **OAuth 2.0（PKCE / Device Flow）**，所有凭据仅以私有权限（Unix `0600` / 移动端应用沙盒）保存于设备本地私有目录，仓库不含任何密钥。
- **完整中文 / English 双语切换 + 多指触控自定义**
  - 优先直接加载各平台原生系统无衬线字体（Windows 微软雅黑 / macOS & iOS 苹方 / Android & Linux 系统黑体），并内置开源 Noto Sans SC 黑体作为兜底，全平台清晰无乱码。
  - 移动端提供仿 Minecraft 基岩版清爽 HUD 与真 3+ 指多指触控：可在设置中自由切换 **摇杆（上推自动冲刺）** 或 **可滑动十字方向键（D-Pad）**、左右手互换、按键缩放与灵敏度，并支持系统软键盘 IME 与内置 `[KB]` 触控键盘兜底。
- **分层运维日志（`F3` / `LOG`）**
  - 支持 `ERROR / WARN / INFO / DEBUG / TRACE` 五级切换，自动脱敏全部 API Key / Token。

---

## 操作方式 / Controls

| 动作 | 桌面端 (Win / macOS / Linux) | 移动端 (Android / iOS 多指触控) |
| --- | --- | --- |
| 移动 | `W A S D` / 方向键 | 左侧摇杆（或十字方向键，支持手指滑动切换方向） |
| 环顾视角 | 鼠标（点击 3D 画面锁定，`Esc` 解锁） | 屏幕空白区域划屏（可与移动、按键同时多指触发） |
| 冲刺（消耗体力） | `Shift` | 摇杆上推到底 / 十字键中心 `RUN` / 右侧 `RUN` 开关 |
| 举起 / 收起相机 | 鼠标右键 / `Q` | 右侧 `CAM` 按钮 |
| 按下快门拍照 | 鼠标左键 / `Space` | 右侧 `快门 SNAP` 按钮 |
| 与 A.R.I.A. 对话 | `T` | 顶部 `回怼(T)` 按钮 |
| 运维日志面板 | `F3` | 顶部 `LOG` 按钮 |
| 软键盘 / 兜底输入 | 系统原生键盘与中文输入法 | 点击输入框呼出系统软键盘，或点击 `KB` 使用内置触控键盘 |

---

## 下载安装 / Download (Pre-releases)

请前往本仓库 **[Releases](https://github.com/Jay-Void-BA/lucid-shutter/releases)** 页面下载对应平台的预发布构建包（附 `SHA256SUMS.txt` 校验文件）：

| 平台 | 构建产物 | 说明 |
| --- | --- | --- |
| **Windows (x86_64)** | `lucid-shutter-windows-x86_64.zip` | 解压后直接运行 `lucid-shutter.exe` |
| **macOS (Apple Silicon arm64)** | `lucid-shutter-macos-arm64.tar.gz` | 解压后打开 `LucidShutter.app`（首次未公证可在隐私与安全性中放行，macOS 15+ 若提示隔离可执行 `xattr -cr LucidShutter.app`） |
| **Linux (x86_64)** | `lucid-shutter-linux-x86_64.tar.gz` | 解压后运行 `./lucid-shutter` |
| **Android (arm64-v8a)** | `lucid-shutter-android-arm64.apk` | 直接侧载安装（Android 8.0+ / API 26+） |
| **iOS (arm64)** | `lucid-shutter-ios-arm64-unsigned.ipa` | 未签名 IPA，可使用 AltStore / SideStore / Sideloadly 或自行 Xcode 重签安装（iOS 16+） |

---

## 外部 AI 配置与安全说明 / BYO AI & Security

本仓库为公开项目，**绝不包含任何预置 API Key、OAuth Client Secret 或签名私钥**。

1. 进入主菜单 → **设置（Settings）→ 1. AI 与鉴权**。
2. 既可保持 **Offline Procedural Dream** 离线畅玩，也可切换至：
   - **API Key 模式**：一键套用 `OpenAI` / `OpenRouter` / `Ollama Local (http://127.0.0.1:11434/v1)` / `Gemini` / `Claude` 预设并填入自己的 Key。
   - **OAuth 2.0 模式**：支持 `OpenRouter (PKCE)`、`GitHub Models (Device Flow)`、`Google Gemini (PKCE)` 及自定义 OAuth 2.0 端点。
3. 亦可通过环境变量启动：`LUCID_AI_API_KEY`、`LUCID_AI_BASE_URL`、`LUCID_AI_MODEL`。

---

## 项目架构 / Architecture

```text
lucid-shutter/
├── assets/                   # 应用图标源图 (icon.png)
├── crates/
│   ├── dream-core/           # 跨平台纯逻辑库（世界导演、程序化/非欧生成、叙事状态机、体力、AI/OAuth、分层日志）
│   └── lucid-shutter/        # Bevy 0.15 3D 客户端（程序化 PBR 纹理、多指触控、手持相机、响应式 UI、音频）
├── mobile/
│   ├── android/              # GameActivity + Gradle 工程（arm64-v8a）
│   └── ios/                  # XcodeGen + Metal/UIKit 工程（arm64）
└── .github/workflows/        # 5 平台全自动 CI 与 Pre-release 打包流水线
```

---

## 开源许可 / License

- 代码采用 **MIT License** 开源。
- 兜底系统无衬线中文字体 **Noto Sans SC** 遵循 **SIL Open Font License 1.1**。
