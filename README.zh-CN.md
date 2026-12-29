<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/branding/telerush-wordmark-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/branding/telerush-wordmark-light.svg">
  <img alt="TeleRush" src="docs/branding/telerush-wordmark-light.svg" width="320">
</picture>

**更从容的桌面版 Telegram 客户端。**

这是一个非官方、轻量级的 Telegram 桌面客户端项目，围绕原生 UI 原型和共享的合成聊天数据构建。

我们使用相同的合成历史记录比较四种原生桌面原型。在 Apple Silicon macOS 基准测试中，领先构建（Rust + Rune + TDLib）打开包含 100,000 条消息的聊天演示，在 176 次启动中的物理内存占用中位数为 **58 MiB**。

[![Status: early alpha](https://img.shields.io/badge/status-early%20alpha-505D5C?style=flat-square)](#status-and-license)
[![Platform: macOS · Linux · Windows](https://img.shields.io/badge/platform-macOS%20%C2%B7%20Linux%20%C2%B7%20Windows-00695F?style=flat-square)](#status-and-license)
[![TDLib: 1.8.72](https://img.shields.io/badge/TDLib-1.8.72-00695F?style=flat-square)](native/tdlib/README.md)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-505D5C?style=flat-square)](LICENSE)

[为何选择 TeleRush](#why-telerush) · [基准测试](#benchmarks) · [工作原理](#how-it-works) · [Rune 应用内](#inside-the-rune-app) · [快速开始](#quick-start) · [实时登录](#trying-your-real-telegram-account) · [路线图](#where-the-project-is-headed)

[English](README.md) · [Bahasa Indonesia](README.id.md) · [简体中文](README.zh-CN.md) · [Español](README.es.md)

</div>

> [!NOTE]
> TeleRush 是一个非官方实验性桌面项目，用于比较四种原生 UI 原型。项目尚未选定生产级 toolkit，各原型的平台支持范围也不同。安全体验可使用 `--demo` 运行 Rune；不带此参数启动 Rune 可能连接真实 Telegram 账户。

<a id="quick-start"></a>

## 快速开始

这是 **Rune 的 macOS Apple Silicon 快速开始路径**，并非通用桌面构建命令。需要 Xcode Command Line Tools 和当前版本的 Rust 工具链。Linux 和 Windows 发布产物仍属实验性质；其范围请见[状态和许可证](#status-and-license)。

本节命令在 Cargo 依赖已缓存到本地后使用 `--offline --locked`。在全新机器上，先下载锁定的依赖，再离线构建并启动 Rune：

```sh
# 仅首次运行（缓存锁定的 Cargo 依赖）：
cargo fetch --locked --manifest-path app/Cargo.toml
cargo fetch --locked --manifest-path fixtures/Cargo.toml

# 离线构建并启动 Rune 演示：
cargo build --offline --locked --release --manifest-path app/Cargo.toml
./app/target/release/telerush-rune --demo
```

想试试其他技术栈？请查看 [Blood](prototypes/blood/README.md)、[Iced](prototypes/iced/README.md) 或 [Slint](prototypes/slint/README.md)。

<a id="why-telerush"></a>

## 为何选择 TeleRush

| 理念 | 实际表现 |
| --- | --- |
| 测量 RAM，而不是猜测 | 我们针对完全相同的虚假聊天历史构建了四种原生 Apple Silicon 原型，并进行了 176 次计时启动。Rust + Rune + TDLib 以 58 MiB 领先，在同一屏幕上比 Slint 原型少用 37 MiB。 |
| 像逐字稿一样易读 | 左边缘稳定，柔和的 macOS 浅色与深色配色，一个 teal 强调色用于焦点和选择，带 VoiceOver 标签的 44 × 44 pt 按钮，以及完整键盘控制。 |
| 安全的离线沙盒 | Blood、Iced 和 Slint 仅离线运行。Rune 提供显式 `--demo` 参数来使用虚假的本地聊天；正常启动则直接进入实时登录/聊天。 |
| 查看应用资源使用情况 | 在 Rune 中按 `Cmd+Shift+D` 打开 Resources & Diagnostics。它会在需要时显示实时 CPU、RAM 和磁盘数值，关闭或暂停后会完全停止轮询。 |

<a id="benchmarks"></a>

## 基准测试

启动后，Rust + Rune + TDLib 在完整聊天演示中使用的 RAM 最少（**58 MiB**），略低于 Blood（**60 MiB**）。如果只打开不带 TDLib 的空窗口，则 Blood 最轻（**35 MiB**）。

```mermaid
xychart-beta
    title "启动后内存占用（越低越好，MiB）"
    x-axis ["Rust + Rune", "Blood", "Rust + Iced", "Rust + Slint"]
    y-axis "RAM (MiB)" 0 --> 100
    bar [58, 60, 71, 95]
    line [42, 35, 64, 85]
```

柱状图表示加载 TDLib 的完整聊天演示（`58`、`60`、`71`、`95` MiB）。折线表示不带 TDLib 的空窗口基线（`42`、`35`、`64`、`85` MiB）。

| 原型 | 空窗口 (MiB) | 空窗口 + TDLib (MiB) | 聊天演示 (MiB) | 聊天演示 + TDLib (MiB) | 聊天演示 + TDLib（图示） |
| --- | ---: | ---: | ---: | ---: | --- |
| **Rust + Rune** | **42** | **43** | **56** | **58** | `██████░░░░` 58 MiB |
| Blood | 35 | 37 | 58 | 60 | `██████░░░░` 60 MiB |
| Rust + Iced | 64 | 65 | 69 | 71 | `███████░░░` 71 MiB |
| Rust + Slint | 85 | 87 | 94 | 95 | `█████████░` 95 MiB |

这些是 **Apple Silicon macOS 测量结果**，并非跨平台数据。我们在 arm64 Mac（macOS 27.2.1）上使用 1000 × 700 窗口进行了 176 次启动（每行 1 次预热、10 次测量）。TDLib 模式会加载 `libtdjson` 1.8.72 并运行简短的文本解析器检查（`getTextEntities`）。

需要说明的是：这些数字测量的是启动约 3 秒后 macOS 的 *physical footprint*（单个进程报告的实际内存成本）。它们尚不能反映长期空闲 RAM、启动速度、滚动流畅度或真实账户同步情况。因此 Rust + Rune + TDLib 是领先候选，而非最终选择。详情见[完整基准报告](benchmarks/2026-12-27-ram.md)和[基准测试规程](benchmarks/README.md)。

<a id="how-it-works"></a>

## 工作原理

演示模式与实时 Telegram 模式完全分离。真实账户的消息不会与虚假演示聊天混在一起。

```mermaid
flowchart LR
    subgraph Demo["离线演示（Rune 的 --demo）"]
        A["运行演示原型<br/>（或运行 telerush-rune --demo）"] --> B["本地虚拟聊天<br/>（1,000 个聊天，无网络）"] --> C["macOS 演示窗口"]
    end

    subgraph Live["实时账户（Rune 默认）"]
        D["运行 TeleRush / telerush-rune"] --> E["本地 TDLib 1.8.72<br/>+ 本地 database.key"] --> F["Telegram 服务器"] --> G["实时收件箱窗口"]
    end
```

目前四种原型的比较如下：

| 原型 | 使用技术 | 侧边栏 | 草稿 | 模式 |
| --- | --- | --- | --- | --- |
| [Rune](app/Cargo.toml) | Rust + Rune | 虚拟化（仅渲染可见行） | 按聊天保存 | 实时登录（默认）和 `--demo` |
| [Blood](prototypes/blood/README.md) | Blood (`ui.app`, Clang 16+) | 1,000 个按钮（启动时全部创建） | 切换时清除 | 仅离线演示 |
| [Iced](prototypes/iced/README.md) | Rust + Iced 0.14 (`tiny-skia`) | 滚动列表 | 切换时清除 | 仅离线演示 |
| [Slint](prototypes/slint/README.md) | Rust + Slint 1.19.1 (`winit` + `FemtoVG`) | 滚动列表 | 切换时清除 | 仅离线演示（参见 Slint 许可证说明） |

<a id="inside-the-rune-app"></a>

## Rune 应用内

Rune 在 macOS 上的三栏窗口布局如下：

```text
┌────────┬──────────────────────┬──────────────────────────────────────────┐
│  All   │  Search chats...     │  Chat Title         Older  Newer  Latest │
│ Unread ├──────────────────────┼──────────────────────────────────────────┤
│ Pinned │ [AB] Alice     10:42 │  ┌─────────────────────────┐             │
│ Drafts │      See you at 5!   │  │ Alice                   │             │
│  Mute  │                      │  │ Did you check the build?│             │
│        │ [CD] Dev Team  09:15 │  └─────────────────────────┘             │
│        │      Draft: Pushing  │                  ┌─────────────────────┐ │
│        │                      │                  │ You                 │ │
│        │ [EF] Notes     Mon   │                  │ Yep, 58 MiB on Mac. │ │
│        │      Saved locally   │                  └─────────────────────┘ │
│  Diag  │                      ├──────────────────────────────────────────┤
│  Sets  │                      │  Message...                      [Send]  │
└────────┴──────────────────────┴──────────────────────────────────────────┘
```

| 区域 | Rune 提供的功能 |
| --- | --- |
| 导航与发现 | 窄文件夹栏（`All`、`Unread`、`Pinned`、`Drafts`、`Muted`、`Archived`）、聊天搜索、跨聊天全局消息搜索、按联系人或 `@username` 搜索 **New chat**、**Saved Messages** 快捷入口、排序、连接状态横幅、在线/最后上线状态，以及右键上下文菜单（置顶、静音、标为未读、归档、清除草稿、复制名称）。 |
| 阅读与消息 | 私聊、Groups、只读 Channels 和 Supergroup Forum Topics（各主题草稿隔离）。拖选复制、TDLib 富文本实体（粗体、斜体、等宽代码、预格式化块、剧透、链接、提及）、发送时 markdown 格式、回复/引用、转发选择器、快捷表情回应、置顶消息横幅、带高亮跳转至消息、互动式投票、置顶/取消置顶消息、就地 Edit 和 Delete、加入/离开聊天、服务器草稿同步及气泡右键菜单。 |
| 文件、媒体与安全 | Chat Info 及共享文件、带说明的照片/文档上传、拖放附件、粘贴剪贴板图片（macOS 上 `Cmd+Shift+V`）、内嵌照片缩略图和图片查看器（macOS、Linux、Windows 上的 BMP + OS 备用转换器）、Voice/Video/Video note/Sticker 卡片及下载和 **Open in player**、安全的 16 KiB 文本预览，以及打开任何网页链接前的确认提示。 |
| 设置与诊断 | 本地 Settings（macOS 上 `~/Library/Application Support/TeleRush/settings.json`），用于外观、文字大小、密度、侧边栏宽度和发送快捷键，以及按需打开的 Resources & Diagnostics 面板（`Cmd+Shift+D`）。 |

### 键盘快捷键

| 快捷键 | 功能 |
| --- | --- |
| `Cmd+1` 到 `Cmd+6` | 切换侧边栏文件夹（`All`、`Unread`、`Pinned`、`Drafts`、`Muted`、`Archived`） |
| `Alt+Up` / `Alt+Down` | 在筛选列表中切换到上一个或下一个聊天 |
| `Cmd+K` | 聚焦聊天搜索（窄窗口中切回侧边栏） |
| `Cmd+F` | 打开并聚焦聊天内消息搜索 |
| `Cmd+Shift+V` | 准备发送剪贴板中的 PNG 图片（macOS） |
| `Cmd+,` | 打开 Settings |
| `Cmd+Shift+D` | 切换 Resources & Diagnostics |
| `Escape` | 关闭打开的对话框、查看器、确认提示、Settings 或 Diagnostics |

<a id="trying-your-real-telegram-account"></a>

## 试用真实 Telegram 账户

> [!CAUTION]
> 不带 `--demo` 启动 Rune 会连接真实 Telegram 账户。发送的消息和文件会发给真实用户，加载历史或媒体会使用网络连接（或移动数据）。如果只想探索 UI，请传入 `--demo`。

1. 按上述方法构建 Rune，并设置[本地 TDLib 库](native/tdlib/README.md)。使用 `./app/target/release/telerush-rune --tdlib-check` 确认其正常运行（此操作不会连接 Telegram）。
2. 打包构建会在构建时包含 TeleRush 应用 API 密钥对。源码构建可以复用 Keychain 中已有的 API 密钥对；两者都没有时，该构建不会连接。
3. 打开 TeleRush（或运行 `./app/target/release/telerush-rune`）：

   ```sh
   ./app/target/release/telerush-rune
   ```

4. Rune 启动时会自动连接。内嵌密钥构建使用内置密钥对，不从 Keychain 读取 API 凭据，并将 TDLib 数据库密钥本地保存在 `~/Library/Application Support/TeleRush/database.key`（`0600`），因此数据库密钥不需要 Keychain 提示。如果之前已登录，会话可能无需重新扫描 QR 码即可恢复。
5. 如果出现 QR 码，请在手机上打开 Telegram，进入 **Settings > Devices > Link Desktop Device** 并扫描。如果启用了两步验证，只在密码栏输入密码。切勿分享登录 QR 码或截图。

关闭窗口会保留会话以便下次使用。登出只能确认 TeleRush 已在本地清除数据；不能保证 Telegram 服务器上的会话已撤销。请在手机上检查 **Settings > Devices**，并结束任何遗留的 TeleRush 会话（即使你取消了 QR 扫描）。测试前请阅读 [SECURITY.md](SECURITY.md)，并查看 [PRIVACY.md](PRIVACY.md) 了解本地存储、登出清理和通知。

<details>
<summary><strong>实时收件箱、文件限制、已读回执和通知提示</strong></summary>

先用 **Saved Messages** 进行安全的私人测试。发送前再次确认聊天标题，然后查看手机确认消息已送达。关闭窗口，使用 `--login` 重新打开，再点击 **Connect** 测试会话恢复。

实时收件箱支持私聊、普通群组、只读广播频道、超级群组论坛主题和归档聊天（`chatListArchive`）。不支持 Secret chats。使用历史记录控件加载较早消息、跳转到特定置顶/引用/搜索消息，或返回最新消息。本地历史记录有空缺不代表 Telegram 删除了内容。

仅当 Rune 窗口重新获得焦点时，屏幕上可见的收到消息才会触发已读回执。窗口保持焦点时滚动目前不会发送已读回执（详情见 [PRIVACY.md](PRIVACY.md)）。

上传前会检查文件大小：JPEG/PNG 照片最多 10 MiB，文档最多 20 MiB。上传完成前请勿改动文件。下载最多导出 20 MiB 到 `~/Downloads/TeleRush-*.download`（此上限适用于导出的文件，而非总网络流量或 TDLib 缓存）。请将收到的文件视为不可信内容。

桌面通知为可选功能，只会在 TeleRush 开启时显示。提醒会隐藏发送者、聊天和消息文本。如果 macOS 拦截横幅，请检查 Focus 和 System Settings > Notifications。本地 AppleScript 通知可能显示在 Script Editor 下，而非 TeleRush。

</details>

## 实用参数

| 参数 | 效果 |
| --- | --- |
| `(no flags)` | 在 Blood、Iced 和 Slint 中打开离线演示。在 Rune 中直接打开登录/聊天并自动连接（等同于 `--login`）。 |
| `--demo` | 在 Rune 中打开离线演示，包含 1,000 个虚假聊天（每个 100,000 条消息，每次显示 256 条）。 |
| `--empty` | 打开空白 1000 × 700 窗口，用于内存基线检查（适用于全部四种原型）。 |
| `--tdlib-check` | 不打开窗口，运行简短的离线 TDLib `getTextEntities` 解析器测试（需要[本地 TDLib 构建](native/tdlib/README.md)）。 |
| `--tdlib` | 先运行 `--tdlib-check`，再打开离线演示。仍不会登录 Telegram。 |
| `--login` | 显式打开 Rune 登录/聊天窗口（现在是不带参数启动时的默认行为）。 |

## 项目布局与本地检查

```text
telerush/
├── prototypes/
│   ├── rune/        # Rust + Rune（领先候选，支持选择性 --login）
│   ├── blood/       # Blood ui.app（见 prototypes/blood/README.md）
│   ├── iced/        # Rust + Iced 0.14（见 prototypes/iced/README.md）
│   └── slint/       # Rust + Slint 1.19.1（见 prototypes/slint/README.md）
├── fixtures/        # 共享虚假聊天生成器（见 fixtures/README.md）
├── native/tdlib/    # 本地 TDLib 1.8.72 构建和 smoke test（见 native/tdlib/README.md）
├── benchmarks/      # 启动采样器、runner 和 RAM 报告（见 benchmarks/README.md）
├── docs/branding/   # 品牌资源（SVG 字标、应用图标、社交预览图）
└── release/         # 离线本地打包和许可证检查（见 release/README.md）
```

在项目根目录运行以下快速离线检查，不会打开任何窗口：

```sh
cargo test --offline --locked --manifest-path fixtures/Cargo.toml
python3 -B -m unittest discover -s benchmarks
```

也可以从本地 CSV 重新计算基准摘要，而不启动应用：`python3 -B benchmarks/compare.py --summary <csv>`。单独构建或测试各原型，请见 [CONTRIBUTING.md](CONTRIBUTING.md)。

<a id="where-the-project-is-headed"></a>

## 项目未来方向

```mermaid
flowchart LR
    S1["1. Four offline demos<br/>& 176 RAM tests (Done)"] --> S2["2. Virtualize Blood<br/>sidebar (Next)"]
    S2 --> S3["3. Measure idle RAM,<br/>CPU & scroll speed"]
    S3 --> S4["4. Pick the final<br/>desktop toolkit"]
```

如果你愿意参与，当前最需要的帮助包括：

- 虚拟化 Blood 侧边栏，以便在相同的 1,000 聊天列表上与 Rune 公平比较。
- 测量持续空闲 RAM 和 CPU、启动时间及滚动流畅度。
- 在 macOS 浅色和深色外观下测试键盘导航与 VoiceOver。

完整计划见 [ROADMAP.md](ROADMAP.md)，离线构建规则见 [CONTRIBUTING.md](CONTRIBUTING.md)，界面检查见 [DESIGN.md](DESIGN.md)。

## 文档与链接

| 文档 | 内容 |
| --- | --- |
| [ROADMAP.md](ROADMAP.md) | 已完成事项、下一步和实时测试范围 |
| [DESIGN.md](DESIGN.md) | 颜色、间距、键盘控制和验收检查 |
| [BRANDING.md](BRANDING.md) | 官方品牌标识、颜色 token、logo 资源和语气指南 |
| [CONTRIBUTING.md](CONTRIBUTING.md) | 离线构建规则、原型命令和变更报告方式 |
| [SECURITY.md](SECURITY.md) | 账户安全、Keychain/API 处理、本地数据和私密报告 |
| [PRIVACY.md](PRIVACY.md) | 存储、诊断轮询、登出清理和当前限制 |
| [CHANGELOG.md](CHANGELOG.md) | Alpha 状态和未发布的 Rune 更新 |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) | 社区行为规范 |
| [benchmarks/2026-12-27-ram.md](benchmarks/2026-12-27-ram.md) | 完整 RAM 基准报告和设置详情 |
| [release/README.md](release/README.md) | Apple Silicon 本地打包步骤和发布检查清单 |

<a id="status-and-license"></a>

## 状态和许可证

TeleRush 是早期 alpha 阶段的实验性项目。GitHub Releases 为三个平台提供打包产物：

- **macOS（Apple Silicon，主要基准测试平台）：** `TeleRush-<tag>-arm64.dmg` 和 `TeleRush-<tag>-arm64.zip`，包含 `TeleRush.app`（`io.github.fajrizky.telerush`）。构建采用 ad-hoc 签名供个人测试，未使用 Developer ID 签名，也未经过 Apple 公证。
- **Linux（`x86_64`，早期/实验性）：** `TeleRush-<tag>-linux-x86_64.tar.gz`（`telerush-rune` + `libtdjson.so`）。
- **Windows（`x86_64`，早期/实验性）：** `TeleRush-<tag>-windows-x86_64.zip`（`telerush-rune.exe` + `tdjson.dll`）。

每个发布版本都会同时发布校验和文件 `SHA256SUMS`。也可以使用上文离线命令从源代码本地构建。请注意，Linux 和 Windows 构建尚未像 Apple Silicon macOS 那样进行基准测试或深入的实时会话测试。

项目位于 `Fajrizky/telerush`，采用 [Apache-2.0](LICENSE) 许可证开源。如果你计划自行发布 Slint 原型，请先查看 [prototypes/slint/README.md](prototypes/slint/README.md)，因为 Slint 有自己的许可规则。
