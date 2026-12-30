# Clipb

[English](README.md) | 简体中文

一个小巧的 macOS / Windows 剪贴板历史工具。平时安静地待在菜单栏（或系统托盘）里，需要时才出现。所有内容只保存在你的电脑上：没有账号、云端或遥测。

使用 Tauri 2、React、TypeScript、Rust 和 SQLite 开发。

> **当前状态：** 在 macOS 上开发和测试。Windows 版使用同一套代码，但还没有在真实机器上测试过。

## 安装

从 [Releases 页面](https://github.com/AI4Alpha/clipb/releases)下载最新版本。

- **macOS 11 及以上（苹果芯片和 Intel 都支持）：** 打开 `.dmg`，把 Clipb 拖进“应用程序”。Clipb 没有经过苹果公证，首次打开会被拦截：先尝试打开一次，再到“系统设置 → 隐私与安全性”中点“仍要打开”。也可以运行 `xattr -dr com.apple.quarantine /Applications/Clipb.app`。
- **Windows（测试版）：** 运行 `.exe` 安装程序。如果出现 SmartScreen 提示，选择“更多信息 → 仍要运行”。

目前没有自动更新。更新时请先退出 Clipb，再用新版覆盖旧版。

## 功能

- **保存你复制的内容：** 文字、富文本、图片和文件。
- **快捷列表：** 点击菜单栏图标，弹出带搜索的小列表。选一条，就会粘贴到你刚才使用的应用里。
- **主窗口：** 浏览、搜索、复制和删除全部历史，以及修改设置。
- **键盘操作：** `⌘⇧V`（macOS）或 `Ctrl+Shift+V`（Windows）打开主窗口；`↑` `↓` 选择，回车复制，`Esc` 先清空搜索，再收起窗口。
- **不打扰：** 可以开机静默启动，不弹窗口。macOS 上只有主窗口打开时才显示 Dock 图标。
- **保留多少由你决定：** 500 至 10,000 条、自定义条数或永不删除。设置里会显示占用的硬盘空间，删除后立即释放。
- **支持英文和简体中文：** 默认跟随系统语言，也可以在设置里选择。

## 使用

1. 启动 Clipb，复制任意内容，一秒内就会出现在历史中。
2. 点击菜单栏图标，再点一条记录即可粘贴；也可以在主窗口中复制。
3. 关闭窗口只是收起。要退出，请点快捷列表底部的“退出 Clipb”。

复制敏感内容前，可以在快捷列表中选择“暂停记录”，或在设置里关闭“记录剪贴板”。暂停期间复制的内容，恢复后也不会补存。

### macOS 上的自动粘贴

在快捷列表中选一条后，Clipb 会替你按下 `⌘V`，这需要 macOS 授权。没有授权时内容仍会复制好，自己粘贴即可。

1. 在快捷列表或设置中点“去授权”，系统设置会自动打开。
2. 在列表中启用 Clipb。如果没有列出，点 **+** 从“应用程序”中添加。

macOS 27.3 及以后，这个页面由“辅助功能”改为“系统与App保护覆盖”，Clipb 必须手动添加，并允许控制所有 App。

Clipb 没有使用开发者证书签名，macOS 会把授权绑定到某一次构建。**每次更新后都需要重新授权**，即使旧条目看起来仍是开启的。点“去授权”会先清除这条失效的旧记录。

只有原来的应用回到前台时，Clipb 才会粘贴。如果没有成功，内容会留在剪贴板里，原因显示在快捷列表顶部。在 Windows 上，当前控件还必须表明自己是可编辑的文本框。Clipb 不会按回车，但终端等应用可能会自行执行粘贴的多行内容。

### 开机启动

在设置里打开即可，不需要管理员权限。开关直接反映系统的设置，所以在系统登录项中移除 Clipb 后，这里也会变为关闭。

登录项保存的是应用的完整路径。移动 Clipb 后，请把开关关掉再打开一次。运行开发版时不要打开它。

## 保存范围

| 复制的内容 | 保存什么                                 | 上限                    |
| ---------- | ---------------------------------------- | ----------------------- |
| 文字       | 完整文字，包括空格和换行                 | 1 MB，超出不记录        |
| 格式       | HTML 和 RTF（Windows 仅 HTML），可以关闭 | 各 5 MB，超出只保留文字 |
| 图片       | 完整图片和一张小缩略图                   | PNG 50 MB，超出不记录   |
| 文件       | 只保存位置，不保存内容                   | —                       |

- 一次复制同时包含多种内容时，只保存一种，顺序是文件、文字、图片。因此表格单元格会保存为文字。
- 文件移动或删除后，就不能再从历史中复制。
- 再次复制相同内容，只会把它移到最前面，不会重复添加。
- Clipb 每秒检查两次剪贴板。半秒内连续复制多次，可能只保存最后一次。
- 在 macOS 上，会跳过被应用标记为隐藏、临时或自动生成的内容。多数密码管理器会这样标记，但不是所有应用都会。

## 隐私与数据

历史记录**没有加密**，保存在以下目录；在 macOS 上只有当前用户可以读取：

- macOS：`~/Library/Application Support/dev.ai4a.clipb/`
- Windows：`%APPDATA%\dev.ai4a.clipb\`

备份时请先退出 Clipb，再复制整个目录。早期版本使用 `com.clipb.desktop`，首次启动新版时会自动移动过来。

除此之外，Clipb 只写入以下内容，其中都不含剪贴板内容：

- 开机启动项（开启时）：macOS 为 `~/Library/LaunchAgents/Clipb.plist`，Windows 为注册表 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下的 `Clipb` 值。
- 所选的界面语言，保存在网页视图自己的存储中。

删除记录不会清空系统剪贴板，也不会删除备份中的副本。

## 开发

需要 Node.js 22、npm 和 Rust。Rust 版本由 `rust-toolchain.toml` 固定。

- **macOS：** 运行 `xcode-select --install` 安装 Xcode Command Line Tools。
- **Windows：** 安装 Visual Studio Build Tools 的“使用 C++ 的桌面开发”工作负载，以及 WebView2 Runtime。详见 [Tauri 环境要求](https://v2.tauri.app/start/prerequisites/)。

```sh
npm ci
npm run desktop
```

`npm run dev` 只在浏览器中显示界面，不能访问剪贴板。

### 检查

```sh
npm run build
npm test
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings
npx playwright install chromium
npm run test:ui
```

`npm test` 覆盖存储、升级、图片、格式和变化检测。`npm run test:ui` 在浏览器中用模拟的后台测试界面。全局快捷键、点击菜单栏图标、自动粘贴和开机启动需要手动测试。

### 添加语言

界面文字都在 `src/i18n.ts` 中。把 `zh` 对象翻译成一个新对象，加入 `languages` 即可，漏掉的内容 TypeScript 会报错。然后在 `src-tauri/Info.plist` 的 `CFBundleLocalizations` 中加上该语言。后台只发送消息代号，不需要改动。

### 代码结构

| 路径                         | 用途                                         |
| ---------------------------- | -------------------------------------------- |
| `src/App.tsx`                | 主窗口和设置                                 |
| `src/TrayPanel.tsx`          | 快捷列表                                     |
| `src/useHistory.ts`          | 加载与刷新，两个窗口共用                     |
| `src/ItemContent.tsx`        | 文字、图片和文件在列表中的样子               |
| `src/richText.ts`            | 从复制的 HTML 中读取样式，不执行也不加载内容 |
| `src/i18n.ts`                | 翻译                                         |
| `src/api.ts`                 | 界面可以调用的命令                           |
| `src-tauri/src/lib.rs`       | 启动、命令和剪贴板监听                       |
| `src-tauri/src/clipboard.rs` | 读写各类内容                                 |
| `src-tauri/src/store.rs`     | SQLite 存储                                  |
| `src-tauri/src/tray.rs`      | 菜单栏图标和快捷列表的位置                   |
| `src-tauri/src/paste/`       | 各系统的授权与自动粘贴                       |

## 打包

请在对应的系统上运行，结果在 `src-tauri/target/release/bundle/` 中。

```sh
npm run desktop:build -- --bundles app    # macOS 应用
npm run desktop:dmg                       # macOS 磁盘映像
npm run desktop:build -- --bundles nsis   # Windows 安装程序
```

请使用 `desktop:dmg`，不要用 Tauri 自带的 `dmg`。后者通过控制 Finder 来排布图标，会弹出窗口，还可能残留挂载的卷，导致之后打包失败。`scripts/make-dmg.sh` 改为直接写入布局，可以在 `appdmg.json` 中调整。它需要 Xcode Command Line Tools 中的 `SetFile`、`Rez`、`DeRez` 和 `sips`。

`desktop:dmg` 生成的应用同时支持苹果芯片和 Intel。macOS 版只有 ad-hoc 签名，没有 Developer ID 签名，也没有公证。ad-hoc 签名仍然必要，macOS 要靠它把登录项对应到应用。

### 发布

先在 `package.json` 中改好版本号并合并到 `main`，再推送同名标签。GitHub Actions 会运行全部检查，构建 macOS 磁盘映像和 Windows 安装程序，并连同 `.github/release-notes.md` 中的说明一起发布到 Releases 页面。带后缀的标签（如 `v0.2.0-beta.1`）会标记为预发布。只想测试打包、不想发布时，可以在 Actions 页面手动运行该流程。

```sh
git switch main
git pull --ff-only origin main
git tag -a v0.1.0 -m "Release v0.1.0"
git push origin v0.1.0
```

## 许可证

[MIT](LICENSE)
