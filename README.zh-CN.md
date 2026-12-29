<p align="center">
  <img src="public/open task manager.svg" width="72" alt="Open Task Manager 徽标" />
</p>

<h1 align="center">Open Task Manager（中文增强版）</h1>

<p align="center">
  一款快速、开源的进程与性能监视器：沿用 Windows&nbsp;11 任务管理器的布局，
  用 <a href="https://tauri.app">Tauri</a> 和 Rust 重写（而非 Electron），支持 Linux、Windows
  和 macOS。既提供桌面应用，也提供终端界面 <code>otm</code>。
</p>

<p align="center">
  <a href="https://github.com/SuMuxi66/Open-Task-Manager">SuMuxi66/Open-Task-Manager</a>（中文增强分支） ·
  <a href="#安装">安装</a> ·
  <a href="#中文增强版更新一览">更新内容</a> ·
  <a href="#功能">功能</a> ·
  <a href="#开发">开发</a> ·
  <a href="README.md">English</a>
</p>

> 本仓库（分支 `wip/zh-cn-full`）是原作者
> [sabaoongfx/Open-Task-Manager](https://github.com/sabaoongfx/Open-Task-Manager)
> 的简体中文增强分支。界面默认跟随系统语言（中文系统显示中文），也可以在「设置」页随时切换
> 简体中文 / English。下面「中文增强版更新一览」列出的功能是本分支新增或增强的内容，
> 上游官方安装包不包含这些改动。

---

<p align="center">
  <img src="docs/zh-CN/processes-real.png" width="80%" alt="中文进程页：真实进程图标、分组、搜索与排序" />
  <br />
  <img src="docs/zh-CN/context-menu.png" width="80%" alt="性能页 CPU 右键菜单：更改图形、显示内核时间、图形摘要视图、查看与复制" />
  <br />
  <img src="docs/zh-CN/settings.png" width="80%" alt="设置页：语言、主题、强调色、界面密度、默认启动页与刷新间隔" />
</p>

## 中文增强版更新一览

### 界面与本地化

- **完整简体中文**：桌面应用与 `otm` 终端界面全部页面、表头、状态、右键菜单、设置项均已汉化；
  首次启动跟随系统语言，设置页可切换简体中文 / English。
- **真实进程图标（Windows）**：从进程可执行文件提取系统 32×32 图标（PNG `data:` URL，按可执行
  文件路径缓存）；读不到图标时回退到内置品牌图标或字母占位。
- **中文文档与截图**：重写 `README.zh-CN.md`，并更新 `docs/zh-CN/` 下的中文界面截图。

### 性能页：补齐任务管理器级别的详情

性能页现在根据真实硬件动态生成资源卡片；点击任意卡片可查看实时图表和完整规格。Windows 上
已接入原生系统 API，非 Windows 平台对应字段显示为 `—` 或 `0`。

| 页面 | 主要更新 |
| ---- | -------- |
| **CPU** | 紧凑的逻辑处理器小图网格；利用率、速度、进程、线程、句柄、正常运行时间；基准速度、插槽、内核、逻辑处理器、虚拟化、虚拟机监控程序、L1/L2/L3 缓存；可切换「总体利用率」大图 |
| **CPU 右键菜单** | `将图形更改为(H) >`（总体利用率 / 逻辑处理器）、`显示内核时间(K)`、`图形摘要视图(W)`、`查看(V) >`（直接跳到其他资源）、`复制(C)` / `Ctrl+C`；双击图表也可切换摘要视图 |
| **内核时间** | 通过 Windows PDH `\Processor(*)\% Privileged Time` 真实采集系统总体与每个逻辑核心的内核时间，在总体图和每核心小图上叠加显示深蓝色内核曲线 |
| **内存** | 使用中、可用、已提交/提交上限、已缓存、分页池、非分页池、总计、交换使用；速率（MT/s）、插槽、外形规格、为硬件保留的内存 |
| **磁盘** | 按实际磁盘列卡片；型号、总线类型（NVMe/SATA/USB 等）、系统磁盘、页面文件、容量、已格式化；活动时间大图 + 读写双线图；活动时间、平均响应时间、读取速度、写入速度 |
| **Wi-Fi / 网络** | 适配器名称、描述、SSID、连接类型（802.11ax 等）、IPv4、IPv6、信号强度（信号格 + 百分比）；吞吐量接收/发送双线图；自动过滤 Hyper-V/WSL 等虚拟或未连接适配器 |
| **GPU** | 利用率/显存历史图；专用 GPU 内存、GPU 内存、共享 GPU 内存、温度；驱动版本与日期、DirectX 版本（如 `12 (FL 12.2)`）、物理位置、为硬件保留的内存 |

<p align="center">
  <img src="docs/zh-CN/gpu-detail.png" width="49%" alt="GPU 详情页" />
  <img src="docs/zh-CN/disk-detail.png" width="49%" alt="磁盘详情页" />
  <br />
  <img src="docs/zh-CN/wifi-detail.png" width="49%" alt="Wi-Fi 详情页" />
  <img src="docs/zh-CN/memory-detail.png" width="49%" alt="内存详情页" />
</p>

### 设置页

设置页新增 6 组外观与行为设置，即时生效并保存在本地（`localStorage`）：

- **语言**：简体中文 / English。
- **主题**：跟随系统 / 浅色 / 深色。
- **强调色**：蓝、绿、紫、粉、橙 5 种强调色，可配合深浅主题使用。
- **界面密度**：标准 / 紧凑；紧凑模式缩小行高与字号，一屏显示更多内容。
- **默认启动页**：进程 / 性能 / 详细信息。
- **刷新间隔**：1 秒、1.5 秒、3 秒、5 秒；图表横轴会自动按 `60 × 刷新间隔` 换算为对应秒数。

<p align="center">
  <img src="docs/zh-CN/settings.png" width="48%" alt="设置页：浅色 + 标准密度" />
  <img src="docs/zh-CN/settings-dark-compact.png" width="48%" alt="设置页：深色 + 橙色强调色 + 紧凑密度" />
</p>

## 它是什么

Open Task Manager 展示你的电脑此刻正在做什么：哪些进程在运行，每个进程占用了多少
CPU、内存和磁盘，以及系统整体 CPU、内存、磁盘、网络和 GPU 活动的实时滚动历史。

它有两种形态，共用同一套 Rust 后端，通过 [`sysinfo`](https://crates.io/crates/sysinfo)
crate 和 Windows 原生 API 直接从操作系统读取进程与硬件数据：

- **桌面应用**：使用系统 WebView 的原生窗口（不打包 Chromium）。
- **`otm`**：把同样的八个标签页搬进终端界面，适合 SSH 会话、服务器，或者任何生活在
  终端里的人。

没有遥测，没有后台服务。

## 安装

> 本分支目前没有单独发布安装包，推荐从源码构建（见下方「从本分支构建」）。下面保留上游原版
> 的安装方式，适合想直接使用官方原版的用户；上游安装包**不包含**本 README 中列出的中文增强功能。

### 从本分支构建（中文增强版）

需要 Node.js 18+、Rust stable 及对应平台的 Tauri 构建依赖（见[开发](#开发)）：

```bash
git clone -b wip/zh-cn-full https://github.com/SuMuxi66/Open-Task-Manager.git
cd Open-Task-Manager
npm install
npm run tauri build -- --no-bundle
```

Windows 生成的可执行文件在 `target/release/open-task-manager.exe`；也可以先运行
`npm run tauri dev` 直接体验中文增强版。

<details>
<summary>上游原版安装方式（Linux 软件包、Windows/macOS 安装包、单独安装 otm）</summary>

在 Linux 上，每个安装包都会同时装上**两个**应用：桌面应用（应用菜单里的 **Open Task Manager**，
或命令 `open-task-manager`）和终端界面（`otm`）。

#### Ubuntu、Debian、Linux Mint、Pop!_OS（apt）

Ubuntu 22.04+ 或 Debian 12+，x86_64。添加一次带签名的软件源：

```bash
sudo curl -fsSL -o /usr/share/keyrings/open-task-manager.asc \
  https://sabaoongfx.github.io/Open-Task-Manager/KEY.asc
sudo tee /etc/apt/sources.list.d/open-task-manager.sources > /dev/null <<'SOURCES'
Types: deb
URIs: https://sabaoongfx.github.io/Open-Task-Manager
Suites: stable
Components: main
Signed-By: /usr/share/keyrings/open-task-manager.asc
SOURCES
sudo apt update && sudo apt install open-task-manager
```

#### Arch Linux、Manjaro、EndeavourOS（pacman）

```bash
curl -fsSL https://sabaoongfx.github.io/Open-Task-Manager/KEY.asc | sudo pacman-key --add -
sudo pacman-key --lsign-key "Open Task Manager packages"
printf '\n[open-task-manager]\nServer = https://sabaoongfx.github.io/Open-Task-Manager/arch/$arch\n' \
  | sudo tee -a /etc/pacman.conf
sudo pacman -Syu open-task-manager
```

#### Fedora、openSUSE 及其他发行版

从[最新版本](https://github.com/sabaoongfx/Open-Task-Manager/releases/latest)下载 `.rpm`、`.deb`
或 `.AppImage`。

#### Windows / macOS

Windows 从[最新版本](https://github.com/sabaoongfx/Open-Task-Manager/releases/latest)下载 `.exe`
或 `.msi`；macOS 下载对应架构的 `.dmg`。这些安装包尚未签名/公证，首次打开可能需要按系统提示放行。

#### 只要 `otm`（仅终端）

从[最新版本](https://github.com/sabaoongfx/Open-Task-Manager/releases/latest)下载对应平台的
`otm` 压缩包，或者用 Rust 构建：

```bash
cargo install --locked --git https://github.com/sabaoongfx/Open-Task-Manager otm
```

</details>

## 功能

### 进程

- **按名称分组**：同一应用的多个实例（例如 `Google Chrome (5)`）会折叠成一行，
  CPU / 内存 / 磁盘为合计值；点击该行或箭头即可展开查看每个实例。
- **应用与后台进程**：与 Windows 任务管理器相同的分类方式，基于常见的服务/守护进程
  名称模式。
- **真实进程图标（Windows）**：优先显示可执行文件自带的系统图标，其余回退到内置品牌图标
  或字母占位。
- **搜索、排序、选择**：按名称、PID 或发布者筛选列表，可按任意列排序（名称 / PID / CPU /
  内存 / 磁盘 / GPU 等），点击行即可选中。
- **右键结束任务**：每一行以及展开后的子行都有右键菜单。
- **效率模式**：切换紧凑行高，方便浏览长列表。
- **CPU / 磁盘热力着色**：越繁忙的进程高亮越明显，按当前可见的最繁忙进程相对缩放。

### 性能

- **动态资源卡片**：CPU、内存、按实际磁盘生成的磁盘卡片、Wi-Fi / 网络卡片，以及检测到的
  GPU 卡片；每张卡片带实时迷你曲线和当前读数。
- **CPU 详情**：紧凑的逻辑处理器小图网格（自适应核心数）；利用率、速度、进程、线程、句柄、
  正常运行时间，以及基准速度、插槽、内核、逻辑处理器、虚拟化、虚拟机监控程序、L1/L2/L3 缓存。
- **CPU 图形视图与右键菜单**：
  - `将图形更改为(H) >`：在「总体利用率」大图和「逻辑处理器」小图网格之间切换；
  - `显示内核时间(K)`：真实采集 Windows 内核（特权）时间，在总体图和每核心图上叠加显示；
  - `图形摘要视图(W)`：只保留图表，隐藏资源列表、标题和摘要，再次右键或双击图表恢复；
  - `查看(V) >`：在 CPU、内存、磁盘、Wi-Fi、GPU 之间快速切换；
  - `复制(C)` / `Ctrl+C`：把当前详情页的文本复制到剪贴板。
- **内存详情**：已提交/提交上限、已缓存、分页池、非分页池、速率、插槽、外形规格、为硬件保留
  的内存。
- **磁盘详情**：型号、总线类型、系统磁盘、页面文件、容量/已格式化；活动时间、平均响应时间、
  读取与写入速度；活动时间图与读写双线图。
- **Wi-Fi / 网络详情**：适配器名称、描述、SSID、连接类型、IPv4、IPv6、信号强度；发送/接收
  吞吐量双线图。
- **GPU 详情**：利用率与显存历史图、专用/共享 GPU 内存、温度、驱动版本与日期、DirectX 版本、
  物理位置、为硬件保留的内存。
- **可调历史窗口**：默认每 1.5 秒采样一次、保留 60 个采样点；在设置中修改刷新间隔后，
  图表时间轴自动换算（例如 1 秒 → 60 秒，3 秒 → 180 秒）。

### 设置

- 语言（简体中文 / English）
- 主题（跟随系统 / 浅色 / 深色）
- 强调色（蓝 / 绿 / 紫 / 粉 / 橙）
- 界面密度（标准 / 紧凑）
- 默认启动页（进程 / 性能 / 详细信息）
- 刷新间隔（1 / 1.5 / 3 / 5 秒）

所有选项即时生效并持久化到本地存储。

### 详细信息与用户

- **详细信息**：扁平、可排序的进程列表，显示每个进程的真实状态和所属用户（通过
  `sysinfo` 获取）。右键可结束任务。
- **用户**：按所属账户分组的进程，显示每个用户的实时 CPU / 内存 / 磁盘合计；
  展开某个用户即可看到其各个进程。

### 启动应用与服务

- **启动应用**：解析自 `/etc/xdg/autostart` 和 `~/.config/autostart` 的真实自启动项，
  支持启用 / 禁用（只更新应用自身的视图，不会改动你真实的自启动配置）。
- **服务**（Linux）：来自系统管理器和用户管理器（`systemctl --user`）的真实 systemd
  单元，带范围、描述和状态。失败的单元排在最前并在标题栏计数，任何类型的单元都会统计
  （失败的 timer 或 mount 也算，不只是 service）。启动 / 停止目前仅作用于界面；见[路线图](#路线图)。

### 磁盘使用情况

类似 WinDirStat 的磁盘占用视图。打开该标签页会立即扫描你的主文件夹；也可以选择驱动器
或输入任意路径来扫描别处。

- **文件夹树**：最大的排在最前，显示大小、占父文件夹的百分比和文件数。
- **文件类型**：每种扩展名占用的空间和文件数；最大的八种会分配颜色。
- **矩形树图**：每个文件是一块按字节数决定大小、按类型着色的色块。悬停查看名称和大小，
  点击可在树中定位，选择某个扩展名可描边显示它的所有文件。
- 右键点击文件夹可以只扫描该文件夹、在文件管理器中打开它，或复制其路径。

大小是在磁盘上实际分配的字节数（即 `du` 报告的数值），硬链接只计一次；扫描与 `du -x`
一样停留在起始文件系统内，因此扫描 `/` 不会跑进 `/proc`、其他驱动器或网络挂载点。
全程只读：不会删除任何东西。

### 应用历史记录

每个应用真实的累计 CPU 时间，从应用启动时开始统计（不跨重启保存），并提供真正可用的
「删除使用历史记录」操作。

### 终端界面（`otm`）

在终端里提供同样的八个标签页，与桌面应用使用完全相同的数据采集：可展开的分组进程、
筛选、排序、带确认提示的结束任务、CPU / 内存 / 磁盘 / 网络的盲文点阵曲线，以及鼠标支持
（点击标签页、表头和行；滚轮滚动）。终端界面同样支持简体中文。在程序内按 `?` 查看全部按键
绑定；常用按键如下：

| 按键                   | 操作                                 |
| ---------------------- | ------------------------------------ |
| `Tab` / `1`–`8`        | 切换标签页                           |
| `↑↓` / `j k`           | 移动选中项                           |
| `→ ←` / `Enter`        | 展开 / 折叠分组                      |
| `/`                    | 按名称筛选                           |
| `s` / `S`              | 下一个排序列 / 反向排序              |
| `x` / `Delete`         | 结束任务（会先要求确认）             |
| `r`                    | 重置应用历史记录 / 重新加载启动应用与服务 / 重新扫描磁盘使用情况 |
| `o` / `Backspace`      | 磁盘使用情况：扫描选中的文件夹 / 上一级文件夹 |
| `q`                    | 退出                                 |

`otm --interval 1000` 可修改刷新间隔（毫秒，默认 1500，最小 250）。
磁盘使用情况标签页第一次打开时，扫描启动 `otm` 时所在的文件夹（类似 `ncdu`）。
`otm disk [PATH]` 不进入全屏界面，直接执行同样的扫描：打印总量、最大的项目以及最大的
文件类型后退出（路径无法扫描时状态码为 1），因此适合在脚本和纯 SSH 环境里使用。
启动应用和服务在 `otm` 中是只读的：目前没有启用/禁用或启动/停止。

## 路线图

- 让服务（启动/停止）和启动应用（启用/禁用）真正作用于系统，而不只是应用自身的视图。
- 跨重启保存应用历史记录。
- Windows 和 macOS 的已签名安装包。
- 发布到 AUR（软件包已就绪，等待 AUR 账号注册重新开放）。
- 为非 Windows 平台补齐 CPU / 内存 / 磁盘 / 网络 / GPU 的详细字段和内核时间采集。

## 技术栈

| 层次           | 选择                                              |
| -------------- | ------------------------------------------------- |
| 界面           | React 19 + TypeScript，纯 CSS（无框架）           |
| 构建工具       | Vite                                             |
| 桌面外壳       | [Tauri 2](https://tauri.app)                      |
| 终端界面       | [ratatui](https://ratatui.rs) + crossterm        |
| 系统数据       | Rust + [`sysinfo`](https://crates.io/crates/sysinfo)；Windows 原生 API（DXGI、PDH、SetupAPI、D3DKMT、IP Helper、Native Wi-Fi 等） |
| 测试           | [Playwright](https://playwright.dev)、`cargo test`、Clippy |
| Linux 软件包   | GitHub Pages 上带签名的 apt（`reprepro`）和 pacman（`repo-add`）软件源 |

前端也可以在普通浏览器里独立运行（`npm run dev`），使用生成的模拟快照
（见 `src/mockData.ts`），因此没有 Rust 工具链也能开发界面——只有当应用检测到自己确实
运行在原生外壳中时，才会调用真实的 Tauri 后端。

## 开发

### 前置要求

- [Node.js](https://nodejs.org/) 18+ 和 npm
- [Rust](https://www.rust-lang.org/tools/install)（stable 工具链）：原生应用和 `otm`
  需要；只做前端的话只需要 Node
- Tauri 的平台构建依赖——请参见
  [Tauri 前置要求指南](https://tauri.app/start/prerequisites/)

### 安装依赖

```bash
npm install
```

### 在浏览器中运行（模拟数据，无需 Rust）

```bash
npm run dev
```

在 `http://localhost:1420` 启动 Vite 开发服务器。进程和硬件数据是模拟的——适合快速调整布局和样式。

### 作为原生桌面应用运行（真实系统数据）

```bash
npm run tauri dev
```

编译 Rust 后端并打开使用真实系统数据的原生窗口，前端和后端都支持热重载。

### 运行终端界面（`otm`）

```bash
cargo run -p otm            # 调试构建，真实系统数据
cargo install --path tui    # 或者把本地构建装进 PATH 作为 `otm`
```

只需要 Rust 工具链：不需要 Node，也不需要 WebView。

### 构建发布版二进制

```bash
npm run tauri build
```

安装包输出到 `target/release/bundle/`；如果只需要可执行文件，可使用：

```bash
npm run tauri build -- --no-bundle
```

Windows 产物为 `target/release/open-task-manager.exe`。Linux 的 `.deb` 和 `.rpm` 也会包含 `otm`
（`beforeBundleCommand` 会在打包前先构建它）。

### 运行测试套件

```bash
npx playwright test        # 前端：浏览器中基于模拟数据运行（74 项）
cargo test --workspace     # Rust：otm-core、Tauri 外壳与 otm
cargo clippy --workspace --all-targets --locked -- -D warnings
```

Playwright 测试套件（`tests/`）在浏览器中基于模拟数据后端驱动应用，覆盖标签页导航、
进程表（分组、搜索、排序、右键菜单、效率模式）、详细信息和用户、启动应用、服务、磁盘使用、
设置页（主题 / 强调色 / 密度 / 默认页 / 刷新间隔 / 中文文案）以及性能图表（CPU 右键菜单、
总体利用率/逻辑处理器切换、内核时间叠加、图形摘要视图、查看子菜单、复制和中文翻译）。
Rust 测试覆盖后端（包括真实 exe 图标提取、PDH/DXGI/磁盘/网络采集解析等）并通过 ratatui
测试后端渲染 `otm` 的每个标签页。

### 发布流程

1. 更新 `package.json`、根目录 `Cargo.toml` 和 `src-tauri/tauri.conf.json` 里的版本号，
   并在 `packaging/linux/io.github.sabaoongfx.OpenTaskManager.appdata.xml` 中新增一条 `<release>` 记录。
2. 推送一个 `v*` 标签。`release.yaml` 会构建所有安装包和 `otm` 压缩包，生成一个草稿
   GitHub Release。每个文件还会以不带版本号的名字额外上传一份（例如
   `Open-Task-Manager-x64-setup.exe`），这样 `releases/latest/download/…` 链接永远是最新版本。
3. 发布该草稿。随后 `publish-linux.yaml` 会在 GitHub Pages 上重建带签名的 apt 和 pacman
   软件源，Linux 用户就能通过包管理器收到更新。

## 项目结构

```
src/                  React 前端
  App.tsx             应用主外壳：侧边栏、标签页、轮询、右键菜单
  App.css             全部样式（:root 中的设计变量，适配明暗主题、强调色、密度）
  i18n.ts             中英文字典与语言切换（桌面应用 + 设置页文案）
  preferences.ts      主题 / 强调色 / 密度 / 默认页 / 刷新间隔的持久化设置
  Settings.tsx        设置页：语言、外观、界面密度、默认启动页、刷新间隔
  Performance.tsx     性能页：动态资源卡片、CPU/内存/磁盘/Wi-Fi/GPU 详情、右键菜单、内核时间叠加
  DiskUsage.tsx       磁盘使用情况标签页：文件夹树、扩展名列表、缓冲矩形树图
  ContextMenu.tsx     通用右键菜单组件
  processIcons.ts     进程图标获取与前端缓存（优先系统图标）
  mockData.ts         用于浏览器模式和测试的模拟快照
  types.ts            快照/进程/硬件详情共用的 TypeScript 类型
  icons.tsx, appIcons.tsx   UI 图标 + 各应用的品牌图标匹配

core/                 otm-core：全部系统数据采集，桌面应用与 TUI 共用
  src/lib.rs          Monitor::snapshot()、跨平台进程/网络/磁盘数据
  src/gpu.rs          Windows GPU 采集（DXGI / PDH / SetupAPI / D3D12 / D3DKMT 温度）
  src/sys_details.rs  Windows CPU 与内存详情、内核时间（PDH `\Processor(*)\% Privileged Time`）
  src/disk_net.rs     Windows 磁盘型号/活动时间/响应时间与 Wi-Fi 适配器信息
  src/disk_usage.rs   磁盘占用扫描（rayon）
  src/services.rs / startup.rs   服务与自启动项

src-tauri/            Tauri 外壳
  src/lib.rs          对 otm-core 的薄层 #[tauri::command] 包装（get_snapshot / kill_process / get_process_icons 等）
  src/icons.rs        Windows 可执行文件图标提取（SHGetFileInfoW + GDI + PNG）
  tauri.conf.json     窗口大小、打包配置

tui/                  otm：终端界面（ratatui + crossterm），已汉化

tests/                Playwright 端到端测试（含 settings.spec.ts）
packaging/            Linux 打包：AUR PKGBUILD、apt 软件源配置、pacman 软件源脚本、桌面入口
.github/workflows/    release.yaml（安装包 + otm），publish-linux.yaml（apt/pacman 软件源）
website/              otm.sabaoon.dev 上的静态站点
docs/                 README 截图；docs/zh-CN/ 为中文增强版截图
```

## 它是如何与操作系统通信的

前端按设置的刷新间隔轮询 Tauri 命令 `get_snapshot`（默认 1.5 秒）；`otm` 则以相同间隔
直接调用同一个 `otm-core` 函数（`Monitor::snapshot()`）。每次快照会：

1. 通过 `sysinfo` 刷新 CPU、内存、进程、磁盘和网络状态。
2. 根据与上次轮询的差值计算每个进程的磁盘 I/O 速率和系统整体的网络吞吐量。
3. 在 Windows 上补充原生 API 数据：
   - **GPU**：DXGI 枚举适配器并读取显存，PDH 读取利用率，SetupAPI 读取驱动版本/日期，
     D3D12 探测 DirectX 功能级别，D3DKMT 读取驱动温度；
   - **CPU / 内存**：`GetPerformanceInfo`、PDH `\Memory\*` 与 `\Processor(*)\% Privileged Time`
     （内核时间）、注册表、CPUID 与 SMBIOS 读取型号、缓存、插槽、速率等静态规格；
   - **磁盘**：`IOCTL_STORAGE_QUERY_PROPERTY` 读取型号与总线类型，PDH 读取活动时间、
     读写字节/秒和平均响应时间；
   - **Wi-Fi / 网络**：IP Helper `GetAdaptersAddresses` 与 Native Wi-Fi 读取适配器、
     SSID、802.11 类型、IP 地址和信号质量；
   - **进程图标**：通过 `SHGetFileInfoW` 获取可执行文件的 32×32 图标并转换为 PNG 缓存。
4. 把所有内容序列化成一个 JSON 快照供前端直接渲染（`otm` 直接使用 Rust 结构体）。

结束任务会调用第二个命令 `kill_process`，传入一个 PID。进程列表的图标由
`get_process_icons` 单独批量获取；配置中也支持在没有真实图标时回退到内置品牌图标。

磁盘使用情况标签页每次扫描调用一次 `scan_disk`。`otm-core` 用 rayon 并行遍历文件夹，
然后把小于总量 1/10,000 的项目按文件夹折叠成一条「N 个较小项目」，这样即使扫描整个
驱动器也只返回几千个节点而不是几百万个。扫描进行期间，前端会轮询 `disk_scan_progress`
获取实时文件计数，并可通过 `cancel_disk_scan` 停止扫描。

在 Linux 上，进程名来自 `/proc/[pid]/comm`，它们总是小写且常用连字符（例如 `chromium`、
`task-manager`）。后端会把这些名字美化成首字母大写的形式（`Chromium`、`Task Manager`）
——但仅当原始名字中还没有大写字母时才这么做，因此本身已格式化好的名字
（`NetworkManager`、`Xorg`）会原样保留。

## 许可证

[MIT](LICENSE)