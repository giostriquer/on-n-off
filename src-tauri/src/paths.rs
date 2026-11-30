#[cfg(not(test))]
use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::dto::AdapterError;

#[cfg(not(test))]
pub(crate) fn process_env(name: &str) -> Option<OsString> {
    env::var_os(name)
}
#[cfg(test)]
pub(crate) fn process_env(name: &str) -> Option<OsString> {
    (name == "ON_N_OFF_HOME").then(|| OsString::from("disposable"))
}

#[cfg(not(test))]
pub fn user_home() -> Result<PathBuf, AdapterError> {
    user_home_from(|name| env::var(name).ok())
}
#[cfg(test)]
pub fn user_home() -> Result<PathBuf, AdapterError> {
    Err(AdapterError::message("a test build has no user home"))
}

fn user_home_from(lookup: impl Fn(&str) -> Option<String>) -> Result<PathBuf, AdapterError> {
    ["ON_N_OFF_HOME", "USERPROFILE", "HOME"]
        .into_iter()
        .find_map(lookup)
        .map(PathBuf::from)
        .ok_or_else(|| AdapterError::message("home directory not found"))
}

pub fn claude_root_for(home: &std::path::Path) -> PathBuf {
    home.join(".claude")
}

pub fn claude_root() -> Result<PathBuf, AdapterError> {
    Ok(claude_root_for(&user_home()?))
}

pub fn codex_root_for(home: &std::path::Path) -> PathBuf {
    home.join(".codex")
}

pub fn codex_root() -> Result<PathBuf, AdapterError> {
    Ok(codex_root_for(&user_home()?))
}

pub fn agents_skills_root_for(home: &std::path::Path) -> PathBuf {
    home.join(".agents").join("skills")
}

pub fn agents_skills_root() -> Result<PathBuf, AdapterError> {
    Ok(agents_skills_root_for(&user_home()?))
}

pub fn gemini_root_for(home: &std::path::Path) -> PathBuf {
    home.join(".gemini")
}

pub fn gemini_root() -> Result<PathBuf, AdapterError> {
    Ok(gemini_root_for(&user_home()?))
}

pub fn cursor_root() -> Result<PathBuf, AdapterError> {
    Ok(user_home()?.join(".cursor"))
}

#[cfg(not(windows))]
pub fn muse_config_for(home: &std::path::Path) -> PathBuf {
    if let Some(root) = muse_xdg("XDG_CONFIG_HOME", &process_env) {
        return root;
    }
    home.join(".config").join("muse")
}

#[cfg(windows)]
pub fn muse_config_for(home: &std::path::Path) -> PathBuf {
    if let Some(root) = muse_xdg("XDG_CONFIG_HOME", &process_env) {
        return root;
    }
    home.join("AppData").join("Roaming").join("muse")
}

#[cfg(not(windows))]
pub fn muse_data_for(home: &std::path::Path) -> PathBuf {
    if let Some(root) = muse_xdg("XDG_DATA_HOME", &process_env) {
        return root;
    }
    home.join(".local").join("share").join("muse")
}

#[cfg(windows)]
pub fn muse_data_for(home: &std::path::Path) -> PathBuf {
    if let Some(root) = muse_xdg("XDG_DATA_HOME", &process_env) {
        return root;
    }
    home.join("AppData").join("Local").join("muse")
}

fn muse_xdg(name: &str, lookup: &impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if lookup("ON_N_OFF_HOME").is_some() {
        return None;
    }
    let value = lookup(name)?;
    let path = PathBuf::from(value);
    path.is_absolute().then(|| path.join("muse"))
}

#[cfg(not(windows))]
pub fn claude_desktop_data_for(home: &std::path::Path) -> PathBuf {
    home.join("Library")
        .join("Application Support")
        .join("Claude")
}

#[cfg(windows)]
pub fn claude_desktop_data_for(home: &std::path::Path) -> PathBuf {
    home.join("AppData").join("Roaming").join("Claude")
}

pub fn claude_desktop_cache_for(home: &std::path::Path) -> PathBuf {
    claude_desktop_data_for(home)
        .join("Cache")
        .join("Cache_Data")
}

pub fn claude_desktop_apps_for(home: &std::path::Path) -> Vec<PathBuf> {
    claude_desktop_apps_from(home, &process_env)
}

#[cfg(not(windows))]
fn claude_desktop_apps_from(
    home: &std::path::Path,
    lookup: &impl Fn(&str) -> Option<OsString>,
) -> Vec<PathBuf> {
    let own = home.join("Applications").join("Claude.app");
    if lookup("ON_N_OFF_HOME").is_some() {
        return vec![own];
    }
    vec![PathBuf::from("/Applications/Claude.app"), own]
}

#[cfg(windows)]
fn claude_desktop_apps_from(
    home: &std::path::Path,
    _lookup: &impl Fn(&str) -> Option<OsString>,
) -> Vec<PathBuf> {
    vec![home.join("AppData").join("Local").join("AnthropicClaude")]
}

