#![windows_subsystem = "windows"]

use is_elevated::is_elevated;
use regex::Regex;
use serde::{Deserialize, Serialize};
mod glass;
mod host;
mod cpu_surface;
mod material;
mod browser_list;
mod appearance;
mod ink;
mod contour;
mod compositor;
mod backdrop;
mod preferences;
mod updates;
use preferences::Config;
use std::process::Command;
use winreg::enums::*;
use winreg::RegKey;
use url::Url;

// 从安全中心拦截的URL中提取真正的链接（同步版本，不处理微信）
fn extract_real_url_sync(input_url: &str) -> (String, bool) {
    // 尝试解析URL
    if let Ok(parsed_url) = Url::parse(input_url) {
        let host = parsed_url.host_str().unwrap_or("");
        
        // 微信拦截页面需要异步处理
        if host.contains("weixin110.qq.com") {
            return (input_url.to_string(), true); // 返回原URL和需要异步处理的标志
        }
        
        // 企业微信拦截页面处理
         if host.contains("open.work.weixin.qq.com") {
             let query_pairs: std::collections::HashMap<_, _> = parsed_url.query_pairs().collect();
             if let Some(uri) = query_pairs.get("uri") {
                 let decoded_uri = urlencoding::decode(uri).unwrap_or_else(|_| uri.clone());
                 if !decoded_uri.starts_with("http://") && !decoded_uri.starts_with("https://") {
                     return (format!("https://{}", decoded_uri), false);
                 }
                 return (decoded_uri.to_string(), false);
             }
         }
         
         // QQ电脑版拦截页面处理
         if host.contains("c.pc.qq.com") {
             let query_pairs: std::collections::HashMap<_, _> = parsed_url.query_pairs().collect();
             if let Some(url_param) = query_pairs.get("pfurl") {
                 if url_param.starts_with("http://") || url_param.starts_with("https://") {
                     return (url_param.to_string(), false);
                 }
             }
             if let Some(url_param) = query_pairs.get("url") {
                 let decoded_url = urlencoding::decode(url_param).unwrap_or_else(|_| url_param.clone());
                 if decoded_url.starts_with("http://") || decoded_url.starts_with("https://") {
                     return (decoded_url.to_string(), false);
                 }
             }
         }
        
        // 通用URL参数提取
        let query_pairs: std::collections::HashMap<_, _> = parsed_url.query_pairs().collect();
        let url_params = ["url", "link", "target", "redirect", "goto", "u", "q"];
        
        for param in &url_params {
            if let Some(extracted_url) = query_pairs.get(*param) {
                let decoded_url = urlencoding::decode(extracted_url).unwrap_or_else(|_| extracted_url.clone());
                if decoded_url.starts_with("http://") || decoded_url.starts_with("https://") {
                     return (decoded_url.to_string(), false);
                 }
             }
         }
         
         // 检查fragment部分
         if let Some(fragment) = parsed_url.fragment() {
             if fragment.starts_with("http://") || fragment.starts_with("https://") {
                 return (fragment.to_string(), false);
             }
         }
     }
     
     // 如果无法提取，返回原始URL
     (input_url.to_string(), false)
 }

// 解码HTML实体
fn decode_html_entities(s: &str) -> String {
    s.replace("&#x2f;", "/")
        .replace("&#x3a;", ":")
        .replace("&#x3d;", "=")
        .replace("&#x3f;", "?")
        .replace("&#x26;", "&")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
}

