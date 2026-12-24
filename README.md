<p align="center">
  <img src="docs/assets/logo.png" width="104" alt="fuckHttp">
</p>

<h1 align="center">fuckHttp</h1>

<p align="center">
  <strong>链接直达，浏览器自选。</strong><br>
  为 Windows 打造的浏览器选择器。从 QQ、微信和企业微信的跳转链接中提取原网址，打开或复制，随你选。
</p>

<p align="center">
  <a href="https://github.com/xvhuan/fuckHttp/releases/latest/download/fuckHttp.exe"><strong>下载 Windows x64 版</strong></a>
  &nbsp; · &nbsp;
  <a href="https://github.com/xvhuan/fuckHttp/releases/latest">发行说明</a>
  &nbsp; · &nbsp;
  <a href="https://github.com/xvhuan/fuckHttp/releases/latest/download/fuckHttp.exe.sha256">SHA-256</a>
  &nbsp; · &nbsp;
  <a href="LICENSE">MIT 许可</a>
</p>

<p align="center">
  <a href="docs/assets/launcher.png"><img src="docs/assets/launcher.png" width="46%" alt="深色启动器：显示提取出的 GitHub 网址，可选 Chrome、Edge 或 Chromium"></a>
  &nbsp;
  <a href="docs/assets/settings.png"><img src="docs/assets/settings.png" width="46%" alt="浅色设置页：切换主题、管理浏览器、注册到系统和检查更新"></a>
</p>

<p align="center"><sub>深色启动器与浅色设置页 · 点击图片查看原图</sub></p>

## 一个链接，几种打开方式

工作用 Edge，私人账号用 Chrome？把 fuckHttp 设为默认浏览器，点开链接时再决定用哪一个。只想把原网址发给别人，点右上角的复制按钮就行。

| 来源 | 如何处理 |
| :--- | :--- |
| QQ 电脑版 | 从 `c.pc.qq.com` 的 `pfurl` 或旧版 `url` 参数提取网址 |
| 微信 | 在后台读取 `weixin110.qq.com` 中间页，尝试提取目标网址 |
| 企业微信 | 解码 `open.work.weixin.qq.com` 的 `uri` 参数 |
| 其他跳转链接 | 识别 `url`、`link`、`target`、`redirect`、`goto`、`u`、`q` 参数或 `#` 后的完整网址 |

例如，QQ 发来的是：

```text
https://c.pc.qq.com/middlect.html?pfurl=https%3A%2F%2Fgithub.com%2Frust-lang%2Frust
```

启动器里看到的是 **`https://github.com/rust-lang/rust`**。普通直链会原样显示。

## 开始使用

1. **放好程序。** 下载 [fuckHttp.exe](https://github.com/xvhuan/fuckHttp/releases/latest/download/fuckHttp.exe)，放到准备长期使用的目录，双击运行。
2. **注册到系统。** 打开右上角的设置，点击「注册到系统」，按提示授予管理员权限。
3. **设为默认。** 打开 Windows「设置 → 应用 → 默认应用」，将 `HTTP` 和 `HTTPS` 都关联到 fuckHttp。
4. **试一次。** 在微信里右键点击链接，选择「用默认浏览器打开」。看到绿色的「已提取真实链接」后，选择浏览器或复制网址。

<details>
<summary><strong>查看微信操作演示</strong> · 从右键菜单到浏览器</summary>

<p align="center">
  <img src="docs/assets/wechat.webp" width="800" alt="微信操作示意：右键选择用默认浏览器打开，等待原网址提取完成，再选择 Chrome">
</p>

</details>

> 想先试用，不改默认浏览器？在程序所在目录打开 PowerShell，运行：
>
> ```powershell
> .\fuckHttp.exe "https://example.com"
> ```

## 按你的习惯设置

- **浏览器列表**　隐藏不常用的浏览器，随时可恢复。超过六项时，在列表内滚动查看更多。
- **窗口外观**　浅色、深色和毛玻璃三种主题。选择毛玻璃后，拖动滑块调节透明度。
- **版本更新**　启动时每 24 小时自动检查一次 GitHub 正式版。设置按钮出现绿点时，点击「查看发布页」手动下载；也可以随时点击「检查更新」。

## 常见问题

<details>
<summary><strong>注册成功了，为什么点击链接仍然没有弹出选择器？</strong></summary>

注册只是让 Windows 能找到 fuckHttp。请检查默认应用中 `HTTP` 和 `HTTPS` 的关联。聊天软件如果直接用内置浏览器打开网页，请改用「用默认浏览器打开」。

</details>

<details>
<summary><strong>微信链接显示蓝色或红色，是什么意思？</strong></summary>

蓝色表示正在读取微信中间页，绿色表示已提取原网址，红色表示提取失败。失败时窗口保留原始链接，可以选择浏览器打开原页面。

</details>

<details>
<summary><strong>配置保存在哪里？如何迁移或移除程序？</strong></summary>

主题、透明度和隐藏列表保存在 `%APPDATA%\fuckHttp\config.json`。首次运行时，如果该文件不存在，程序会尝试从临时目录迁移旧版的 `browser_selector_config.json`。

移动程序前，先将默认浏览器切回其他应用，再点击「从系统卸载」。移动后，从新位置重新注册并设置默认应用。若不再使用，取消注册后删除可执行文件即可。

</details>

## 从源码构建

<details>
<summary><strong>Windows · Rust + MSVC</strong></summary>

安装 Rust 稳定版、Visual Studio C++ 构建工具和 Windows SDK，在仓库根目录执行：

```powershell
cargo build --release --locked
```

输出：`target\release\fuckHttp.exe`

</details>

<details>
<summary><strong>WSL / Ubuntu · Rust + MinGW-w64</strong></summary>

安装 Rust 稳定版和 rustup，在仓库根目录执行：

```bash
rustup target add x86_64-pc-windows-gnu
sudo apt-get install g++-mingw-w64-x86-64
bash scripts/build-windows.sh
```

输出：`target/x86_64-pc-windows-gnu/release/fuckHttp.exe`

</details>
