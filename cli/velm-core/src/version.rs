use std::io::{self, Write};

use serde::Serialize;

use crate::git_info::discover_repo;
use crate::paths::{read_trimmed_file, VelmPaths};
use crate::ui::{clean_text, ColorMode, OutputFormat, Renderer, Tone};

#[derive(Debug, Clone, Serialize)]
pub struct VersionReport {
    pub command: &'static str,
    pub release: String,
    pub source_kind: &'static str,
    pub revision: String,
    pub branch: String,
    pub profile: String,
    pub schema: String,
}

pub fn collect_version(paths: &VelmPaths) -> VersionReport {
    let source = paths.velm_source();
    let state = paths.velm_state();

    let release = read_trimmed_file(&source.join("VERSION")).unwrap_or_default();
    let profile = read_trimmed_file(&state.join("profile")).unwrap_or_else(|| "unknown".to_string());
    let schema = read_trimmed_file(&state.join("schema-version")).unwrap_or_default();

    let mut source_kind = "static";
    let mut revision = String::new();
    let mut branch = String::new();

    if source.join(".git").exists() {
        if let Some(repo) = discover_repo(&source, true) {
            if let Some(full) = repo.full_commit {
                source_kind = "git";
                revision = full;
                branch = repo.branch.unwrap_or_default();
            }
        }
    }

    VersionReport {
        command: "version",
        release: clean_text(&release),
        source_kind,
        revision: clean_text(&revision),
        branch: clean_text(&branch),
        profile: clean_text(&profile),
        schema: clean_text(&schema),
    }
}

pub fn format_compact(paths: &VelmPaths) -> String {
    let report = collect_version(paths);
    let short_rev = if report.revision.is_empty() {
        "static".to_string()
    } else {
        report.revision.chars().take(12).collect()
    };
    if report.release.is_empty() {
        format!("velm {short_rev}")
    } else {
        format!("velm {} ({short_rev})", report.release)
    }
}

pub fn render_version(
    report: &VersionReport,
    format: OutputFormat,
    color: ColorMode,
    paths: &VelmPaths,
    out: &mut impl Write,
) -> io::Result<()> {
    match format {
        OutputFormat::Json => {
            let s = serde_json::to_string(report).map_err(io::Error::other)?;
            writeln!(out, "{s}")
        }
        OutputFormat::Plain => writeln!(
            out,
            "version\t{}\t{}\t{}\t{}\t{}",
            report.source_kind, report.revision, report.branch, report.profile, report.release
        ),
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "version")?;
            if !report.release.is_empty() {
                r.row(out, "Release", &report.release, Tone::Accent)?;
            }
            let src_val = if report.revision.is_empty() {
                "static checkout".to_string()
            } else {
                report.revision.chars().take(12).collect()
            };
            r.row(out, "Source", &src_val, Tone::Text)?;
            if !report.branch.is_empty() {
                r.row(out, "Branch", &report.branch, Tone::Text)?;
            }
            r.row(out, "Profile", &report.profile, Tone::Text)?;
            if !report.schema.is_empty() {
                r.row(out, "Schema", &report.schema, Tone::Text)?;
            }
            Ok(())
        }
    }
}
