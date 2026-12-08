use std::env;
use std::io::{self, IsTerminal, Stdout, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, size as terminal_size, EnterAlternateScreen,
    LeaveAlternateScreen,
};

pub fn terminal_width() -> Option<usize> {
    terminal_size().ok().map(|(cols, _)| usize::from(cols)).filter(|&c| c > 0)
}
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Tabs, Wrap};
use ratatui::{Frame, Terminal};

use velm_core::color::ThemeAudit;
use velm_core::diff::{collect_diff, DiffReport};
use velm_core::doctor::{run_doctor, DoctorReport};
use velm_core::paths::{read_trimmed_file, VelmPaths};
use velm_core::ssh::{discover_hosts, SshHost};
use velm_core::status::{collect_status, StatusReport};
use velm_core::tasks::{discover_tasks, TaskEntry};
use velm_core::theme::{
    active_prompt_layout, active_theme_name, apply_theme, audit_theme, list_catalog,
    load_manifest, resolve_auto_theme_name, resolve_theme_file, ThemeManifest,
};
use velm_core::ui::{parse_hex_rgb, Palette};
use velm_core::ws::{discover_workspaces_fast, WorkspaceEntry};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiTab {
    Workspaces,
    Tasks,
    Ssh,
    Themes,
    System,
}

impl UiTab {
    pub const ALL: [UiTab; 5] = [
        UiTab::Workspaces,
        UiTab::Tasks,
        UiTab::Ssh,
        UiTab::Themes,
        UiTab::System,
    ];

