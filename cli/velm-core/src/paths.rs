use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct VelmPaths {
    pub home: PathBuf,
    pub config_root: PathBuf,
    pub cache_root: PathBuf,
    pub data_root: PathBuf,
    pub state_root: PathBuf,
}

impl VelmPaths {
    pub fn resolve() -> io::Result<Self> {
        let home = resolve_home().ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "HOME directory is not set")
        })?;
        let config_root = env_path("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
        let cache_root = env_path("XDG_CACHE_HOME").unwrap_or_else(|| home.join(".cache"));
        let data_root =
            env_path("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local").join("share"));
        let state_root =
            env_path("XDG_STATE_HOME").unwrap_or_else(|| home.join(".local").join("state"));
        Ok(Self {
            home,
            config_root,
            cache_root,
            data_root,
            state_root,
        })
    }

    pub fn velm_config(&self) -> PathBuf {
        self.config_root.join("velm")
    }

    pub fn velm_state(&self) -> PathBuf {
        env_path("VELM_STATE").unwrap_or_else(|| self.state_root.join("velm"))
    }

    pub fn velm_source(&self) -> PathBuf {
        self.data_root.join("velm").join("source")
    }

    pub fn velm_themes(&self) -> PathBuf {
        let installed = self.velm_config().join("themes");
        if installed.is_dir() {
            return installed;
        }
        let from_source = self
            .velm_source()
            .join("dot_config")
            .join("velm")
            .join("themes");
        if from_source.is_dir() {
            return from_source;
        }
        installed
    }

    pub fn velm_local_themes(&self) -> PathBuf {
        self.velm_config().join("local-themes")
    }

    pub fn velm_generated(&self) -> PathBuf {
        self.velm_config().join("generated")
    }
}

fn env_path(var: &str) -> Option<PathBuf> {
    let val = env::var_os(var)?;
    if val.is_empty() {
        return None;
    }
    Some(PathBuf::from(val))
}

fn resolve_home() -> Option<PathBuf> {
    if let Some(p) = env_path("HOME") {
        return Some(p);
    }
    #[cfg(windows)]
    if let Some(p) = env_path("USERPROFILE") {
        return Some(p);
    }
    None
}

/// Canonicalize a path and strip Windows verbatim prefixes (`\\?\`) so output
/// stays compatible with PowerShell, JSON consumers, and shell display.
pub fn canonicalize_clean(path: &Path) -> io::Result<PathBuf> {
    let canon = fs::canonicalize(path)?;
    #[cfg(windows)]
    {
        let s = canon.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r#"\\?\UNC\"#) {
            return Ok(PathBuf::from(format!("\\\\{rest}")));
        }
        if let Some(rest) = s.strip_prefix(r#"\\?\"#) {
            return Ok(PathBuf::from(rest));
        }
    }
    Ok(canon)
}

pub fn path_inside(path: &Path, root: &Path) -> bool {
    #[cfg(windows)]
    {
        let p = path
            .to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase();
        let r = root
            .to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase();
        if p == r {
            return true;
        }
        p.starts_with(&format!("{r}\\"))
    }
    #[cfg(not(windows))]
    {
        path.starts_with(root)
    }
}

pub fn is_windows_python_alias(path: &Path) -> bool {
    let lower = path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    lower.ends_with("/windowsapps/python.exe") || lower.ends_with("/windowsapps/python3.exe")
}

pub fn find_on_path(name: &str) -> Option<PathBuf> {
    find_on_path_filtered(name, false)
}

pub fn find_on_path_filtered(name: &str, skip_windows_python_alias: bool) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    #[cfg(windows)]
    let exts: Vec<String> = {
        let raw = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
        raw.split(';')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase())
            .collect()
    };

    for dir in env::split_paths(&path_var) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        #[cfg(windows)]
        {
            let direct = dir.join(name);
            if direct.is_file()
                && (!skip_windows_python_alias || !is_windows_python_alias(&direct))
            {
                return Some(direct);
            }
            for ext in &exts {
                let candidate = dir.join(format!("{name}{ext}"));
                if candidate.is_file()
                    && (!skip_windows_python_alias || !is_windows_python_alias(&candidate))
                {
                    return Some(candidate);
                }
            }
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            let candidate = dir.join(name);
            if let Ok(meta) = fs::metadata(&candidate) {
                if meta.is_file()
                    && (meta.permissions().mode() & 0o111) != 0
                    && (!skip_windows_python_alias || !is_windows_python_alias(&candidate))
                {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

pub fn read_trimmed_file(path: &Path) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_python_alias_detected() {
        assert!(is_windows_python_alias(Path::new(
            r"C:\Users\dev\AppData\Local\Microsoft\WindowsApps\python3.exe"
        )));
        assert!(is_windows_python_alias(Path::new(
            "/mnt/c/Users/dev/WindowsApps/python.exe"
        )));
        assert!(!is_windows_python_alias(Path::new("/usr/bin/python3")));
    }

    #[test]
    fn path_inside_checks_boundaries() {
        assert!(path_inside(Path::new("/a/b/c"), Path::new("/a/b")));
        assert!(path_inside(Path::new("/a/b"), Path::new("/a/b")));
        assert!(!path_inside(Path::new("/a/bc"), Path::new("/a/b")));
    }
}
