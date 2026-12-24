use egui::{Context, Ui};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::Path,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};

const CURRENT: &str = env!("FUCKHTTP_VERSION");
const DAY: Duration = Duration::from_secs(86400);
const API: &str = "https://api.github.com/repos/xvhuan/fuckHttp/releases/latest";

#[derive(Serialize, Deserialize)]
struct Release {
    tag_name: String,
}

fn version(tag: &str) -> Option<[u32; 4]> {
    let mut fields = tag.strip_prefix('v').unwrap_or(tag).split('.');
    let mut parts = [0; 4];
    for part in &mut parts[..3] {
        *part = fields.next()?.parse().ok()?;
    }
    parts[3] = fields.next().unwrap_or("0").parse().ok()?;
    fields.next().is_none().then_some(parts)
}

fn fetch() -> Result<Release, Box<dyn std::error::Error>> {
    let response = reqwest::blocking::Client::builder()
        .user_agent(concat!("fuckHttp/", env!("FUCKHTTP_VERSION")))
        .timeout(Duration::from_secs(8))
        .build()?
        .get(API)
        .send()?
        .error_for_status()?;
    let release: Release = serde_json::from_reader(response)?;
    version(&release.tag_name).ok_or("invalid release tag")?;
    Ok(release)
}

fn cached(path: &Path) -> Option<Option<Release>> {
    let file = fs::File::open(path).ok()?;
    if file.metadata().ok()?.modified().ok()?.elapsed().ok()? >= DAY {
        return None;
    }
    serde_json::from_reader(file).ok()
}

fn store(path: &Path, release: &Option<Release>) -> io::Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    serde_json::to_writer(&mut file, release)?;
    file.persist(path)?;
    Ok(())
}

fn check(manual: bool) -> Option<Release> {
    let Ok(config) = crate::preferences::path() else {
        return fetch().ok();
    };
    let path = config.with_file_name("updates.json");
    if !manual {
        if let Some(result) = cached(&path) {
            return result;
        }
    }
    let lock = fs::create_dir_all(path.parent().unwrap())
        .and_then(|_| fs::File::create(path.with_extension("lock")));
    if let Ok(file) = &lock {
        if file.try_lock().is_err() {
            return cached(&path).flatten();
        }
    }
    let release = fetch().ok();
    if let Err(error) = store(&path, &release) {
        eprintln!("更新记录保存失败：{error}");
    }
    release
}

pub struct Updates {
    pending: Option<Receiver<Option<Release>>>,
    latest: Option<String>,
    failed: bool,
}

impl Updates {
    pub fn start(ctx: &Context) -> Self {
        let mut updates = Self {
            pending: None,
            latest: None,
            failed: false,
        };
        updates.request(ctx, false);
        updates
    }

    fn request(&mut self, ctx: &Context, manual: bool) {
        let (sender, receiver) = mpsc::channel();
        self.pending = Some(receiver);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            if sender.send(check(manual)).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    pub fn poll(&mut self) {
        let Some(receiver) = &self.pending else {
            return;
        };
        match receiver.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Some(release)) if version(&release.tag_name).is_some() => {
                self.failed = false;
                self.latest =
                    (version(&release.tag_name) > version(CURRENT)).then_some(release.tag_name);
            }
            _ => self.failed = true,
        }
        self.pending = None;
    }

    pub fn available(&self) -> bool {
        self.latest.is_some()
    }

    pub fn show(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(format!("v{CURRENT}")).size(12.));
            let busy = self.pending.is_some();
            if busy {
                ui.label("检查中…");
            } else if self.failed {
                ui.label("检查失败");
            } else if let Some(tag) = &self.latest {
                ui.label(egui::RichText::new(format!("发现 {tag}")).size(12.));
            } else {
                ui.label("已是最新版");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let size = egui::vec2(76., 26.);
                if self.latest.is_some() && !busy && !self.failed {
                    if crate::material::small(ui, "查看发布页", size, false).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(
                            "https://github.com/xvhuan/fuckHttp/releases/latest",
                        ));
                    }
                }
                if !busy
                    && crate::material::small(ui, "检查更新", egui::vec2(72., 26.), false).clicked()
                {
                    self.request(ui.ctx(), true);
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_numeric_release_tags() {
        assert!(version("v2026.12.13.10") > version("2026.12.13.2"));
        assert!(version("v2027.01.01.3") > version("2026.12.31.99"));
        assert_eq!(version("v0.1.1"), Some([0, 1, 1, 0]));
        assert_eq!(version("v2026.12.13.2-beta"), None);
    }

    #[test]
    fn caches_both_success_and_failure_until_expiry() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("updates.json");
        store(&path, &None).unwrap();
        assert!(matches!(cached(&path), Some(None)));
        store(
            &path,
            &Some(Release {
                tag_name: "v2026.12.13.2".into(),
            }),
        )
        .unwrap();
        assert_eq!(cached(&path).unwrap().unwrap().tag_name, "v2026.12.13.2");
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - DAY)
            .unwrap();
        assert!(cached(&path).is_none());
    }
}