    pub fn parse(name: &str) -> Result<Self, String> {
        match name.to_ascii_lowercase().as_str() {
            "ws" | "workspace" | "workspaces" => Ok(Self::Workspaces),
            "run" | "task" | "tasks" => Ok(Self::Tasks),
            "ssh" | "host" | "hosts" => Ok(Self::Ssh),
            "theme" | "themes" | "studio" => Ok(Self::Themes),
            "system" | "status" | "health" | "doctor" => Ok(Self::System),
            other => Err(format!(
                "Unknown UI tab: {other} (expected workspaces|tasks|ssh|themes|system)"
            )),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Workspaces => "1 Workspaces",
            Self::Tasks => "2 Tasks",
            Self::Ssh => "3 SSH",
            Self::Themes => "4 Themes",
            Self::System => "5 System",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Workspaces => 0,
            Self::Tasks => 1,
            Self::Ssh => 2,
            Self::Themes => 3,
            Self::System => 4,
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

#[derive(Debug, Clone)]
pub enum UiAction {
    None,
    OpenWorkspace { path: String },
    RunTask(TaskEntry),
    ConnectSsh { host: String },
    ThemeApplied { name: String },
}

#[derive(Debug, Clone)]
struct ThemeItem {
    name: String,
    local: bool,
    manifest: ThemeManifest,
    audit: ThemeAudit,
}

#[derive(Debug, Clone)]
struct TuiColors {
    no_color: bool,
    bg: Color,
    surface: Color,
    surface_active: Color,
    line: Color,
    text: Color,
    soft: Color,
    muted: Color,
    accent: Color,
    warning: Color,
    danger: Color,
    success: Color,
}

impl TuiColors {
    fn from_palette(pal: &Palette, no_color: bool) -> Self {
        if no_color {
            return Self::plain();
        }
        Self {
            no_color: false,
            bg: Color::Reset,
            surface: Color::Reset,
            surface_active: Color::DarkGray,
            line: Color::Rgb(pal.muted.0, pal.muted.1, pal.muted.2),
            text: Color::Rgb(pal.text.0, pal.text.1, pal.text.2),
            soft: Color::Rgb(pal.soft.0, pal.soft.1, pal.soft.2),
            muted: Color::Rgb(pal.muted.0, pal.muted.1, pal.muted.2),
            accent: Color::Rgb(pal.accent.0, pal.accent.1, pal.accent.2),
            warning: Color::Rgb(pal.warning.0, pal.warning.1, pal.warning.2),
            danger: Color::Rgb(pal.danger.0, pal.danger.1, pal.danger.2),
            success: Color::Rgb(pal.success.0, pal.success.1, pal.success.2),
        }
    }

    fn from_manifest(m: &ThemeManifest, no_color: bool) -> Self {
        if no_color {
            return Self::plain();
        }
        let rgb = |hex: &str, fallback: Color| {
            parse_hex_rgb(hex)
                .map(|(r, g, b)| Color::Rgb(r, g, b))
                .unwrap_or(fallback)
        };
        Self {
            no_color: false,
            bg: rgb(&m.bg, Color::Reset),
            surface: rgb(&m.surface, Color::Reset),
            surface_active: rgb(&m.surface_active, Color::DarkGray),
            line: rgb(&m.line, Color::DarkGray),
            text: rgb(&m.text, Color::White),
            soft: rgb(&m.soft, Color::Gray),
            muted: rgb(&m.muted, Color::DarkGray),
            accent: rgb(&m.accent, Color::Cyan),
            warning: rgb(&m.warning, Color::Yellow),
            danger: rgb(&m.danger, Color::Red),
            success: rgb(&m.success, Color::Green),
        }
    }

    fn plain() -> Self {
        Self {
            no_color: true,
            bg: Color::Reset,
            surface: Color::Reset,
            surface_active: Color::Reset,
            line: Color::Reset,
            text: Color::Reset,
            soft: Color::Reset,
            muted: Color::Reset,
            accent: Color::Reset,
            warning: Color::Reset,
            danger: Color::Reset,
            success: Color::Reset,
        }
    }
}

struct SystemData {
    status: StatusReport,
    doctor: DoctorReport,
    diff: Option<DiffReport>,
}

struct AppState {
    paths: VelmPaths,
    cwd: PathBuf,
    profile: String,
    tab: UiTab,
    filter: String,
    filtering: bool,
    selected: usize,
    workspaces: Option<Vec<WorkspaceEntry>>,
    tasks: Option<Vec<TaskEntry>>,
    hosts: Option<Vec<SshHost>>,
    themes: Option<Vec<ThemeItem>>,
    system: Option<SystemData>,
    active_theme: String,
    base_colors: TuiColors,
    colors: TuiColors,
    preview_dirty: bool,
    osc_enabled: bool,
    original_manifest: Option<ThemeManifest>,
    committed_manifest: Option<ThemeManifest>,
    notice: Option<String>,
}

impl AppState {
    fn new(paths: &VelmPaths, cwd: &Path, initial_tab: UiTab) -> Self {
        let no_color = env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
        let in_tmux = env::var_os("TMUX").is_some_and(|v| !v.is_empty());
        let osc_enabled = !no_color
            && !in_tmux
            && env::var("VELM_LIVE_OSC").ok().as_deref() != Some("0");

        let profile = read_trimmed_file(&paths.velm_state().join("profile"))
            .unwrap_or_else(|| "unknown".to_string());
        let active_theme = active_theme_name(paths);
        let original_manifest = resolve_theme_file(paths, &active_theme)
            .and_then(|(f, _)| load_manifest(&f).ok());

        let base_colors = match &original_manifest {
            Some(m) => TuiColors::from_manifest(m, no_color),
            None => TuiColors::from_palette(&Palette::load(paths), no_color),
        };

        let mut app = Self {
            paths: paths.clone(),
            cwd: cwd.to_path_buf(),
            profile,
            tab: initial_tab,
            filter: String::new(),
            filtering: false,
            selected: 0,
            workspaces: None,
            tasks: None,
            hosts: None,
            themes: None,
            system: None,
            active_theme,
            colors: base_colors.clone(),
            base_colors,
            preview_dirty: false,
            osc_enabled,
            original_manifest,
            committed_manifest: None,
            notice: None,
        };
        app.ensure_tab_loaded(initial_tab, false);
        if initial_tab == UiTab::Themes {
            if let Some(pos) = app
                .themes_slice()
                .iter()
                .position(|t| t.name == app.active_theme)
            {
                app.selected = pos;
            }
        }
        app
    }

    fn ensure_tab_loaded(&mut self, tab: UiTab, force: bool) {
        match tab {
            UiTab::Workspaces if force || self.workspaces.is_none() => {
                self.workspaces = Some(discover_workspaces_fast(&self.paths).workspaces);
            }
            UiTab::Tasks if force || self.tasks.is_none() => {
                self.tasks = Some(
                    discover_tasks(&self.cwd)
                        .map(|r| r.tasks)
                        .unwrap_or_default(),
                );
            }
            UiTab::Ssh if force || self.hosts.is_none() => {
                self.hosts = Some(discover_hosts(&self.paths).hosts);
            }
            UiTab::Themes if force || self.themes.is_none() => {
                let items: Vec<ThemeItem> = list_catalog(&self.paths)
                    .into_iter()
                    .filter_map(|c| {
                        let manifest = load_manifest(&c.path).ok()?;
                        let audit = audit_theme(&manifest);
                        Some(ThemeItem {
                            name: c.name,
                            local: c.local,
                            manifest,
                            audit,
                        })
                    })
                    .collect();
                self.themes = Some(items);
            }
            UiTab::System if force || self.system.is_none() => {
                let status = collect_status(&self.paths, &self.cwd);
                let doctor = run_doctor(&self.paths, true);
                let diff = collect_diff(&self.paths, false).ok();
                self.system = Some(SystemData {
                    status,
                    doctor,
                    diff,
                });
            }
            _ => {}
        }
    }

    fn workspaces_slice(&self) -> &[WorkspaceEntry] {
        self.workspaces.as_deref().unwrap_or(&[])
    }

    fn tasks_slice(&self) -> &[TaskEntry] {
        self.tasks.as_deref().unwrap_or(&[])
    }

    fn hosts_slice(&self) -> &[SshHost] {
        self.hosts.as_deref().unwrap_or(&[])
    }

    fn themes_slice(&self) -> &[ThemeItem] {
        self.themes.as_deref().unwrap_or(&[])
    }

    fn filtered_workspace_indices(&self) -> Vec<usize> {
        let q = self.filter.to_ascii_lowercase();
        self.workspaces_slice()
            .iter()
            .enumerate()
            .filter(|(_, w)| {
                q.is_empty()
                    || w.name.to_ascii_lowercase().contains(&q)
                    || w.path.to_ascii_lowercase().contains(&q)
                    || w.branch
                        .as_deref()
                        .is_some_and(|b| b.to_ascii_lowercase().contains(&q))
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn filtered_task_indices(&self) -> Vec<usize> {
        let q = self.filter.to_ascii_lowercase();
        self.tasks_slice()
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                q.is_empty()
                    || t.name.to_ascii_lowercase().contains(&q)
                    || t.source.to_ascii_lowercase().contains(&q)
                    || t.command.to_ascii_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn filtered_host_indices(&self) -> Vec<usize> {
        let q = self.filter.to_ascii_lowercase();
        self.hosts_slice()
            .iter()
            .enumerate()
            .filter(|(_, h)| {
                q.is_empty()
                    || h.alias.to_ascii_lowercase().contains(&q)
                    || h.hostname
                        .as_deref()
                        .is_some_and(|hn| hn.to_ascii_lowercase().contains(&q))
                    || h.env_role
                        .as_deref()
                        .is_some_and(|r| r.to_ascii_lowercase().contains(&q))
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn filtered_theme_indices(&self) -> Vec<usize> {
        let q = self.filter.to_ascii_lowercase();
        self.themes_slice()
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                q.is_empty()
                    || t.name.to_ascii_lowercase().contains(&q)
                    || t.manifest.label.to_ascii_lowercase().contains(&q)
                    || t.manifest.appearance.to_ascii_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn current_len(&self) -> usize {
        match self.tab {
            UiTab::Workspaces => self.filtered_workspace_indices().len(),
            UiTab::Tasks => self.filtered_task_indices().len(),
            UiTab::Ssh => self.filtered_host_indices().len(),
            UiTab::Themes => self.filtered_theme_indices().len(),
            UiTab::System => 0,
        }
    }

    fn clamp_selection(&mut self) {
        let len = self.current_len();
        if len == 0 {
            self.selected = 0;
        } else if self.selected >= len {
            self.selected = len - 1;
        }
    }

    fn move_down(&mut self) {
        let len = self.current_len();
        if len > 0 {
            self.selected = (self.selected + 1) % len;
        }
    }

    fn move_up(&mut self) {
        let len = self.current_len();
        if len > 0 {
            self.selected = (self.selected + len - 1) % len;
        }
    }

    fn move_top(&mut self) {
        self.selected = 0;
    }

    fn move_bottom(&mut self) {
        let len = self.current_len();
        if len > 0 {
            self.selected = len - 1;
        }
    }

    fn move_page_down(&mut self) {
        let len = self.current_len();
        if len > 0 {
            self.selected = (self.selected + 10).min(len - 1);
        }
    }

    fn move_page_up(&mut self) {
        self.selected = self.selected.saturating_sub(10);
    }

    fn switch_tab(&mut self, next_tab: UiTab) {
        if self.tab == next_tab {
            return;
        }
        self.tab = next_tab;
        self.filter.clear();
        self.filtering = false;
        self.selected = 0;
        self.notice = None;
        self.ensure_tab_loaded(next_tab, false);
        if next_tab == UiTab::Themes {
            if let Some(pos) = self
                .themes_slice()
                .iter()
                .position(|t| t.name == self.active_theme)
            {
                self.selected = pos;
            }
        }
    }

    fn selected_theme(&self) -> Option<&ThemeItem> {
        let idxs = self.filtered_theme_indices();
        idxs.get(self.selected)
            .and_then(|&i| self.themes_slice().get(i))
    }

    fn sync_theme_preview(&mut self) {
        if self.tab == UiTab::Themes {
            if let Some(item) = self.selected_theme().cloned() {
                self.colors = TuiColors::from_manifest(&item.manifest, self.base_colors.no_color);
                if self.osc_enabled {
                    write_osc_manifest(&item.manifest);
                    self.preview_dirty = true;
                }
                return;
            }
        }
        if self.preview_dirty {
            self.revert_osc();
        }
        self.colors = self.base_colors.clone();
    }

    fn revert_osc(&mut self) {
        if self.preview_dirty && self.osc_enabled {
            if let Some(orig) = &self.original_manifest {
                write_osc_manifest(orig);
            }
            self.preview_dirty = false;
        }
    }
}

impl Drop for AppState {
    fn drop(&mut self) {
        self.revert_osc();
    }
}

fn write_osc_manifest(m: &ThemeManifest) {
    let mut seq = format!(
        "\x1b]11;{}\x07\x1b]10;{}\x07\x1b]12;{}\x07",
        m.bg, m.text, m.accent
    );
    for (idx, slot) in m.ansi_slots().iter().enumerate() {
        if let Some(hex) = slot {
            seq.push_str(&format!("\x1b]4;{idx};{hex}\x07"));
        }
    }
    let mut out = io::stdout().lock();
    let _ = out.write_all(seq.as_bytes());
    let _ = out.flush();
}

struct TerminalGuard {
    terminal: Terminal<CrosstermBackend<Stdout>>,
}

impl TerminalGuard {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        if let Err(err) = execute!(stdout, EnterAlternateScreen) {
            let _ = disable_raw_mode();
            return Err(err);
        }
        let backend = CrosstermBackend::new(stdout);
        match Terminal::new(backend) {
            Ok(terminal) => Ok(Self { terminal }),
            Err(err) => {
                let _ = disable_raw_mode();
                let mut out = io::stdout();
                let _ = execute!(out, LeaveAlternateScreen);
                Err(err)
            }
        }
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(self.terminal.backend_mut(), LeaveAlternateScreen);
        let _ = self.terminal.show_cursor();
    }
}

pub fn run_ui(paths: &VelmPaths, cwd: &Path, initial_tab: UiTab) -> Result<UiAction, String> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err("velm ui requires an interactive terminal (TTY).".to_string());
    }
    if env::var("TERM").ok().as_deref() == Some("dumb") {
        return Err("velm ui is disabled when TERM=dumb.".to_string());
    }

    let mut app = AppState::new(paths, cwd, initial_tab);
    let mut guard =
        TerminalGuard::enter().map_err(|e| format!("Could not initialize terminal UI: {e}"))?;

    if app.tab == UiTab::Themes {
        app.sync_theme_preview();
    }

    let action = loop {
        guard
            .terminal
            .draw(|frame| draw_ui(frame, &app))
            .map_err(|e| format!("Terminal draw error: {e}"))?;

        if !event::poll(Duration::from_millis(200)).map_err(|e| e.to_string())? {
            continue;
        }
        let Event::Key(key) = event::read().map_err(|e| e.to_string())? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            app.revert_osc();
            break UiAction::None;
        }

        if app.filtering {
            match key.code {
                KeyCode::Esc => {
                    app.filtering = false;
                    app.filter.clear();
                    app.clamp_selection();
                    app.sync_theme_preview();
                }
                KeyCode::Enter => {
                    app.filtering = false;
                }
                KeyCode::Backspace => {
                    app.filter.pop();
                    app.clamp_selection();
                    app.sync_theme_preview();
                }
                KeyCode::Char(c) => {
                    app.filter.push(c);
                    app.clamp_selection();
                    app.sync_theme_preview();
                }
                _ => {}
            }
            continue;
        }

        match key.code {
            KeyCode::Char('q') => {
                app.revert_osc();
                break UiAction::None;
            }
            KeyCode::Esc => {
                if !app.filter.is_empty() {
                    app.filter.clear();
                    app.clamp_selection();
                    app.sync_theme_preview();
                } else {
                    app.revert_osc();
                    break UiAction::None;
                }
            }
            KeyCode::Home | KeyCode::Char('g') => {
                app.move_top();
                app.sync_theme_preview();
            }
            KeyCode::End | KeyCode::Char('G') => {
                app.move_bottom();
                app.sync_theme_preview();
            }
            KeyCode::PageDown => {
                app.move_page_down();
                app.sync_theme_preview();
            }
            KeyCode::PageUp => {
                app.move_page_up();
                app.sync_theme_preview();
            }
            KeyCode::Char('a') if app.tab == UiTab::Themes => {
                let (auto_name, os_app) = resolve_auto_theme_name(&app.paths);
                app.filter.clear();
                if let Some(pos) = app
                    .themes_slice()
                    .iter()
                    .position(|t| t.name == auto_name)
                {
                    app.selected = pos;
                    app.sync_theme_preview();
                    app.notice = Some(format!("OS appearance: {os_app} ({auto_name}) — Enter to apply"));
                }
            }
            KeyCode::Char('/') if app.tab != UiTab::System => {
                app.filtering = true;
                app.notice = None;
            }
            KeyCode::Char('r') => {
                app.ensure_tab_loaded(app.tab, true);
                app.clamp_selection();
                app.notice = Some("Refreshed".to_string());
            }
            KeyCode::Tab => {
                app.switch_tab(app.tab.next());
                app.sync_theme_preview();
            }
            KeyCode::BackTab => {
                app.switch_tab(app.tab.prev());
                app.sync_theme_preview();
            }
            KeyCode::Char('1') => {
                app.switch_tab(UiTab::Workspaces);
                app.sync_theme_preview();
            }
            KeyCode::Char('2') => {
                app.switch_tab(UiTab::Tasks);
                app.sync_theme_preview();
            }
            KeyCode::Char('3') => {
                app.switch_tab(UiTab::Ssh);
                app.sync_theme_preview();
            }
            KeyCode::Char('4') => {
                app.switch_tab(UiTab::Themes);
                app.sync_theme_preview();
            }
            KeyCode::Char('5') => {
                app.switch_tab(UiTab::System);
                app.sync_theme_preview();
            }
            KeyCode::Down | KeyCode::Char('j') => {
                app.move_down();
                app.sync_theme_preview();
            }
            KeyCode::Up | KeyCode::Char('k') => {
                app.move_up();
                app.sync_theme_preview();
            }
            KeyCode::Enter => match app.tab {
                UiTab::Workspaces => {
                    let idxs = app.filtered_workspace_indices();
                    if let Some(&i) = idxs.get(app.selected) {
                        let path = app.workspaces_slice()[i].path.clone();
                        app.revert_osc();
                        break UiAction::OpenWorkspace { path };
                    }
                }
                UiTab::Tasks => {
                    let idxs = app.filtered_task_indices();
                    if let Some(&i) = idxs.get(app.selected) {
                        let task = app.tasks_slice()[i].clone();
                        app.revert_osc();
                        break UiAction::RunTask(task);
                    }
                }
                UiTab::Ssh => {
                    let idxs = app.filtered_host_indices();
                    if let Some(&i) = idxs.get(app.selected) {
                        let host = app.hosts_slice()[i].alias.clone();
                        app.revert_osc();
                        break UiAction::ConnectSsh { host };
                    }
                }
                UiTab::Themes => {
                    if let Some(item) = app.selected_theme().cloned() {
                        match apply_theme(paths, &item.name, false) {
                            Ok(_) => {
                                app.preview_dirty = false;
                                app.committed_manifest = Some(item.manifest);
                                break UiAction::ThemeApplied { name: item.name };
                            }
                            Err(err) => {
                                app.notice = Some(err);
                            }
                        }
                    }
                }
                UiTab::System => {}
            },
            _ => {}
        }
    };

    let committed = app.committed_manifest.take();
    let osc_enabled = app.osc_enabled;
    drop(guard);
    drop(app);
    // Emit committed theme OSC on the primary screen after leaving AlternateScreen.
    if let Some(manifest) = committed {
        if osc_enabled {
            write_osc_manifest(&manifest);
        }
    }
    Ok(action)
}

fn draw_ui(frame: &mut Frame<'_>, app: &AppState) {
    let c = &app.colors;
    let area = frame.area();

    let bg_block = Block::default().style(Style::default().bg(c.bg).fg(c.text));
    frame.render_widget(bg_block, area);

    if area.width < 40 || area.height < 10 {
        let msg = Paragraph::new(Line::from(Span::styled(
            "velm ui · resize terminal (>= 40x10) or press q",
            Style::default().fg(c.muted),
        )))
        .wrap(Wrap { trim: true });
        frame.render_widget(msg, area);
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Min(8),
            Constraint::Length(2),
        ])
        .split(area);

    draw_header(frame, chunks[0], app);

    match app.tab {
        UiTab::Workspaces => draw_workspaces(frame, chunks[1], app),
        UiTab::Tasks => draw_tasks(frame, chunks[1], app),
        UiTab::Ssh => draw_ssh(frame, chunks[1], app),
        UiTab::Themes => draw_themes(frame, chunks[1], app),
        UiTab::System => draw_system(frame, chunks[1], app),
    }

    draw_footer(frame, chunks[2], app);
}

fn draw_header(frame: &mut Frame<'_>, area: Rect, app: &AppState) {
    let c = &app.colors;
    let titles: Vec<Line<'_>> = UiTab::ALL
        .iter()
        .map(|t| Line::from(Span::raw(t.label())))
        .collect();
    let tabs = Tabs::new(titles)
        .select(app.tab.index())
        .divider(Span::styled(" │ ", Style::default().fg(c.line)))
        .style(Style::default().fg(c.muted).bg(c.bg))
        .highlight_style(
            Style::default()
                .fg(c.accent)
                .bg(c.bg)
                .add_modifier(Modifier::BOLD),
        )
        .block(
            Block::default()
                .borders(Borders::BOTTOM)
                .border_style(Style::default().fg(c.line))
                .title(Span::styled(
                    format!(" velm · {} ", app.profile),
                    Style::default().fg(c.text).add_modifier(Modifier::BOLD),
                )),
        );
    frame.render_widget(tabs, area);
}

fn draw_footer(frame: &mut Frame<'_>, area: Rect, app: &AppState) {
    let c = &app.colors;
    let content = if let Some(msg) = &app.notice {
        Line::from(Span::styled(format!(" ● {msg}"), Style::default().fg(c.accent)))
    } else if app.filtering {
        Line::from(vec![
            Span::styled(" / ", Style::default().fg(c.accent).add_modifier(Modifier::BOLD)),
            Span::styled(app.filter.as_str(), Style::default().fg(c.text)),
            Span::styled("▏  (Enter lock · Esc clear)", Style::default().fg(c.muted)),
        ])
    } else {
        let hint = match app.tab {
            UiTab::Workspaces => " ↑↓ move · Enter switch · / filter · r refresh · 1-5 · q quit",
            UiTab::Tasks => " ↑↓ move · Enter run · / filter · r refresh · 1-5 · q quit",
            UiTab::Ssh => " ↑↓ move · Enter connect · / filter · r refresh · 1-5 · q quit",
            UiTab::Themes => " ↑↓ preview · a OS theme · Enter apply · Esc revert",
            UiTab::System => " r refresh · 1-5 tabs · Tab next · q quit",
        };
        Line::from(Span::styled(hint, Style::default().fg(c.muted)))
    };

    let footer = Paragraph::new(content).block(
        Block::default()
            .borders(Borders::TOP)
            .border_style(Style::default().fg(c.line))
            .style(Style::default().bg(c.bg)),
    );
    frame.render_widget(footer, area);
}

fn split_master_detail(area: Rect) -> (Rect, Rect) {
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(44), Constraint::Percentage(56)])
        .split(area);
    (panes[0], panes[1])
}

fn pane_block<'a>(title: &'a str, c: &TuiColors, focused: bool) -> Block<'a> {
    let border = if focused { c.soft } else { c.line };
    Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border))
        .style(Style::default().bg(c.bg).fg(c.text))
        .title(Span::styled(
            format!(" {title} "),
            Style::default().fg(c.soft).add_modifier(Modifier::BOLD),
        ))
}