// 从微信拦截页面提取真实链接
fn extract_from_wechat_page(wechat_url: &str) -> Option<String> {
    // 使用阻塞式HTTP客户端访问微信页面
    if let Ok(response) = reqwest::blocking::get(wechat_url) {
        if let Ok(html) = response.text() {
            // 方法1: 尝试从"继续访问"按钮提取（type: "gray" 的情况）
            if let Ok(regex) = Regex::new(r#""name"\s*:\s*"继续访问",\s*"url"\s*:\s*"([^"]+)""#) {
                if let Some(captures) = regex.captures(&html) {
                    if let Some(url_match) = captures.get(1) {
                        let decoded = decode_html_entities(url_match.as_str());
                        if decoded.starts_with("http://") || decoded.starts_with("https://") {
                            return Some(decoded);
                        }
                    }
                }
            }
            
            // 方法2: 尝试从desc字段提取（type: "empty" 的情况）
            if let Ok(regex) = Regex::new(r#""desc"\s*:\s*"([^"]+)""#) {
                if let Some(captures) = regex.captures(&html) {
                    if let Some(desc_match) = captures.get(1) {
                        let decoded = decode_html_entities(desc_match.as_str());
                        if decoded.starts_with("http://") || decoded.starts_with("https://") {
                            return Some(decoded);
                        }
                    }
                }
            }
            
            // 方法3: 从"申请恢复访问"按钮获取并解码base64（type: "block" 的情况）
            if let Ok(regex) = Regex::new(r#""name"\s*:\s*"申请恢复访问",\s*"url"\s*:\s*"([^"]+)""#) {
                if let Some(captures) = regex.captures(&html) {
                    if let Some(url_match) = captures.get(1) {
                        // 先解码HTML实体
                        let restore_url = decode_html_entities(url_match.as_str());
                        
                        // 先尝试直接从申请恢复访问链接的url参数解码（新格式）
                        if let Ok(parsed_url) = url::Url::parse(&restore_url) {
                            let query_pairs: std::collections::HashMap<_, _> = parsed_url.query_pairs().collect();
                            if let Some(encoded_url) = query_pairs.get("url") {
                                use base64::Engine;
                                if let Ok(decoded_bytes) = base64::engine::general_purpose::STANDARD.decode(encoded_url.as_ref()) {
                                    if let Ok(final_url) = String::from_utf8(decoded_bytes) {
                                        if final_url.starts_with("http://") || final_url.starts_with("https://") {
                                            return Some(final_url);
                                        }
                                    }
                                }
                            }
                        }
                        
                        // 如果直接解码失败，尝试二次访问（旧格式）
                        // 将newreadtemplate替换为redirecthelpcgi
                        let redirect_url = restore_url.replace("newreadtemplate", "redirecthelpcgi");
                        
                        // 访问redirecthelpcgi链接获取JSON响应
                        if let Ok(json_response) = reqwest::blocking::get(&redirect_url) {
                            if let Ok(json_text) = json_response.text() {
                                // 解析JSON并提取申请恢复按钮的URL
                                if let Ok(json_value) = serde_json::from_str::<serde_json::Value>(&json_text) {
                                    if let Some(btns) = json_value["btns"].as_array() {
                                        for btn in btns {
                                            if let Some(name) = btn["name"].as_str() {
                                                if name == "申请恢复" {
                                                    if let Some(btn_url) = btn["url"].as_str() {
                                                        // 从URL中提取base64编码的参数
                                                        if let Ok(parsed_url) = url::Url::parse(btn_url) {
                                                            let query_pairs: std::collections::HashMap<_, _> = parsed_url.query_pairs().collect();
                                                            if let Some(encoded_url) = query_pairs.get("url") {
                                                                use base64::Engine;
                                                                if let Ok(decoded_bytes) = base64::engine::general_purpose::STANDARD.decode(encoded_url.as_ref()) {
                                                                    if let Ok(final_url) = String::from_utf8(decoded_bytes) {
                                                                        if final_url.starts_with("http://") || final_url.starts_with("https://") {
                                                                            return Some(final_url);
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Browser {
    name: String,
    command: String,
    #[serde(default)]
    hidden: bool,
}

fn get_browsers_from_hive(hive: &RegKey, browsers: &mut Vec<Browser>) {
    if let Ok(key) = hive.open_subkey("SOFTWARE\\Clients\\StartMenuInternet") {
        for subkey_name in key.enum_keys().filter_map(Result::ok) {
            if let Ok(subkey) = key.open_subkey(&subkey_name) {
                if let Ok(name) = subkey.get_value::<String, _>("") {
                    if let Ok(command_key) = subkey.open_subkey("shell\\open\\command") {
                        if let Ok(command) = command_key.get_value::<String, _>("") {
                            if !browsers.iter().any(|b| b.name == name) {
                                browsers.push(Browser {
                                    name,
                                    command,
                                    hidden: false,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
}

fn get_installed_browsers(config: &Config) -> Vec<Browser> {
    let mut browsers = Vec::new();

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    get_browsers_from_hive(&hklm, &mut browsers);

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    get_browsers_from_hive(&hkcu, &mut browsers);

    for browser in &mut browsers {
        if config.hidden_browsers.contains(&browser.name) {
            browser.hidden = true;
        }
    }

    browsers
}

#[derive(Debug, Clone)]
enum UrlExtractionState {
    Pending,
    Loading,
    Success,
    Failed(String),
}

struct BrowserSelectorApp {
    updates: updates::Updates,
    config: Config,
    glass: glass::Glass,
    config_error: Option<String>,
    browsers: Vec<Browser>,
    url_to_open: String,
    original_url: String,
    show_settings: bool,
    message: Option<String>,
    last_window_height: f32,
    last_click_time: std::time::Instant,
    toast_message: Option<(String, std::time::Instant)>,
    url_extraction_state: UrlExtractionState,
    wechat_extraction_handle: Option<std::thread::JoinHandle<Option<String>>>,
}

impl BrowserSelectorApp {
    fn new(ctx: &egui::Context, hwnd: isize, url_to_open: String, browsers: Vec<Browser>, config: Config, config_error: Option<String>) -> Self {
        let mut fonts = egui::FontDefinitions::default();

        let system_fonts = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
        let body = egui::FontFamily::Proportional;
        for (key, files) in [("cjk", &["msyh.ttc", "simhei.ttf"][..]), ("ui", &["segoeui.ttf"][..])] {
            if let Some(data) = files.iter().find_map(|file| std::fs::read(system_fonts.join(file)).ok()) {
                fonts.font_data.insert(key.into(), egui::FontData::from_owned(data));
                fonts.families.entry(body.clone()).or_default().insert(0, key.into());
            }
        }
        let mut emphasis = fonts.families[&body].clone();
        if let Ok(data) = std::fs::read(system_fonts.join("seguisb.ttf")) {
            fonts.font_data.insert("semibold".into(), egui::FontData::from_owned(data));
            emphasis.insert(0, "semibold".into());
        }
        fonts.families.insert(egui::FontFamily::Name("semibold".into()), emphasis);

        ctx.set_fonts(fonts);

        // 提取真实URL
        let original_url = url_to_open.clone();
        let (extracted_url, needs_async) = extract_real_url_sync(&url_to_open);
        
        let url_extraction_state = if needs_async {
            UrlExtractionState::Pending
        } else {
            UrlExtractionState::Success
        };

        Self {
            updates: updates::Updates::start(ctx),
            glass: glass::Glass::new(ctx, hwnd, &config),
            config,
            config_error,
            browsers,
            url_to_open: extracted_url,
            original_url,
            show_settings: false,
            message: None,
            last_window_height: 0.0,
            last_click_time: std::time::Instant::now(),
            toast_message: None,
            url_extraction_state,
            wechat_extraction_handle: None,
        }
    }
}

fn register_app() -> std::io::Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let path = "Software\\Classes\\fuckHttp";
    let (key, _) = hkcu.create_subkey(&path)?;

    key.set_value("", &"URL:fuckHttp Protocol")?;
    key.set_value("URL Protocol", &"")?;

    let (icon_key, _) = key.create_subkey("DefaultIcon")?;
    let exe_path = std::env::current_exe()?;
    icon_key.set_value("", &format!("\"{}\",0", exe_path.to_str().unwrap()))?;

    let (command_key, _) = key.create_subkey("shell\\open\\command")?;
    command_key.set_value(
        "",
        &format!("\"{}\" \"%1\"", exe_path.to_str().unwrap()),
    )?;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let capabilities_path = "Software\\fuckHttp\\Capabilities";
    let (capabilities_key, _) = hklm.create_subkey(capabilities_path)?;
    capabilities_key.set_value("ApplicationName", &"fuckHttp")?;
    capabilities_key.set_value(
        "ApplicationIcon",
        &format!("\"{}\",0", exe_path.to_str().unwrap()),
    )?;
    capabilities_key.set_value("ApplicationDescription", &"A custom browser selector.")?;

    let (url_assoc_key, _) = capabilities_key.create_subkey("URLAssociations")?;
    url_assoc_key.set_value("http", &"fuckHttp")?;
    url_assoc_key.set_value("https", &"fuckHttp")?;

    let registered_apps_path = "Software\\RegisteredApplications";
    let registered_apps_key = hklm.open_subkey_with_flags(registered_apps_path, KEY_WRITE)?;
    registered_apps_key.set_value(
        "fuckHttp",
        &"Software\\fuckHttp\\Capabilities".to_string(),
    )?;

    Ok(())
}

fn unregister_app() -> std::io::Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.delete_subkey_all("Software\\Classes\\fuckHttp")?;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    hklm.delete_subkey_all("Software\\fuckHttp")?;

    let registered_apps_key =
        hklm.open_subkey_with_flags("Software\\RegisteredApplications", KEY_WRITE)?;
    registered_apps_key.delete_value("fuckHttp")?;

    Ok(())
}

impl BrowserSelectorApp {
    fn update(&mut self, ctx: &egui::Context) {
        self.updates.poll();
        // 处理异步URL提取
        match &self.url_extraction_state {
            UrlExtractionState::Pending => {
                // 启动异步微信链接提取
                let url = self.original_url.clone();
                let handle = std::thread::spawn(move || {
                    extract_from_wechat_page(&url)
                });
                self.wechat_extraction_handle = Some(handle);
                self.url_extraction_state = UrlExtractionState::Loading;
                ctx.request_repaint();
            }
            UrlExtractionState::Loading => {
                // 检查异步任务是否完成
                if let Some(handle) = self.wechat_extraction_handle.take() {
                    if handle.is_finished() {
                        match handle.join() {
                            Ok(Some(real_url)) => {
                                self.url_to_open = real_url;
                                self.url_extraction_state = UrlExtractionState::Success;
                            }
                            Ok(None) => {
                                self.url_extraction_state = UrlExtractionState::Failed("无法从微信页面提取链接".to_string());
                            }
                            Err(_) => {
                                self.url_extraction_state = UrlExtractionState::Failed("网络请求失败".to_string());
                            }
                        }
                        ctx.request_repaint();
                    } else {
                        // 任务还在进行中，放回handle
                        self.wechat_extraction_handle = Some(handle);
                        ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    }
                }
            }
            _ => {}
        }
        
        let inset = 16.0;

        self.glass.backdrop(ctx);

        egui::TopBottomPanel::top("title_bar").show_separator_line(false)
            .frame(egui::Frame::none().inner_margin(egui::Margin { left: inset, right: inset, top: 10., bottom: 4. })).show(ctx, |ui| {
            ui.horizontal(|ui| {
                self.glass.adapt(ui);
                let (title_slot, _) = ui.allocate_exact_size(egui::vec2(94., 26.), egui::Sense::hover());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 3.;
                    if glass::toolbar(ui, glass::Action::Close, false).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    let settings = glass::toolbar(ui, glass::Action::Settings, self.show_settings);
                    if self.updates.available() && !self.show_settings {
                        ui.painter().circle_filled(settings.rect.right_top() + egui::vec2(-2., 2.), 3.5, egui::Color32::from_rgb(42, 197, 118));
                    }
                    if settings.clicked() {
                        self.show_settings = !self.show_settings;
                        self.message = None; // Clear message when toggling settings
                        ctx.request_repaint();
                    }
                    if glass::toolbar(ui, glass::Action::Copy, false).clicked() {
                        ui.output_mut(|o| o.copied_text = self.url_to_open.clone());
                        self.toast_message = Some(("链接已复制到剪贴板".to_string(), std::time::Instant::now()));
                    }
                });
                ui.painter().text(title_slot.left_center(), egui::Align2::LEFT_CENTER,
                    if self.show_settings { "设置" } else { "fuckHttp" },
                    egui::FontId::new(19., egui::FontFamily::Name("semibold".into())), ui.visuals().text_color());
            });
        });

        let bottom = egui::CentralPanel::default().frame(egui::Frame::none().inner_margin(
            egui::Margin { left: inset, right: inset, top: 6., bottom: 0. }
        )).show(ctx, |ui| {
            if self.show_settings {
                self.glass.adapt(ui);
                if let Some(message) = &self.config_error { ui.label(message); }
                if ui.add_enabled_ui(self.config_error.is_none(), |ui| appearance::controls(ui, &mut self.glass)).inner {
                    let next = Config { theme: self.glass.theme, transparency: self.glass.transparency, ..self.config.clone() };
                    match preferences::save(&next) {
                        Ok(()) => { self.config = next; self.message = None; }
                        Err(error) => {
                            self.glass.theme = self.config.theme;
                            self.glass.transparency = self.config.transparency.min(100);
                            self.message = Some(format!("设置未保存：{error}"));
                        }
                    }
                }
                ui.separator();
                ui.label(egui::RichText::new("浏览器列表").size(14.));
                ui.separator();
                let mut changed = None;
                browser_list::show(ui, "settings-browsers", self.browsers.len(), 25., |ui| {
                for browser in &mut self.browsers {
                    ui.horizontal(|ui| {
                        self.glass.adapt(ui);
                        let width = (ui.available_width() - 64.).max(1.);
                        ui.allocate_ui_with_layout(egui::vec2(width, 25.), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.set_min_width(width);
                            ui.add(egui::Label::new(&browser.name).truncate(true));
                        });
                        let button_text = if browser.hidden { "显示" } else { "隐藏" };
                        if ui.add_enabled_ui(self.config_error.is_none(), |ui|
                            material::small(ui, button_text, egui::vec2(56.,25.), false)).inner.clicked() {
                            browser.hidden = !browser.hidden;
                            changed = Some(browser.name.clone());
                        }
                    });
                }

                });
                if let Some(name) = changed {
                    let mut hidden_browsers = self.config.hidden_browsers.clone();
                    hidden_browsers.retain(|entry| entry != &name);
                    if self.browsers.iter().any(|b| b.name == name && b.hidden) { hidden_browsers.push(name.clone()); }
                    let next = Config { hidden_browsers, ..self.config.clone() };
                    if let Err(error) = preferences::save(&next) {
                        if let Some(browser) = self.browsers.iter_mut().find(|b| b.name == name) { browser.hidden = !browser.hidden; }
                        self.message = Some(format!("设置未保存：{error}"));
                    } else {
                        self.config = next;
                        self.message = None;
                    }
                }

                ui.separator();

                self.glass.adapt(ui);
                let (register, unregister) = ui.horizontal(|ui| {
                    let width = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
                    (material::small(ui, "注册到系统", egui::vec2(width,32.), false).clicked(),
                     material::small(ui, "从系统卸载", egui::vec2(width,32.), false).clicked())
                }).inner;
                if register {
                    if !is_elevated() {
                        let exe = std::env::current_exe().unwrap();
                        match runas::Command::new(exe).arg("--register").status() {
                            Ok(status) if status.success() => {
                                self.message = Some("注册成功!".to_string());
                            }
                            _ => {
                                self.message = Some("注册失败 (需要管理员权限).".to_string());
                            }
                        }
                    } else {
                        match register_app() {
                            Ok(_) => self.message = Some("注册成功!".to_string()),
                            Err(e) => {
                                self.message = Some(format!("注册失败: {}", e));
                            }
                        }
                    }
                }
                if unregister {
                    if !is_elevated() {
                        let exe = std::env::current_exe().unwrap();
                        match runas::Command::new(exe).arg("--unregister").status() {
                            Ok(status) if status.success() => {
                                self.message = Some("卸载成功!".to_string());
                            }
                            _ => {
                                self.message = Some("卸载失败 (需要管理员权限).".to_string());
                            }
                        }
                    } else {
                        match unregister_app() {
                            Ok(_) => self.message = Some("卸载成功!".to_string()),
                            Err(e) => {
                                self.message = Some(format!("卸载失败: {}", e));
                            }
                        }
                    }
                }
                if let Some(msg) = &self.message {
                    ui.add_space(10.0);
                    ui.label(msg);
                }
                ui.separator();
                self.updates.show(ui);
            } else {
                    self.glass.adapt(ui);
                    let status_color = self.glass.link_status_color(&self.url_extraction_state);
                    match &self.url_extraction_state {
                        UrlExtractionState::Loading => {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("⏳ 正在获取真实链接...").size(12.0).color(status_color));
                            });
                            ui.add_space(2.0);
                        }
                        UrlExtractionState::Success => {
                            if self.original_url != self.url_to_open {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("🔓 已提取真实链接").size(12.0).color(status_color));
                                });
                                ui.add_space(2.0);
                            }
                        }
                        UrlExtractionState::Failed(error) => {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(format!("❌ 提取失败: {}", error)).size(12.0).color(status_color));
                            });
                            ui.add_space(2.0);
                        }
                        _ => {}
                    }
                    
                    self.glass.adapt(ui);
                    let font = egui::FontId::proportional(15.);
                    let line = ui.painter().round_to_pixel(ui.fonts(|fonts| fonts.row_height(&font)));
                    let height = 3. * line;
                    egui::ScrollArea::vertical().id_source("url").max_height(height).min_scrolled_height(height).auto_shrink([false, false])
                        .show(ui, |ui| {
                            let job = egui::text::LayoutJob::single_section(self.url_to_open.clone(), egui::TextFormat {
                                font_id: font, line_height: Some(line), color: ui.visuals().text_color(), ..Default::default()
                            });
                            ui.add(egui::Label::new(job).wrap(true));
                        });
                    ui.separator();
                    let count = self.browsers.iter().filter(|browser| !browser.hidden).count();
                    browser_list::show(ui, "launch-browsers", count, 40., |ui| {
                    let button_width = ui.available_width();
                    for browser in self.browsers.iter().filter(|browser| !browser.hidden) {
                            if self.glass.button(ui, &browser.name, button_width).clicked() {
                                // 更安全的命令解析方式
                                let command = browser.command.trim();
                                let executable = if command.starts_with('"') {
                                    // 处理带引号的路径
                                    if let Some(end_quote) = command[1..].find('"') {
                                        &command[1..end_quote + 1]
                                    } else {
                                        command
                                    }
                                } else {
                                    // 处理不带引号的路径，取第一个空格前的部分
                                    command.split_whitespace().next().unwrap_or(command)
                                };

                                if !executable.is_empty() {
                                    if let Err(e) = Command::new(executable)
                                        .arg(&self.url_to_open)
                                        .spawn() {
                                        eprintln!("启动浏览器失败: {}", e);
                                    }
                                }
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                    }
                    });
            }
            ui.cursor().top() - ui.spacing().item_spacing.y
        }).inner;
        let height = (bottom - ctx.screen_rect().top() + inset).ceil();
        if (self.last_window_height - height).abs() >= 1.0 {
            self.last_window_height = height;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(400., height)));
            ctx.request_repaint();
        }

        // 点击外部区域关闭窗口，但避免在文本选择时误触发
        ctx.input(|i| {
            if i.pointer.any_pressed() {
                self.last_click_time = std::time::Instant::now();
            }
        });
        
        // 只有在点击（而非拖拽）且不在UI区域内时才关闭窗口
        if !ctx.is_pointer_over_area() && 
           ctx.input(|i| i.pointer.any_pressed()) && 
           !ctx.input(|i| i.pointer.is_decidedly_dragging()) {
            // 添加短暂延迟，避免误触发
            if self.last_click_time.elapsed().as_millis() > 100 {
                 ctx.send_viewport_cmd(egui::ViewportCommand::Close);
             }
         }

         // 显示toast消息
          if let Some((message, time)) = &self.toast_message {
              if time.elapsed().as_secs() < 3 {
                  egui::Window::new("toast")
                      .title_bar(false)
                      .resizable(false)
                      .collapsible(false)
                      .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -20.0))
                      .frame(egui::Frame::popup(&ctx.style()).fill(egui::Color32::from_rgba_premultiplied(0, 0, 0, 200)))
                      .show(ctx, |ui| {
                          ui.add(egui::Label::new(egui::RichText::new(message).color(egui::Color32::WHITE).size(14.0)));
                      });
              } else {
                  self.toast_message = None;
              }
          }
    }
}


fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();

    if args.contains(&"--register".to_string()) {
        if is_elevated() {
            match register_app() {
                Ok(_) => std::process::exit(0),
                Err(_) => std::process::exit(1),
            }
        }
    } else if args.contains(&"--unregister".to_string()) {
        if is_elevated() {
            match unregister_app() {
                Ok(_) => std::process::exit(0),
                Err(_) => std::process::exit(1),
            }
        }
    }

    let url_to_open = if args.len() > 1 && !args[1].starts_with("--") {
        args[1].clone()
    } else {
        "https://www.google.com".to_string()
    };

    let config = preferences::load();
    let config_error = config.as_ref().err().map(|error| format!("配置读取失败：{error}"));
    let config = config.unwrap_or_default();
    let all_browsers = get_installed_browsers(&config);
    
    let visible = all_browsers.iter().filter(|browser| !browser.hidden).count();
    let initial_height = 136. + visible.min(browser_list::LIMIT) as f32 * 46.;

    host::run(initial_height, move |ctx, hwnd| {
        BrowserSelectorApp::new(ctx, hwnd, url_to_open, all_browsers, config, config_error)
    })
}
