use std::env;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;

use crate::ui::clean_text;

pub const DIRECTIVE_ENV: &str = "VELM_DIRECTIVE_FILE";

fn append_line(line: &str) -> io::Result<bool> {
    let Some(path) = env::var_os(DIRECTIVE_ENV) else {
        return Ok(false);
    };
    if path.is_empty() {
        return Ok(false);
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{line}")?;
    Ok(true)
}

pub fn has_directive_channel() -> bool {
    env::var_os(DIRECTIVE_ENV).is_some_and(|v| !v.is_empty())
}

pub fn emit_cd(dir: &Path) -> io::Result<bool> {
    let raw = dir.to_string_lossy();
    if raw.contains('\n') || raw.contains('\r') || raw.contains('\0') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Workspace path contains unsafe control characters",
        ));
    }
    append_line(&format!("cd\t{raw}"))
}

pub fn emit_reload_theme() -> io::Result<bool> {
    append_line("reload-theme")
}

pub fn emit_title(title: &str) -> io::Result<bool> {
    let safe = clean_text(title);
    if safe.is_empty() {
        return Ok(false);
    }
    append_line(&format!("title\t{safe}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_newline_injection_in_cd_path() {
        let res = emit_cd(Path::new("/tmp/ok\nrm -rf /"));
        assert!(res.is_err());
    }
}
