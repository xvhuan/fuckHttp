# fuckHttp 浏览器选择器

一个Windows应用程序，用于拦截URL重定向并允许用户选择使用哪个浏览器打开链接。

## 功能特性

- 拦截来自QQ、微信、企业微信安全页面的URL
- 从重定向页面提取真实URL
- 提供图形界面进行浏览器选择
- 支持自定义浏览器配置
- 微信链接异步提取处理
- 系统集成作为默认浏览器处理程序

## 安装说明

1. 从发布页面下载最新版本
2. 以管理员身份运行可执行文件以注册为默认浏览器
3. 在设置中选择"注册为默认浏览器"

## 使用方法

### 命令行使用
```
fuckHttp.exe "https://example.com"
```

### 支持的URL模式

- QQ电脑版: `https://c.pc.qq.com/middlect.html?pfurl=*`（兼容旧版 `ios.html?level=14&url=*`）
- 微信: `https://weixin110.qq.com/security/readtemplate?*`
- 企业微信: `https://open.work.weixin.qq.com/wwopen/mpnews?*`

## 从源码构建

### 前置要求
- Rust 1.70 或更高版本
- Windows SDK（用于Windows构建）

### 构建命令

```powershell
# 调试构建
cargo build

# 发布构建
cargo build --release

# 清理构建
cargo clean
```

### 依赖项

- egui、winit：界面布局、窗口和输入
- regex: URL模式匹配
- reqwest: URL提取的HTTP请求
- winreg: Windows注册表访问
- serde: 配置序列化

## 配置

从 WSL 构建 Windows 版需要 MinGW-w64 和 Rust 的 `x86_64-pc-windows-gnu` 目标。运行 `bash scripts/build-windows.sh`，成品位于 `target/x86_64-pc-windows-gnu/release/fuckHttp.exe`。

应用程序将配置存储在:
```
%APPDATA%\fuckHttp\config.json
```

首次启动时，如果还没有此文件，程序会迁移临时目录里仍存在的 `browser_selector_config.json`。之后清理临时目录不会重置浏览器选择。

设置会记住隐藏的浏览器、主题和毛玻璃透明度。浅色与深色主题使用不透明背景；选择毛玻璃后可拖动透明度滑块，数值越大，背景越通透。

启动器和设置页各显示最多六行浏览器，更多项目可在列表内滚动查看。

启动时每 24 小时在后台检查一次 GitHub 正式版。设置按钮上的绿点表示有新版。也可以在设置页底部点击“检查更新”，通过“查看发布页”手动下载。

## 系统集成

应用程序可以注册为:
- HTTP/HTTPS协议的默认浏览器
- 特定URL方案的处理程序

使用设置面板管理系统集成。