fn highlight_style(c: &TuiColors) -> Style {
    if c.no_color {
        Style::default().add_modifier(Modifier::REVERSED)
    } else {
        Style::default()
            .bg(c.surface_active)
            .fg(c.text)
            .add_modifier(Modifier::BOLD)
    }
}

fn draw_workspaces(frame: &mut Frame<'_>, area: Rect, app: &AppState) {
    let c = &app.colors;
    let (left, right) = split_master_detail(area);
    let idxs = app.filtered_workspace_indices();
    let workspaces = app.workspaces_slice();

    let items: Vec<ListItem<'_>> = idxs
        .iter()
        .map(|&i| {
            let w = &workspaces[i];
            let pin_tag = if w.pinned { "◆ " } else { "  " };
            let branch = w.branch.as_deref().unwrap_or("");
            ListItem::new(Line::from(vec![
                Span::styled(pin_tag, Style::default().fg(c.accent)),
                Span::styled(&w.name, Style::default().fg(c.text)),
                Span::styled(format!("  {branch}"), Style::default().fg(c.muted)),
            ]))
        })
        .collect();

    let list = List::new(items)
        .block(pane_block("Workspaces", c, true))
        .highlight_style(highlight_style(c))
        .highlight_symbol("› ");
    let mut state = ListState::default();
    if !idxs.is_empty() {
        state.select(Some(app.selected.min(idxs.len() - 1)));
    }
    frame.render_stateful_widget(list, left, &mut state);

    let detail_lines = if let Some(&i) = idxs.get(app.selected) {
        let w = &workspaces[i];
        let mut lines = vec![
            Line::from(vec![
                Span::styled("Name      ", Style::default().fg(c.soft)),
                Span::styled(&w.name, Style::default().fg(c.accent).add_modifier(Modifier::BOLD)),
            ]),
            Line::from(vec![
                Span::styled("Path      ", Style::default().fg(c.soft)),
                Span::styled(&w.path, Style::default().fg(c.text)),
            ]),
            Line::from(vec![
                Span::styled("Branch    ", Style::default().fg(c.soft)),
                Span::styled(w.branch.as_deref().unwrap_or("(none)"), Style::default().fg(c.text)),
            ]),
        ];
        if w.has_manifest {
            let (lbl, col) = if w.trusted {
                ("trusted (.velm.toml)", c.success)
            } else {
                ("untrusted (.velm.toml — run `velm ws trust`)", c.warning)
            };
            lines.push(Line::from(vec![
                Span::styled("Layout    ", Style::default().fg(c.soft)),
                Span::styled(lbl, Style::default().fg(col)),
            ]));
        }
        lines
    } else {
        vec![Line::from(Span::styled(
            "No matching workspaces. Pin one with `velm ws pin .`.",
            Style::default().fg(c.muted),
        ))]
    };

    let detail = Paragraph::new(detail_lines)
        .block(pane_block("Details", c, false))
        .wrap(Wrap { trim: false });
    frame.render_widget(detail, right);
}

