use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    Dark,
    #[default]
    Frosted,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    pub hidden_browsers: Vec<String>,
    #[serde(default)]
    pub theme: Theme,
    #[serde(default = "default_transparency")]
    pub transparency: u8,
}

fn default_transparency() -> u8 { 68 }

impl Default for Config {
    fn default() -> Self {
        Self { hidden_browsers: Vec::new(), theme: Theme::Frosted, transparency: default_transparency() }
    }
}

pub fn path() -> io::Result<PathBuf> {
    env::var_os("APPDATA")
        .filter(|value| !value.is_empty())
        .map(|root| PathBuf::from(root).join("fuckHttp").join("config.json"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "找不到 APPDATA"))
}

fn read(path: &Path) -> io::Result<Config> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn write(path: &Path, config: &Config, replace: bool) -> io::Result<()> {
    let parent = path.parent().unwrap();
    fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(file.as_file_mut(), config)?;
    file.as_file().sync_all()?;
    if replace {
        file.persist(path)?;
    } else {
        file.persist_noclobber(path)?;
    }
    Ok(())
}

fn load_from(path: &Path, legacy: &Path) -> io::Result<Config> {
    match read(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        result => return result,
    }
    match read(legacy) {
        Ok(config) => match write(path, &config, false) {
            Ok(()) => Ok(config),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => read(path),
            Err(error) => Err(error),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Config::default()),
        Err(error) => Err(error),
    }
}

pub fn load() -> io::Result<Config> {
    load_from(
        &path()?,
        &env::temp_dir().join("browser_selector_config.json"),
    )
}

pub fn save(config: &Config) -> io::Result<()> {
    write(&path()?, config, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_config_keeps_its_browser_list_when_a_theme_is_saved() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("config.json");
        fs::write(&path, br#"{"hidden_browsers":["Chromium"]}"#).unwrap();
        let mut config = read(&path).unwrap();
        assert!(config.theme == Theme::Frosted);
        assert_eq!(config.transparency, 68);
        config.theme = Theme::Dark;
        config.transparency = 33;
        write(&path, &config, true).unwrap();
        let reloaded = read(&path).unwrap();
        assert!(reloaded.theme == Theme::Dark);
        assert_eq!(reloaded.transparency, 33);
        assert_eq!(reloaded.hidden_browsers, ["Chromium"]);
    }

    #[test]
    fn preferences_survive_temp_cleanup_and_newer_changes_win() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("Temp/browser_selector_config.json");
        let stable = root.path().join("AppData/fuckHttp/config.json");
        write(
            &legacy,
            &Config {
                hidden_browsers: vec!["Chromium".into()],
                ..Config::default()
            },
            false,
        )
        .unwrap();
        assert_eq!(
            load_from(&stable, &legacy).unwrap().hidden_browsers,
            ["Chromium"]
        );
        write(
            &stable,
            &Config {
                hidden_browsers: vec!["Edge".into()],
                ..Config::default()
            },
            true,
        )
        .unwrap();
        assert_eq!(
            load_from(&stable, &legacy).unwrap().hidden_browsers,
            ["Edge"]
        );
        fs::remove_dir_all(legacy.parent().unwrap()).unwrap();
        assert_eq!(
            load_from(&stable, &legacy).unwrap().hidden_browsers,
            ["Edge"]
        );
    }
}