pub fn muse_config_root() -> Result<PathBuf, AdapterError> {
    Ok(muse_config_for(&user_home()?))
}

pub fn muse_data_root() -> Result<PathBuf, AdapterError> {
    Ok(muse_data_for(&user_home()?))
}

pub fn antigravity_cli_root_for(home: &std::path::Path) -> PathBuf {
    gemini_root_for(home).join("antigravity-cli")
}

pub fn antigravity_cli_root() -> Result<PathBuf, AdapterError> {
    Ok(antigravity_cli_root_for(&user_home()?))
}

pub fn antigravity_config_plugins() -> Result<PathBuf, AdapterError> {
    Ok(gemini_root()?.join("config").join("plugins"))
}

pub fn antigravity_cli_plugins() -> Result<PathBuf, AdapterError> {
    Ok(antigravity_cli_root()?.join("plugins"))
}

pub fn antigravity_mcp_config() -> Result<PathBuf, AdapterError> {
    Ok(gemini_root()?.join("config").join("mcp_config.json"))
}

pub fn antigravity_cli_skills() -> Result<PathBuf, AdapterError> {
    Ok(antigravity_cli_root()?.join("skills"))
}

pub fn plugin_id_parts(id: &str) -> (String, String) {
    match id.split_once('@') {
        Some((name, source)) => (name.to_string(), source.to_string()),
        None => (id.to_string(), "local".to_string()),
    }
}

pub fn backup_root() -> Result<PathBuf, AdapterError> {
    Ok(user_home()?.join(".on-n-off").join("backups"))
}

pub fn flags_path_for(home: &std::path::Path) -> PathBuf {
    home.join(".on-n-off").join("flags.json")
}

pub fn flags_path() -> Result<PathBuf, AdapterError> {
    Ok(flags_path_for(&user_home()?))
}

pub fn settings_path_for(home: &std::path::Path) -> PathBuf {
    home.join(".on-n-off").join("settings.json")
}

pub fn settings_path() -> Result<PathBuf, AdapterError> {
    Ok(settings_path_for(&user_home()?))
}

pub fn limits_monitor_state_path_for(home: &std::path::Path) -> PathBuf {
    home.join(".on-n-off").join("limits-monitor.json")
}

pub fn limits_monitor_state_path() -> Result<PathBuf, AdapterError> {
    Ok(limits_monitor_state_path_for(&user_home()?))
}

pub fn github_prs_path_for(home: &std::path::Path) -> PathBuf {
    home.join(".on-n-off").join("github").join("prs.json")
}

pub fn github_contributions_path_for(home: &std::path::Path) -> PathBuf {
    home.join(".on-n-off")
        .join("github")
        .join("contributions.json")
}

pub fn github_monitor_state_path_for(home: &std::path::Path) -> PathBuf {
    home.join(".on-n-off").join("github").join("monitor.json")
}

pub fn github_monitor_state_path() -> Result<PathBuf, AdapterError> {
    Ok(github_monitor_state_path_for(&user_home()?))
}

pub fn installed_items_path_for(home: &std::path::Path) -> PathBuf {
    home.join(".on-n-off").join("installed-items.json")
}

pub fn installed_items_path() -> Result<PathBuf, AdapterError> {
    Ok(installed_items_path_for(&user_home()?))
}

pub fn normalize_skill_path(path: &str) -> String {
    let mut normalized = path.replace('/', "\\").to_lowercase();
    if !normalized.ends_with("\\skill.md") {
        normalized = format!("{}\\skill.md", normalized.trim_end_matches('\\'));
    }
    normalized
}

pub fn newest_dir(parent: &std::path::Path) -> Option<PathBuf> {
    if !parent.is_dir() {
        return None;
    }
    let mut dirs: Vec<_> = std::fs::read_dir(parent)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    if dirs.is_empty() {
        return None;
    }
    if dirs.len() == 1 {
        return dirs.pop();
    }
    dirs.into_iter().max_by_key(|path| {
        std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .ok()
    })
}

pub(crate) fn equivalent(left: &Path, right: &Path) -> bool {
    let left = std::fs::canonicalize(left).unwrap_or_else(|_| left.to_path_buf());
    let right = std::fs::canonicalize(right).unwrap_or_else(|_| right.to_path_buf());
    values_are_equivalent(&left, &right)
}

#[cfg(windows)]
fn values_are_equivalent(left: &Path, right: &Path) -> bool {
    left.to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/")
        .eq_ignore_ascii_case(
            &right
                .to_string_lossy()
                .trim_start_matches(r"\\?\")
                .replace('\\', "/"),
        )
}

#[cfg(not(windows))]
fn values_are_equivalent(left: &Path, right: &Path) -> bool {
    left == right
}

#[cfg(test)]
pub fn scratch_dir(prefix: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "{prefix}-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

#[cfg(test)]
pub fn probe_home() -> PathBuf {
    std::env::var_os("ON_N_OFF_PROBE_HOME")
        .map(PathBuf::from)
        .expect("name the home this probe reads in ON_N_OFF_PROBE_HOME")
}

#[cfg(test)]
mod tests;