fn draw_tasks(frame: &mut Frame<'_>, area: Rect, app: &AppState) {
    let c = &app.colors;
    let (left, right) = split_master_detail(area);
    let idxs = app.filtered_task_indices();
    let tasks = app.tasks_slice();

    let items: Vec<ListItem<'_>> = idxs
        .iter()
        .map(|&i| {
            let t = &tasks[i];
            ListItem::new(Line::from(vec![
                Span::styled(format!("{:<6} ", t.source), Style::default().fg(c.accent)),
                Span::styled(&t.name, Style::default().fg(c.text)),
            ]))
        })
        .collect();

    let list = List::new(items)
        .block(pane_block("Project Tasks", c, true))
        .highlight_style(highlight_style(c))
        .highlight_symbol("› ");
    let mut state = ListState::default();
    if !idxs.is_empty() {
        state.select(Some(app.selected.min(idxs.len() - 1)));
    }
    frame.render_stateful_widget(list, left, &mut state);

    let detail_lines = if let Some(&i) = idxs.get(app.selected) {
        let t = &tasks[i];
        let mut lines = vec![
            Line::from(vec![
                Span::styled("Task      ", Style::default().fg(c.soft)),
                Span::styled(
                    format!("{}:{}", t.source, t.name),
                    Style::default().fg(c.accent).add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(vec![
                Span::styled("Command   ", Style::default().fg(c.soft)),
                Span::styled(&t.command, Style::default().fg(c.text)),
            ]),
            Line::from(vec![
                Span::styled("Source    ", Style::default().fg(c.soft)),
                Span::styled(&t.file, Style::default().fg(c.muted)),
            ]),
        ];
        if !t.description.is_empty() {
            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled(&t.description, Style::default().fg(c.soft))));
        }
        lines
    } else {
        vec![Line::from(Span::styled(
            "No repository tasks discovered in current workspace.",
            Style::default().fg(c.muted),
        ))]
    };

    let detail = Paragraph::new(detail_lines)
        .block(pane_block("Command Preview", c, false))
        .wrap(Wrap { trim: false });
    frame.render_widget(detail, right);
}

fn draw_ssh(frame: &mut Frame<'_>, area: Rect, app: &AppState) {
    let c = &app.colors;
    let (left, right) = split_master_detail(area);
    let idxs = app.filtered_host_indices();
    let hosts = app.hosts_slice();

    let items: Vec<ListItem<'_>> = idxs
        .iter()
        .map(|&i| {
            let h = &hosts[i];
            let (badge, col) = match h.env_role.as_deref() {
                Some("prod") => ("▲ prod ", c.danger),
                Some("staging") => ("▲ stg  ", c.warning),
                Some("dev") => ("● dev  ", c.success),
                _ => ("       ", c.muted),
            };
            ListItem::new(Line::from(vec![
                Span::styled(badge, Style::default().fg(col)),
                Span::styled(&h.alias, Style::default().fg(c.text)),
            ]))
        })
        .collect();

    let list = List::new(items)
        .block(pane_block("SSH Hosts", c, true))
        .highlight_style(highlight_style(c))
        .highlight_symbol("› ");
    let mut state = ListState::default();
    if !idxs.is_empty() {
        state.select(Some(app.selected.min(idxs.len() - 1)));
    }
    frame.render_stateful_widget(list, left, &mut state);

    let detail_lines = if let Some(&i) = idxs.get(app.selected) {
        let h = &hosts[i];
        let mut lines = vec![
            Line::from(vec![
                Span::styled("Alias     ", Style::default().fg(c.soft)),
                Span::styled(&h.alias, Style::default().fg(c.accent).add_modifier(Modifier::BOLD)),
            ]),
            Line::from(vec![
                Span::styled("HostName  ", Style::default().fg(c.soft)),
                Span::styled(h.hostname.as_deref().unwrap_or(&h.alias), Style::default().fg(c.text)),
            ]),
            Line::from(vec![
                Span::styled("User      ", Style::default().fg(c.soft)),
                Span::styled(h.user.as_deref().unwrap_or("(default)"), Style::default().fg(c.text)),
            ]),
            Line::from(vec![
                Span::styled("Port      ", Style::default().fg(c.soft)),
                Span::styled(h.port.as_deref().unwrap_or("22"), Style::default().fg(c.text)),
            ]),
        ];
        if let Some(jump) = &h.proxy_jump {
            lines.push(Line::from(vec![
                Span::styled("Jump      ", Style::default().fg(c.soft)),
                Span::styled(jump, Style::default().fg(c.soft)),
            ]));
        }
        if let Some(role) = &h.env_role {
            let col = if role == "prod" { c.danger } else { c.warning };
            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled(
                format!("Guardrail: {role} visual tint enabled on connect"),
                Style::default().fg(col),
            )));
        }
        lines
    } else {
        vec![Line::from(Span::styled(
            "No SSH hosts found in ~/.ssh/config.",
            Style::default().fg(c.muted),
        ))]
    };

    let detail = Paragraph::new(detail_lines)
        .block(pane_block("Connection", c, false))
        .wrap(Wrap { trim: false });
    frame.render_widget(detail, right);
}

fn draw_themes(frame: &mut Frame<'_>, area: Rect, app: &AppState) {
    let c = &app.colors;
    let (left, right) = split_master_detail(area);
    let idxs = app.filtered_theme_indices();
    let themes = app.themes_slice();

    let items: Vec<ListItem<'_>> = idxs
        .iter()
        .map(|&i| {
            let t = &themes[i];
            let marker = if t.name == app.active_theme { "● " } else { "  " };
            let origin = if t.local { " · local" } else { "" };
            ListItem::new(Line::from(vec![
                Span::styled(marker, Style::default().fg(c.accent)),
                Span::styled(&t.name, Style::default().fg(c.text)),
                Span::styled(
                    format!("  ({}{origin})", t.manifest.appearance),
                    Style::default().fg(c.muted),
                ),
            ]))
        })
        .collect();

    let list = List::new(items)
        .block(pane_block("Theme Studio", c, true))
        .highlight_style(highlight_style(c))
        .highlight_symbol("› ");
    let mut state = ListState::default();
    if !idxs.is_empty() {
        state.select(Some(app.selected.min(idxs.len() - 1)));
    }
    frame.render_stateful_widget(list, left, &mut state);

    let preview_lines = if let Some(item) = app.selected_theme() {
        let m = &item.manifest;
        let audit_line = if item.audit.ok {
            Line::from(Span::styled(
                "● WCAG + OKLCH + ANSI poles: PASS",
                Style::default().fg(c.success),
            ))
        } else {
            Line::from(Span::styled(
                format!("✕ {} contrast/perceptual issue(s)", item.audit.errors),
                Style::default().fg(c.danger),
            ))
        };

        let mut swatch_spans = vec![Span::styled("Swatches  ", Style::default().fg(c.soft))];
        for hex in [
            m.surface.as_str(),
            m.surface_active.as_str(),
            m.line.as_str(),
            m.muted.as_str(),
            m.soft.as_str(),
            m.text.as_str(),
            m.accent.as_str(),
            m.success.as_str(),
            m.warning.as_str(),
            m.danger.as_str(),
        ] {
            let col = if c.no_color {
                Color::Reset
            } else {
                parse_hex_rgb(hex)
                    .map(|(r, g, b)| Color::Rgb(r, g, b))
                    .unwrap_or(Color::Reset)
            };
            swatch_spans.push(Span::styled("██ ", Style::default().fg(col)));
        }

        let diff_add_bg = if c.no_color {
            Color::Reset
        } else {
            parse_hex_rgb(m.diff_plus_bg())
                .map(|(r, g, b)| Color::Rgb(r, g, b))
                .unwrap_or(c.surface)
        };
        let diff_del_bg = if c.no_color {
            Color::Reset
        } else {
            parse_hex_rgb(m.diff_minus_bg())
                .map(|(r, g, b)| Color::Rgb(r, g, b))
                .unwrap_or(c.surface)
        };

        vec![
            Line::from(vec![
                Span::styled(
                    &m.label,
                    Style::default().fg(c.accent).add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!("  ({})", m.appearance), Style::default().fg(c.muted)),
            ]),
            Line::from(Span::styled(&m.description, Style::default().fg(c.soft))),
            Line::raw(""),
            Line::from(vec![
                Span::styled("~/work/api", Style::default().fg(c.accent)),
                Span::styled("  main", Style::default().fg(c.soft)),
                Span::styled(" ~2", Style::default().fg(c.warning)),
                Span::styled("  node 22  ", Style::default().fg(c.muted)),
                Span::styled("❯ ", Style::default().fg(c.text)),
                Span::styled("velm ", Style::default().fg(c.accent).add_modifier(Modifier::BOLD)),
                Span::styled("status", Style::default().fg(c.text)),
            ]),
            Line::raw(""),
            Line::from(Span::styled(
                "- let timeout = 30;",
                Style::default().fg(c.danger).bg(diff_del_bg),
            )),
            Line::from(Span::styled(
                "+ let timeout = 100;",
                Style::default().fg(c.success).bg(diff_add_bg),
            )),
            Line::raw(""),
            Line::from(swatch_spans),
            Line::raw(""),
            audit_line,
        ]
    } else {
        vec![Line::from(Span::styled(
            "No themes available.",
            Style::default().fg(c.muted),
        ))]
    };

    let preview = Paragraph::new(preview_lines)
        .block(pane_block("Live Preview", c, false))
        .wrap(Wrap { trim: false });
    frame.render_widget(preview, right);
}

fn draw_system(frame: &mut Frame<'_>, area: Rect, app: &AppState) {
    let c = &app.colors;
    let (left, right) = split_master_detail(area);
    let Some(sys) = &app.system else {
        return;
    };

    let st = &sys.status;
    let mut left_lines = vec![
        Line::from(vec![
            Span::styled("Profile   ", Style::default().fg(c.soft)),
            Span::styled(&st.version.profile, Style::default().fg(c.text)),
        ]),
        Line::from(vec![
            Span::styled("Release   ", Style::default().fg(c.soft)),
            Span::styled(
                if st.version.release.is_empty() {
                    "dev"
                } else {
                    &st.version.release
                },
                Style::default().fg(c.accent).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("Engine    ", Style::default().fg(c.soft)),
            Span::styled(
                format!("native {}", env!("CARGO_PKG_VERSION")),
                Style::default().fg(c.muted),
            ),
        ]),
        Line::from(vec![
            Span::styled("Theme     ", Style::default().fg(c.soft)),
            Span::styled(
                format!(
                    "{} ({} · {})",
                    st.theme.name,
                    st.theme.appearance,
                    active_prompt_layout(&app.paths).as_str()
                ),
                Style::default().fg(c.text),
            ),
        ]),
        Line::from(vec![
            Span::styled("Backups   ", Style::default().fg(c.soft)),
            Span::styled(
                format!(
                    "{} tx · {} manual",
                    st.safety.transaction_backups, st.safety.manual_backups
                ),
                Style::default().fg(c.muted),
            ),
        ]),
    ];

    if let Some(d) = &sys.diff {
        let drifted = d.summary.modified + d.summary.missing;
        let (lbl, col) = if drifted == 0 {
            (format!("● clean ({} files)", d.summary.checked), c.success)
        } else {
            (
                format!(
                    "▲ {} modified · {} missing",
                    d.summary.modified, d.summary.missing
                ),
                c.warning,
            )
        };
        left_lines.push(Line::from(vec![
            Span::styled("Drift     ", Style::default().fg(c.soft)),
            Span::styled(lbl, Style::default().fg(col)),
        ]));
    }

    let left_panel = Paragraph::new(left_lines)
        .block(pane_block("Workbench Status", c, false))
        .wrap(Wrap { trim: false });
    frame.render_widget(left_panel, left);

    let doc = &sys.doctor;
    let mut right_lines = vec![Line::from(vec![
        Span::styled(
            format!("{} pass", doc.summary.pass),
            Style::default().fg(c.success),
        ),
        Span::styled("  ·  ", Style::default().fg(c.muted)),
        Span::styled(
            format!("{} warn", doc.summary.warning),
            Style::default().fg(if doc.summary.warning > 0 {
                c.warning
            } else {
                c.muted
            }),
        ),
        Span::styled("  ·  ", Style::default().fg(c.muted)),
        Span::styled(
            format!("{} fail", doc.summary.failure),
            Style::default().fg(if doc.summary.failure > 0 {
                c.danger
            } else {
                c.muted
            }),
        ),
    ])];

    let issues: Vec<_> = doc.checks.iter().filter(|chk| chk.status != "pass").collect();
    if issues.is_empty() {
        right_lines.push(Line::raw(""));
        right_lines.push(Line::from(Span::styled(
            "● Environment healthy",
            Style::default().fg(c.success),
        )));
    } else {
        right_lines.push(Line::raw(""));
        for chk in issues.iter().take(10) {
            let col = if chk.status == "fail" {
                c.danger
            } else {
                c.warning
            };
            let msg = if chk.detail.is_empty() {
                &chk.value
            } else {
                &chk.detail
            };
            right_lines.push(Line::from(vec![
                Span::styled(format!("▲ {:<16} ", chk.label), Style::default().fg(col)),
                Span::styled(msg.as_str(), Style::default().fg(c.text)),
            ]));
        }
    }

    let right_panel = Paragraph::new(right_lines)
        .block(pane_block("Health (doctor --quick)", c, false))
        .wrap(Wrap { trim: false });
    frame.render_widget(right_panel, right);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_parsing_and_cycling_work() {
        assert_eq!(UiTab::parse("ws").unwrap(), UiTab::Workspaces);
        assert_eq!(UiTab::parse("themes").unwrap(), UiTab::Themes);
        assert_eq!(UiTab::parse("health").unwrap(), UiTab::System);
        assert!(UiTab::parse("bogus").is_err());

        assert_eq!(UiTab::Workspaces.next(), UiTab::Tasks);
        assert_eq!(UiTab::System.next(), UiTab::Workspaces);
        assert_eq!(UiTab::Workspaces.prev(), UiTab::System);
    }

    #[test]
    fn non_tty_refuses_cleanly() {
        let paths = VelmPaths::resolve().unwrap_or(VelmPaths {
            home: env::temp_dir(),
            config_root: env::temp_dir(),
            cache_root: env::temp_dir(),
            data_root: env::temp_dir(),
            state_root: env::temp_dir(),
        });
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            let err = run_ui(&paths, &env::temp_dir(), UiTab::Workspaces).unwrap_err();
            assert!(err.contains("interactive terminal"));
        }
    }
}
