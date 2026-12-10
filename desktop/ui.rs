// Native Commit / Diff / Git tool windows.
use crate::git::{self, Action, Advanced, Commit, PushPreview, ResetMode, Snapshot, Worktree};
#[path = "actions_ui.rs"]
mod actions_ui;
#[path = "diff_loader.rs"]
mod diff_loader;
#[path = "diff_ui.rs"]
mod diff_ui;
#[path = "file_history_ui.rs"]
mod file_history_ui;
#[path = "form_ui.rs"]
mod form_ui;
#[path = "highlight.rs"]
mod highlight;
#[path = "hosting_ui.rs"]
mod hosting_ui;
#[path = "push_ui.rs"]
mod push_ui;
#[path = "rebase_ui.rs"]
mod rebase_ui;
#[path = "smoke.rs"]
mod smoke;
#[path = "welcome_ui.rs"]
mod welcome_ui;
use crate::hosting::{Account, Api, HostingAction, Provider, Pull, PullDetail};
use crate::i18n::{Language, tf, tr};
use eframe::egui::{self, Color32, FontId, RichText};
use hosting_ui::HostingUi;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use syntect::{
    easy::HighlightLines,
    highlighting::{Color, StyleModifier, Theme, ThemeItem, ThemeSettings},
    parsing::SyntaxSet,
};

const BG: Color32 = Color32::from_rgb(30, 31, 34);
const PANEL: Color32 = Color32::from_rgb(43, 45, 48);
const MUTED: Color32 = Color32::from_rgb(157, 160, 168);
const ADDED: Color32 = Color32::from_rgb(41, 68, 54);
const REMOVED: Color32 = Color32::from_rgb(72, 74, 74);
const MODIFIED: Color32 = Color32::from_rgb(56, 85, 112);

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Preferences {
    #[serde(default)]
    language: Language,
    projects: Vec<PathBuf>,
    current: Option<PathBuf>,
    drafts: BTreeMap<PathBuf, String>,
    #[serde(default)]
    accounts: BTreeMap<PathBuf, Account>,
    #[serde(default)]
    review_drafts: BTreeMap<String, Vec<crate::hosting::ReviewComment>>,
    #[serde(default)]
    review_submissions: BTreeSet<String>,
}
enum Job {
    FileView(PathBuf, String, Option<String>),
    Shelves(PathBuf),
    RebasePlan(PathBuf, String),
    CommitMessage(PathBuf),
    ForcePreview(PathBuf, String, String),
    Account(Account, String),
    Pulls(Account, usize, String),
    Pull(Account, u64),
    HostingWrite(Account, HostingAction),
    Setup(PathBuf, Option<String>),
    Compare(PathBuf, String, String),
    Inspect(PathBuf, String),
    Open(PathBuf),
    Pick,
    Refresh(PathBuf),
    History(PathBuf, String, usize, git::HistoryFilter),
    Files(PathBuf, String),
    Trees(PathBuf),
    Preview(PathBuf, String, String),
    Mutate(PathBuf, String, Action),
    Reveal(PathBuf, String),
}
enum Reply {
    FileHistory(String, Vec<git::FileRevision>),
    Annotation(String, Vec<git::Annotation>),
    Conflict(git::ConflictVersions),
    Shelves(Vec<(String, String, String)>),
    RebasePlan(git::rebase::RebasePlan),
    CommitMessage(String),
    ForcePreview(PushPreview, String),
    Account(Account),
    Pulls(Vec<Pull>),
    Pull(PullDetail),
    HostingWritten(Option<String>, bool, Option<String>),
    Text(String, String),
    State(Snapshot),
    Diff(String, String, bool, Option<String>),
    History(Vec<Commit>, bool),
    Files(String, Vec<String>),
    Trees(Vec<Worktree>),
    Preview(PushPreview),
    Changed(Snapshot, bool, Option<String>, Option<PushPreview>),
    Done,
}
struct Worker {
    send: mpsc::Sender<(Job, u64)>,
    receive: mpsc::Receiver<(u64, git::Result<Reply>)>,
}
impl Worker {
    fn new(context: egui::Context) -> Self {
        let (send, requests) = mpsc::channel();
        let (results, receive) = mpsc::channel();
        std::thread::spawn(move || {
            for (job, generation) in requests {
                let result = match job {
                    Job::FileView(root, kind, file) => (|| {
                        let file = match file {
                            Some(file) => file,
                            None => {
                                let Some(path) = rfd::FileDialog::new()
                                    .set_directory(&root)
                                    .set_title(tr(&kind))
                                    .pick_file()
                                else {
                                    return Ok(Reply::Done);
                                };
                                path.strip_prefix(&root)
                                    .map_err(|_| tr("请选择当前仓库中的文件。"))?
                                    .to_str()
                                    .ok_or(tr("文件路径编码无效。"))?
                                    .replace('\\', "/")
                            }
                        };
                        match kind.as_str() {
                            "File History" => git::file_history(&root, &file)
                                .map(|items| Reply::FileHistory(file, items)),
                            "Annotate" => git::annotate(&root, &file)
                                .map(|items| Reply::Annotation(file, items)),
                            "Resolve Conflicts" => {
                                git::conflict_versions(&root, &file).map(Reply::Conflict)
                            }
                            _ => Err(tr("未知文件视图。").into()),
                        }
                    })(),
                    Job::Shelves(root) => git::run(
                        &root,
                        &[
                            "for-each-ref",
                            "--sort=-refname",
                            "--format=%(refname)%09%(objectname)%09%(subject)",
                            "refs/git-workbench/shelves",
                        ],
                    )
                    .map(|text| {
                        Reply::Shelves(
                            text.lines()
                                .filter_map(|l| {
                                    let p: Vec<_> = l.splitn(3, '\t').collect();
                                    (p.len() == 3).then(|| (p[0].into(), p[1].into(), p[2].into()))
                                })
                                .collect(),
                        )
                    }),
                    Job::RebasePlan(root, base) => {
                        git::rebase::prepare(&root, &base).map(Reply::RebasePlan)
                    }
                    Job::CommitMessage(p) => {
                        git::run(&p, &["log", "-1", "--format=%B"]).map(Reply::CommitMessage)
                    }
                    Job::ForcePreview(p, remote, branch) => git::push_preview(&p, &remote, &branch)
                        .and_then(|preview| {
                            let target = format!("refs/heads/{}", preview.target);
                            let response = git::run(
                                &p,
                                &["ls-remote", "--refs", "--", &preview.url, &target],
                            )?;
                            let expected = response
                                .lines()
                                .find_map(|line| {
                                    line.split_once('\t')
                                        .filter(|(_, r)| *r == target)
                                        .map(|(h, _)| h.to_owned())
                                })
                                .unwrap_or_default();
                            Ok(Reply::ForcePreview(preview, expected))
                        }),
                    Job::Account(account, token) => {
                        Api::authenticate(account, token).map(Reply::Account)
                    }
                    Job::Pulls(account, page, filter) => Api::new(account)
                        .and_then(|api| api.list(page, &filter))
                        .map(Reply::Pulls),
                    Job::Pull(account, number) => Api::new(account)
                        .and_then(|api| api.detail(number))
                        .map(Reply::Pull),
                    Job::HostingWrite(account, action) => {
                        let key = match &action {
                            HostingAction::ReviewBatch { pull, .. } => {
                                Some(crate::hosting::review_draft_key(&account, pull))
                            }
                            _ => None,
                        };
                        let clear_comment = matches!(
                            action,
                            HostingAction::Create { .. }
                                | HostingAction::Comment { .. }
                                | HostingAction::Inline { .. }
                                | HostingAction::Review { .. }
                                | HostingAction::ReviewBatch { .. }
                                | HostingAction::ThreadReply { .. }
                        );
                        Api::new(account)
                            .and_then(|api| api.write(&action))
                            .map(|outcome| {
                                Reply::HostingWritten(key, clear_comment, outcome.warning)
                            })
                    }
                    Job::Setup(p, url) => git::setup(&p, url.as_deref()).map(Reply::State),
                    Job::Compare(p, base, target) => {
                        git::compare(&p, &base, &target, None).map(|patch| {
                            Reply::Diff(
                                format!("{base} → {target}"),
                                patch,
                                false,
                                Some("comparison".into()),
                            )
                        })
                    }
                    Job::Inspect(p, kind) => {
                        let result = match kind.as_str() {
                            "Tags" => git::run(&p, &["tag", "-n"]),
                            "Remotes" => git::run(&p, &["remote", "-v"]),
                            "Reflog" => git::run(&p, &["reflog", "-100", "--date=iso"]),
                            _ => Err(tr("未知查看操作").into()),
                        };
                        result.map(|text| Reply::Text(kind, text))
                    }
                    Job::Pick => rfd::FileDialog::new()
                        .set_title(tr("打开 Git 仓库 / Worktree"))
                        .pick_folder()
                        .map_or(Ok(Reply::Done), |p| git::open(&p).map(Reply::State)),
                    Job::Open(p) => git::open(&p).map(Reply::State),
                    Job::Refresh(p) => git::snapshot(&p).map(Reply::State),
                    Job::History(p, r, skip, filter) => {
                        git::history_filtered(&p, &r, skip, &filter)
                            .map(|h| Reply::History(h, skip > 0))
                    }
                    Job::Files(p, c) => git::commit_files(&p, &c).map(|f| Reply::Files(c, f)),
                    Job::Trees(p) => git::worktrees(&p).map(Reply::Trees),
                    Job::Preview(p, r, b) => git::push_preview(&p, &r, &b).map(Reply::Preview),
                    Job::Mutate(p, v, a) => {
                        let result = git::mutate(&p, &v, &a);
                        let rejected = match &a {
                            Action::Push { preview, .. }
                                if result.as_ref().err().is_some_and(|error| {
                                    error.contains("non-fast-forward")
                                        || error.contains("fetch first")
                                }) =>
                            {
                                Some(preview.clone())
                            }
                            _ => None,
                        };
                        let committed = result.is_ok()
                            && matches!(
                                a,
                                Action::Commit(_) | Action::Advanced(Advanced::Amend(_))
                            );
                        git::snapshot(&p)
                            .map(|s| Reply::Changed(s, committed, result.err(), rejected))
                    }
                    Job::Reveal(p, f) => git::reveal(&p, &f).map(|_| Reply::Done),
                };
                if results.send((generation, result)).is_err() {
                    break;
                }
                context.request_repaint();
            }
        });
        Self { send, receive }
    }
}

#[derive(Default)]
struct Tree {
    directories: BTreeMap<String, Tree>,
    files: Vec<(String, char)>,
}
impl Tree {
    fn paths(&self) -> Vec<String> {
        self.files
            .iter()
            .map(|(path, _)| path.clone())
            .chain(self.directories.values().flat_map(Tree::paths))
            .collect()
    }
    fn insert(&mut self, relative: &str, full: &str, status: char) {
        if let Some((directory, rest)) = relative.split_once('/') {
            self.directories
                .entry(directory.into())
                .or_default()
                .insert(rest, full, status);
        } else {
            self.files.push((full.into(), status));
        }
    }
}
struct DiffRow {
    left: Option<(usize, String)>,
    right: Option<(usize, String)>,
    kind: char,
}
#[derive(Default)]
struct FileSelection {
    paths: BTreeSet<String>,
    anchor: Option<String>,
    visible: Vec<String>,
}
impl FileSelection {
    fn click(&mut self, path: &str, control: bool, shift: bool) {
        if shift {
            let start = self
                .anchor
                .as_ref()
                .and_then(|anchor| self.visible.iter().position(|file| file == anchor));
            let end = self.visible.iter().position(|file| file == path);
            if let Some((start, end)) = start.zip(end) {
                if !control {
                    self.paths.clear();
                }
                self.paths.extend(
                    self.visible[start.min(end)..=start.max(end)]
                        .iter()
                        .cloned(),
                );
                return;
            }
        }
        if !control {
            self.paths.clear();
        }
        if !self.paths.insert(path.into()) && control {
            self.paths.remove(path);
        }
        self.anchor = Some(path.into());
    }
}
fn diff_rows(patch: &str) -> Vec<DiffRow> {
    let mut rows = Vec::new();
    let mut old = 0;
    let mut new = 0;
    let mut deleted: Vec<(usize, String)> = Vec::new();
    let mut added: Vec<(usize, String)> = Vec::new();
    fn flush(
        rows: &mut Vec<DiffRow>,
        deleted: &mut Vec<(usize, String)>,
        added: &mut Vec<(usize, String)>,
    ) {
        let left: Vec<_> = deleted.iter().map(|(_, line)| line.as_str()).collect();
        let right: Vec<_> = added.iter().map(|(_, line)| line.as_str()).collect();
        for (left, right) in crate::inline_diff::align_lines(&left, &right) {
            rows.push(DiffRow {
                left: left.and_then(|index| deleted.get(index)).cloned(),
                right: right.and_then(|index| added.get(index)).cloned(),
                kind: if left.is_some() && right.is_some() {
                    'M'
                } else if left.is_some() {
                    '-'
                } else {
                    '+'
                },
            });
        }
        deleted.clear();
        added.clear();
    }
    for line in patch.lines() {
        if line.starts_with("diff --git ") {
            flush(&mut rows, &mut deleted, &mut added);
            old = 0;
            new = 0;
            rows.push(DiffRow {
                left: Some((0, line.trim_start_matches("diff --git ").into())),
                right: None,
                kind: 'F',
            });
        } else if old == 0 && new == 0 && (line.starts_with("--- ") || line.starts_with("+++ ")) {
            let path = &line[4..];
            if path != "/dev/null" {
                if let Some(row) = rows.last_mut().filter(|row| row.kind == 'F') {
                    // core.quotepath=false keeps ordinary Unicode and space paths
                    // readable. Quoted control-character paths remain display text.
                    let path = path
                        .strip_prefix("a/")
                        .or_else(|| path.strip_prefix("b/"))
                        .unwrap_or(path);
                    row.left = Some((0, path.into()));
                }
            }
        } else if line.starts_with("@@ ") {
            flush(&mut rows, &mut deleted, &mut added);
            let parts: Vec<_> = line.split_whitespace().collect();
            old = parts
                .get(1)
                .and_then(|s| s.trim_start_matches('-').split(',').next()?.parse().ok())
                .unwrap_or(0);
            new = parts
                .get(2)
                .and_then(|s| s.trim_start_matches('+').split(',').next()?.parse().ok())
                .unwrap_or(0);
            rows.push(DiffRow {
                left: Some((0, line.into())),
                right: None,
                kind: '@',
            });
        } else if let Some(text) = line.strip_prefix('-').filter(|_| old > 0) {
            deleted.push((old, text.into()));
            old += 1;
        } else if let Some(text) = line.strip_prefix('+').filter(|_| new > 0) {
            added.push((new, text.into()));
            new += 1;
        } else if let Some(text) = line.strip_prefix(' ').filter(|_| old > 0 || new > 0) {
            flush(&mut rows, &mut deleted, &mut added);
            rows.push(DiffRow {
                left: Some((old, text.into())),
                right: Some((new, text.into())),
                kind: ' ',
            });
            old += 1;
            new += 1;
        }
    }
    flush(&mut rows, &mut deleted, &mut added);
    if rows.iter().filter(|row| row.kind == 'F').count() == 1 {
        rows.retain(|row| row.kind != 'F');
    }
    rows
}

fn idea_theme() -> Theme {
    fn color(hex: u32) -> Color {
        Color {
            r: (hex >> 16) as u8,
            g: (hex >> 8) as u8,
            b: hex as u8,
            a: 255,
        }
    }
    let mut theme = Theme {
        settings: ThemeSettings {
            foreground: Some(color(0xbcbec4)),
            background: Some(color(0x1e1f22)),
            ..Default::default()
        },
        ..Default::default()
    };
    for (scope, rgb) in [
        ("comment", 0x7a7e85),
        ("keyword, storage", 0xcf8e6d),
        ("string", 0x6aab73),
        ("constant.numeric", 0x2aacb8),
        ("entity.name.function", 0x56a8f5),
        ("entity.name.type", 0xbcbec4),
        ("constant.language", 0xcf8e6d),
        ("variable.parameter", 0xbcbec4),
        ("meta.annotation", 0xbbb529),
    ] {
        if let Ok(scope) = scope.parse() {
            theme.scopes.push(ThemeItem {
                scope,
                style: StyleModifier {
                    foreground: Some(color(rgb)),
                    ..Default::default()
                },
            });
        }
    }
    theme
}

pub struct Workbench {
    diff_window: bool,
    push_rejected: Option<PushPreview>,
    push_after_update: bool,
    file_history: Option<(String, Vec<git::FileRevision>)>,
    annotation: Option<(String, Vec<git::Annotation>)>,
    conflict: Option<git::ConflictVersions>,
    conflict_choices: Vec<Option<git::conflict::Choice>>,
    conflict_chunk: usize,
    rebase_plan: Option<git::rebase::RebasePlan>,
    hosting: HostingUi,
    preferences: Preferences,
    save_preferences: bool,
    worker: Worker,
    diff_loader: diff_loader::Loader,
    followups: VecDeque<(Job, &'static str)>,
    window_focused: bool,
    window_checked: bool,
    startup_maximized: bool,
    last_refresh: Instant,
    state: Option<Snapshot>,
    busy: bool,
    message: String,
    error: String,
    commit_visible: bool,
    amend: bool,
    push_after_commit: bool,
    force_push: bool,
    force_expected: Option<String>,
    log_visible: bool,
    focused_diff: bool,
    log_tab: usize,
    focused_tool: Option<&'static str>,
    filter: String,
    trees: [Tree; 4],
    picked: [FileSelection; 4],
    selected: Option<(String, bool, Option<String>)>,
    patch: String,
    rows: Arc<Vec<DiffRow>>,
    diff_selected: BTreeSet<usize>,
    diff_loading: bool,
    diff_generation: u64,
    diff_requested: Instant,
    diff_cache: VecDeque<diff_loader::Cached>,
    highlighted: Arc<Vec<(egui::text::LayoutJob, egui::text::LayoutJob)>>,
    unified: bool,
    unified_indices: Vec<(usize, bool)>,
    difference: usize,
    diff_vertical: f32,
    diff_split: f32,
    log: Vec<Commit>,
    graph: Vec<crate::graph::Row>,
    log_ref: String,
    log_filter: git::HistoryFilter,
    log_commit: String,
    log_files: Vec<String>,
    worktrees: Vec<Worktree>,
    shelves: Vec<(String, String, String)>,
    dialog: Option<String>,
    information: Option<(String, String)>,
    form_option: usize,
    field: String,
    path_field: String,
    remote: String,
    target: String,
    upstream: bool,
    preview: Option<PushPreview>,
    confirmation: Option<(String, Action)>,
    started: Instant,
}

impl Workbench {
    fn modal_open(&self) -> bool {
        self.dialog.is_some()
            || self.confirmation.is_some()
            || self.hosting.accounts_open
            || self.hosting.create_open
            || self.hosting.confirmation.is_some()
    }

    pub fn new(cc: &eframe::CreationContext<'_>, startup_maximized: bool) -> Self {
        crate::appearance::prepare_renderer(cc);
        crate::appearance::install(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "JetBrains Mono".into(),
            Arc::new(egui::FontData::from_static(include_bytes!(
                "assets/fonts/JetBrainsMono-Regular.ttf"
            ))),
        );
        fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .insert(0, "JetBrains Mono".into());
        if let Ok(bytes) = std::fs::read("C:/Windows/Fonts/msyh.ttc") {
            fonts.font_data.insert(
                "Chinese".into(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .push("Chinese".into());
            }
        }
        cc.egui_ctx.set_fonts(fonts);
        let mut preferences: Preferences = cc
            .storage
            .and_then(|s| eframe::get_value(s, "projects"))
            .unwrap_or_default();
        if std::env::args().any(|a| a == "--smoke") {
            preferences = Preferences::default();
            preferences.language =
                if std::env::var("GITFROMIDEA_SMOKE_LANGUAGE").as_deref() == Ok("en") {
                    Language::English
                } else {
                    Language::Chinese
                };
        }
        crate::i18n::set_language(preferences.language);
        let initial = std::env::args()
            .skip(1)
            .find(|s| !s.starts_with('-'))
            .map(PathBuf::from)
            .or_else(|| preferences.current.clone());
        let mut app = Self {
            diff_window: false,
            push_rejected: None,
            push_after_update: false,
            file_history: None,
            annotation: None,
            conflict: None,
            conflict_choices: Vec::new(),
            conflict_chunk: 0,
            rebase_plan: None,
            hosting: HostingUi::default(),
            preferences,
            worker: Worker::new(cc.egui_ctx.clone()),
            diff_loader: diff_loader::Loader::new(cc.egui_ctx.clone()),
            followups: VecDeque::new(),
            save_preferences: false,
            window_focused: true,
            window_checked: false,
            startup_maximized,
            last_refresh: Instant::now(),
            state: None,
            busy: false,
            message: "就绪".into(),
            error: String::new(),
            commit_visible: true,
            amend: false,
            push_after_commit: false,
            force_push: false,
            force_expected: None,
            log_visible: true,
            focused_diff: false,
            log_tab: 0,
            focused_tool: None,
            filter: String::new(),
            trees: Default::default(),
            picked: Default::default(),
            selected: None,
            patch: String::new(),
            rows: Arc::default(),
            diff_selected: BTreeSet::new(),
            diff_loading: false,
            diff_generation: 0,
            diff_requested: Instant::now(),
            diff_cache: VecDeque::new(),
            highlighted: Arc::default(),
            unified: false,
            unified_indices: Vec::new(),
            difference: 0,
            diff_vertical: 0.0,
            diff_split: 0.5,
            log: Vec::new(),
            graph: Vec::new(),
            log_ref: "HEAD".into(),
            log_filter: git::HistoryFilter::default(),
            log_commit: String::new(),
            log_files: Vec::new(),
            worktrees: Vec::new(),
            shelves: Vec::new(),
            dialog: None,
            information: None,
            form_option: 0,
            field: String::new(),
            path_field: String::new(),
            remote: String::new(),
            target: String::new(),
            upstream: false,
            preview: None,
            confirmation: None,
            started: Instant::now(),
        };
        if let Some(path) = initial
            .filter(|_| std::env::var("GIT_WORKBENCH_SMOKE_VIEW").as_deref() != Ok("Welcome"))
        {
            app.submit(Job::Open(path), tr("正在打开仓库…"));
        }
        app
    }
    fn submit(&mut self, job: Job, message: &str) {
        if self.busy {
            return;
        }
        if matches!(&job, Job::Compare(..))
            || matches!(&job, Job::FileView(_, kind, _) if kind == "Resolve Conflicts")
        {
            self.diff_generation = self.diff_loader.cancel();
            self.diff_loading = false;
        }
        if self.worker.send.send((job, self.diff_generation)).is_ok() {
            self.busy = true;
            self.message = message.into();
            self.error.clear();
        }
    }
    fn root(&self) -> Option<PathBuf> {
        self.state.as_ref().map(|s| s.root.clone())
    }
    fn mutate(&mut self, action: Action) {
        if let Some(s) = &self.state {
            self.submit(
                Job::Mutate(s.root.clone(), s.version.clone(), action),
                tr("正在执行 Git 操作…"),
            );
        }
    }
    fn refresh(&mut self) {
        if let Some(root) = self.root() {
            self.submit(Job::Refresh(root), tr("正在刷新…"));
        }
    }
    fn set_state(&mut self, state: Snapshot) {
        let changed_project = self.root().as_ref() != Some(&state.root);
        let changed_history = self.state.as_ref().is_none_or(|previous| {
            previous.head != state.head || previous.references_version != state.references_version
        });
        let changed = self
            .state
            .as_ref()
            .is_none_or(|previous| previous.version != state.version);
        self.last_refresh = Instant::now();
        if !changed_project && !changed {
            return;
        }
        if !self.preferences.projects.contains(&state.root) {
            self.preferences.projects.push(state.root.clone());
        }
        self.preferences.current = Some(state.root.clone());
        self.trees = Default::default();
        for file in &state.changes {
            if file.conflict() {
                self.trees[3].insert(&file.path, &file.path, 'U');
                continue;
            }
            if file.staged() {
                self.trees[0].insert(&file.path, &file.path, file.index);
            }
            if file.work == '?' {
                self.trees[2].insert(&file.path, &file.path, '?');
            } else if file.unstaged() {
                self.trees[1].insert(&file.path, &file.path, file.work);
            }
        }
        for (group, paths) in self.picked.iter_mut().enumerate() {
            let current: BTreeSet<_> = self.trees[group].paths().into_iter().collect();
            paths.paths.retain(|path| current.contains(path));
        }
        self.state = Some(state);
        self.followups.clear();
        if changed_project {
            self.diff_cache.clear();
            self.diff_generation = self.diff_loader.cancel();
            self.diff_loading = false;
            self.file_history = None;
            self.annotation = None;
            self.conflict = None;
            self.picked = Default::default();
            self.selected = None;
            self.rows = Arc::default();
            self.highlighted = Arc::default();
            self.unified_indices.clear();
            self.patch.clear();
            self.log_commit.clear();
            self.log_files.clear();
            self.worktrees.clear();
            self.shelves.clear();
            self.log.clear();
            self.graph.clear();
            self.log_filter = git::HistoryFilter::default();
            self.filter.clear();
            self.amend = false;
            self.dialog = None;
            self.confirmation = None;
            self.preview = None;
            self.rebase_plan = None;
            self.hosting = HostingUi::default();
            self.hosting.account = self
                .preferences
                .accounts
                .get(&self.state.as_ref().unwrap().root)
                .cloned()
                .unwrap_or_default();
            self.log_ref = "HEAD".into();
            self.focused_diff = false;
        }
        if let Some((file, staged, None)) = self.selected.clone() {
            let change = self
                .state
                .as_ref()
                .unwrap()
                .changes
                .iter()
                .find(|change| change.path == file);
            if let Some(change) = change {
                let staged = if staged {
                    change.staged()
                } else {
                    !change.unstaged()
                };
                self.select(file, staged, None);
            } else {
                self.diff_generation = self.diff_loader.cancel();
                self.diff_loading = false;
                self.selected = None;
                self.rows = Arc::default();
                self.highlighted = Arc::default();
                self.unified_indices.clear();
                self.patch.clear();
            }
        }
        let state = self.state.as_ref().unwrap();
        if (changed_project || changed_history) && !state.head.is_empty() {
            self.followups.push_back((
                Job::History(
                    state.root.clone(),
                    self.log_ref.clone(),
                    0,
                    self.log_filter.clone(),
                ),
                tr("正在读取日志…"),
            ));
        }
        if !self.worktrees.is_empty() {
            self.followups
                .push_back((Job::Trees(state.root.clone()), tr("正在更新 Worktrees…")));
        }
        if !self.shelves.is_empty() {
            self.followups
                .push_back((Job::Shelves(state.root.clone()), tr("正在更新 Shelf…")));
        }
    }
    fn select(&mut self, file: String, staged: bool, commit: Option<String>) {
        if commit.is_none()
            && self
                .state
                .as_ref()
                .is_some_and(|s| s.changes.iter().any(|c| c.path == file && c.conflict()))
        {
            if self.busy {
                return;
            }
            self.diff_generation = self.diff_loader.cancel();
            self.diff_loading = false;
            if let Some(root) = self.root() {
                self.submit(
                    Job::FileView(root, "Resolve Conflicts".into(), Some(file)),
                    tr("正在读取冲突的三个版本…"),
                );
            }
            return;
        }
        if let Some(root) = self.root() {
            let source = diff_loader::Source::File(root, file.clone(), staged, commit.clone());
            self.begin_diff(file, staged, commit, source);
        }
    }
    fn begin_diff(
        &mut self,
        file: String,
        staged: bool,
        commit: Option<String>,
        source: diff_loader::Source,
    ) {
        // Keep only a few recently viewed diffs. Cached text is read-only until
        // Git revalidates it; external edits and index changes are never trusted.
        if !self.diff_loading && !self.rows.is_empty() {
            if let (Some(root), Some(selection)) = (self.root(), self.selected.clone()) {
                let bytes = self.patch.len()
                    + self.rows.len() * std::mem::size_of::<DiffRow>()
                    + self
                        .rows
                        .iter()
                        .map(|row| {
                            row.left.as_ref().map_or(0, |(_, text)| text.len())
                                + row.right.as_ref().map_or(0, |(_, text)| text.len())
                        })
                        .sum::<usize>()
                    + self
                        .highlighted
                        .iter()
                        .flat_map(|(left, right)| [left, right])
                        .map(|job| {
                            std::mem::size_of::<egui::text::LayoutJob>()
                                + job.text.len()
                                + job.sections.len()
                                    * std::mem::size_of::<egui::text::LayoutSection>()
                        })
                        .sum::<usize>();
                self.diff_cache
                    .retain(|entry| entry.root != root || entry.selection != selection);
                if bytes <= 8 * 1024 * 1024 {
                    while self.diff_cache.len() >= 3
                        || self
                            .diff_cache
                            .iter()
                            .map(|entry| entry.bytes)
                            .sum::<usize>()
                            + bytes
                            > 8 * 1024 * 1024
                    {
                        self.diff_cache.pop_front();
                    }
                    self.diff_cache.push_back(diff_loader::Cached {
                        root,
                        selection,
                        patch: self.patch.clone(),
                        rows: self.rows.clone(),
                        highlighted: self.highlighted.clone(),
                        bytes,
                    });
                }
            }
        }
        let same_file = self.selected.as_ref().is_some_and(|selected| {
            selected.0 == file && selected.1 == staged && selected.2 == commit
        });
        self.diff_selected.clear();
        self.conflict = None;
        self.selected = Some((file, staged, commit));
        self.rows = Arc::default();
        self.highlighted = Arc::default();
        self.unified_indices.clear();
        self.patch.clear();
        if let Some(index) = self.diff_cache.iter().position(|entry| {
            Some(&entry.root) == self.state.as_ref().map(|state| &state.root)
                && Some(&entry.selection) == self.selected.as_ref()
        }) {
            let cached = &self.diff_cache[index];
            self.patch = cached.patch.clone();
            self.rows = cached.rows.clone();
            self.highlighted = cached.highlighted.clone();
            self.update_unified_indices();
        }
        self.diff_requested = Instant::now();
        self.diff_loading = true;
        self.diff_generation = self.diff_loader.request(source);
        if !same_file {
            self.difference = 0;
            self.diff_vertical = 0.0;
        }
    }
    fn display_diff(&mut self, file: String, patch: String, staged: bool, commit: Option<String>) {
        let source = diff_loader::Source::Patch(file.clone(), patch);
        self.begin_diff(file, staged, commit, source);
    }
    fn update_unified_indices(&mut self) {
        self.unified_indices = self
            .rows
            .iter()
            .enumerate()
            .flat_map(|(index, row)| {
                if row.kind == 'M' {
                    vec![(index, true), (index, false)]
                } else {
                    vec![(index, matches!(row.kind, '-' | '@' | 'F'))]
                }
            })
            .collect();
    }
    fn receive_diff(&mut self) {
        while let Ok((generation, reply)) = self.diff_loader.receive.try_recv() {
            if generation != self.diff_generation {
                continue;
            }
            match reply {
                Ok(diff_loader::Loaded::Text(patch, rows)) => {
                    self.diff_loading = false;
                    if self.patch != patch {
                        self.highlighted = Arc::default();
                    }
                    self.patch = patch;
                    self.rows = rows;
                    self.update_unified_indices();
                }
                Ok(diff_loader::Loaded::Highlighted(lines)) => self.highlighted = lines,
                Err(error) => {
                    self.diff_loading = false;
                    self.rows = Arc::default();
                    self.highlighted = Arc::default();
                    self.unified_indices.clear();
                    self.patch = error.clone();
                    self.error = error;
                }
            }
        }
    }
    fn receive(&mut self) {
        while let Ok((generation, reply)) = self.worker.receive.try_recv() {
            self.busy = false;
            self.message = "就绪".into();
            match reply {
                Ok(Reply::FileHistory(file, items)) => self.file_history = Some((file, items)),
                Ok(Reply::Annotation(file, items)) => self.annotation = Some((file, items)),
                Ok(Reply::Conflict(versions)) => {
                    if generation != self.diff_generation {
                        continue;
                    }
                    self.conflict_choices = versions
                        .parts
                        .iter()
                        .filter(|part| matches!(part, git::conflict::Part::Conflict { .. }))
                        .map(|_| None)
                        .collect();
                    self.conflict_chunk = 0;
                    self.selected = Some((versions.file.clone(), false, None));
                    self.conflict = Some(versions);
                }
                Ok(Reply::Shelves(shelves)) => self.shelves = shelves,
                Ok(Reply::RebasePlan(plan)) => {
                    self.rebase_plan = Some(plan);
                    self.dialog = Some("Interactive Rebase".into());
                }
                Ok(Reply::CommitMessage(message)) => {
                    if let Some(root) = self.root() {
                        self.preferences.drafts.insert(root, message.trim().into());
                    }
                }
                Ok(Reply::ForcePreview(preview, expected)) => {
                    self.preview = Some(preview);
                    self.force_expected = Some(expected);
                }
                Ok(Reply::Account(account)) => {
                    self.hosting.account_message =
                        tf("已验证账号：{0}", &[("0", format!("{}", account.username))]);
                    self.hosting.account = account.clone();
                    if let Some(root) = self.root() {
                        self.preferences.accounts.insert(root, account);
                    }
                }
                Ok(Reply::Pulls(pulls)) => self.hosting.pulls = pulls,
                Ok(Reply::Pull(detail)) => {
                    self.hosting.detail = Some(detail);
                    self.hosting.file = None;
                }
                Ok(Reply::HostingWritten(key, clear_comment, warning)) => {
                    if clear_comment {
                        self.hosting.comment.clear();
                    }
                    if let Some(key) = key {
                        self.preferences.review_drafts.remove(&key);
                        self.preferences.review_submissions.remove(&key);
                        self.save_preferences = true;
                    }
                    if let Some(detail) = &self.hosting.detail {
                        self.submit(
                            Job::Pull(self.hosting.account.clone(), detail.pull.number),
                            tr("正在刷新评审…"),
                        );
                    } else {
                        self.load_pulls();
                    }
                    if let Some(warning) = warning {
                        self.error = warning;
                    }
                }
                Ok(Reply::State(state)) => self.set_state(state),
                Ok(Reply::Changed(state, committed, error, rejected)) => {
                    self.conflict = None;
                    if committed {
                        self.preferences.drafts.remove(&state.root);
                    }
                    self.dialog = None;
                    self.preview = None;
                    self.set_state(state);
                    if self.push_after_update && error.is_none() {
                        self.request_push();
                    }
                    self.push_after_update = false;
                    if let Some(preview) = rejected {
                        self.push_rejected = Some(preview);
                        self.dialog = Some("Push Rejected".into());
                    }
                    if committed {
                        self.amend = false;
                        if self.push_after_commit {
                            self.request_push();
                        }
                    }
                    self.push_after_commit = false;
                    if let Some(error) = error {
                        self.error = error;
                    }
                }
                Ok(Reply::Diff(file, patch, staged, commit)) => {
                    if generation != self.diff_generation {
                        continue;
                    }
                    self.display_diff(file, patch, staged, commit);
                }
                Ok(Reply::History(items, append)) => {
                    if append {
                        self.log.extend(items);
                    } else {
                        self.log = items;
                    }
                    self.graph = crate::graph::layout(&self.log);
                }
                Ok(Reply::Files(commit, files)) => {
                    self.log_commit = commit;
                    self.log_files = files;
                }
                Ok(Reply::Trees(items)) => self.worktrees = items,
                Ok(Reply::Preview(preview)) => self.preview = Some(preview),
                Ok(Reply::Text(title, text)) => self.information = Some((title, text)),
                Ok(Reply::Done) => {}
                Err(error) => {
                    self.error = error;
                    self.message = "操作未完成，请刷新检查".into();
                }
            }
        }
    }
    fn request_push(&mut self) {
        if let Some(s) = &self.state {
            self.remote = s.remotes.first().cloned().unwrap_or_default();
            self.target = s.branch.clone();
            self.upstream = s.upstream.is_empty();
            if let Some((remote, branch)) = s.upstream.split_once('/') {
                self.remote = remote.into();
                self.target = branch.into();
            }
            self.preview = None;
            self.force_push = false;
            self.force_expected = None;
            self.log_files.clear();
            self.log_commit.clear();
            self.dialog = Some("Push Commits".into());
            if !self.remote.is_empty() && !self.target.is_empty() {
                if let Some(root) = self.root() {
                    self.submit(
                        Job::Preview(root, self.remote.clone(), self.target.clone()),
                        tr("正在读取待推送提交…"),
                    );
                }
            }
        }
    }
    fn toolbar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("toolbar")
            .exact_height(48.0)
            .show(ctx, |ui| {
                crate::appearance::toolbar(ui);
                ui.horizontal_centered(|ui| {
                    ui.add_enabled_ui(!self.busy && !self.modal_open(), |ui| {
                        self.git_menu(ui);
                        ui.allocate_ui_with_layout(
                            egui::vec2(220.0, 28.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_max_width(220.0);
                                egui::ComboBox::from_id_salt("project")
                                    .width(200.0)
                                    .wrap_mode(egui::TextWrapMode::Truncate)
                                    .selected_text(
                                        self.root()
                                            .and_then(|p| {
                                                p.file_name()
                                                    .map(|s| s.to_string_lossy().into_owned())
                                            })
                                            .unwrap_or(tr("打开项目").into()),
                                    )
                                    .show_ui(ui, |ui| {
                                        for path in self.preferences.projects.clone() {
                                            if ui
                                                .selectable_label(
                                                    self.root().as_ref() == Some(&path),
                                                    path.to_string_lossy(),
                                                )
                                                .clicked()
                                            {
                                                self.submit(Job::Open(path), tr("正在切换项目…"));
                                            }
                                        }
                                    });
                            },
                        );
                        if ui
                            .button(tr("打开…"))
                            .on_hover_text(tr("Ctrl+O · 打开仓库或 Worktree"))
                            .clicked()
                        {
                            self.submit(Job::Pick, tr("请选择仓库目录"));
                        }
                        if let Some(state) = &self.state {
                            let current = state.branch.clone();
                            let branches = state.local_branches.clone();
                            ui.menu_button(
                                RichText::new(&current).color(Color32::from_rgb(223, 225, 229)),
                                |ui| {
                                    ui.set_min_width(260.0);
                                    ui.strong(tr("Local Branches"));
                                    egui::ScrollArea::vertical()
                                        .max_height(320.0)
                                        .show(ui, |ui| {
                                            for branch in branches {
                                                if ui
                                                    .selectable_label(branch == current, &branch)
                                                    .clicked()
                                                {
                                                    if branch != current {
                                                        self.confirmation = Some((
                                                            tf(
                                                                "切换到分支 {branch}？",
                                                                &[(
                                                                    "branch",
                                                                    format!("{}", branch),
                                                                )],
                                                            ),
                                                            Action::Branch {
                                                                name: branch,
                                                                create: false,
                                                            },
                                                        ));
                                                    }
                                                    ui.close();
                                                }
                                            }
                                        });
                                    ui.separator();
                                    if ui.button(tr("New Branch…")).clicked() {
                                        self.field.clear();
                                        self.dialog = Some("New Branch".into());
                                        ui.close();
                                    }
                                },
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .button(tr("↑ Push"))
                                .on_hover_text("Ctrl+Shift+K")
                                .clicked()
                            {
                                self.request_push();
                            }
                            if ui.button(tr("↓ Pull")).clicked() {
                                self.confirmation =
                                    Some((tr("从上游拉取并快进当前分支？").into(), Action::Pull));
                            }
                            if ui.button(tr("↻ Fetch")).clicked() {
                                if let Some(s) = &self.state {
                                    self.remote = s.remotes.first().cloned().unwrap_or_default();
                                    self.dialog = Some("Fetch".into());
                                }
                            }
                            if ui.button(tr("刷新")).on_hover_text("F5").clicked() {
                                self.refresh();
                            }
                        });
                    });
                });
            });
    }
    fn tree(
        ui: &mut egui::Ui,
        tree: &Tree,
        prefix: &str,
        selected: Option<&str>,
        staged: bool,
        actions_enabled: bool,
        picked: &mut FileSelection,
        visible: &mut Vec<String>,
        request: &mut Option<TreeAction>,
    ) {
        for (name, children) in &tree.directories {
            let path = format!("{prefix}{name}/");
            let (_, header, _) = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                ui.make_persistent_id(&path),
                true,
            )
            .show_header(ui, |ui| {
                ui.add(
                    egui::Image::new(egui::include_image!("assets/jetbrains/folder_dark.svg"))
                        .fit_to_exact_size(egui::vec2(16.0, 16.0)),
                );
                ui.label(name);
            })
            .body(|ui| {
                Self::tree(
                    ui,
                    children,
                    &path,
                    selected,
                    staged,
                    actions_enabled,
                    picked,
                    visible,
                    request,
                )
            });
            header.response.context_menu(|ui| {
                if !actions_enabled {
                    ui.disable();
                }
                if ui
                    .button(if staged {
                        tr("Unstage Directory")
                    } else {
                        tr("Stage Directory")
                    })
                    .clicked()
                {
                    *request = Some(TreeAction::Stage(children.paths()));
                    ui.close();
                }
                if ui.button(tr("在文件资源管理器中显示")).clicked() {
                    *request = Some(TreeAction::Reveal(path.clone()));
                    ui.close();
                }
            });
        }
        for (path, status) in &tree.files {
            visible.push(path.clone());
            let name = path.rsplit('/').next().unwrap_or(path);
            let color = match status {
                '?' => Color32::from_rgb(232, 143, 137),
                'A' => Color32::from_rgb(115, 189, 121),
                'D' => Color32::from_rgb(111, 115, 122),
                'U' => Color32::from_rgb(222, 106, 102),
                _ => Color32::from_rgb(112, 174, 255),
            };
            let row =
                egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), 26.0));
            let selected = picked.paths.contains(path) || selected == Some(path);
            if selected || ui.rect_contains_pointer(row) {
                ui.painter().rect_filled(
                    row,
                    0.0,
                    if selected {
                        Color32::from_rgb(46, 67, 110)
                    } else {
                        Color32::from_rgb(57, 59, 64)
                    },
                );
            }
            ui.horizontal(|ui| {
                ui.set_min_height(26.0);
                let hit =
                    egui::Rect::from_min_max(row.min, egui::pos2(row.right() - 32.0, row.bottom()));
                let response = ui
                    .interact(
                        hit,
                        ui.make_persistent_id(("file-row", path)),
                        egui::Sense::click(),
                    )
                    .on_hover_text(format!("{status}  {path}"));
                file_icon(ui, path);
                ui.allocate_ui_with_layout(
                    egui::vec2((ui.available_width() - 36.0).max(20.0), 26.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.add(egui::Label::new(RichText::new(name).color(color)).truncate());
                    },
                );
                if response.clicked() {
                    let modifiers = ui.input(|i| i.modifiers);
                    picked.click(path, modifiers.ctrl, modifiers.shift);
                    *request = Some(TreeAction::Select(path.clone()));
                }
                if response.double_clicked() {
                    *request = Some(TreeAction::Focus(path.clone()));
                }
                response.context_menu(|ui| {
                    if ui.button(tr("Show Diff    Ctrl+D")).clicked() {
                        *request = Some(TreeAction::Focus(path.clone()));
                        ui.close();
                    }
                    if !actions_enabled {
                        ui.disable();
                    }
                    if ui
                        .button(if *status == 'U' {
                            tr("Mark Resolved…")
                        } else if staged {
                            tr("Unstage · 取消暂存")
                        } else {
                            tr("Stage · 暂存")
                        })
                        .clicked()
                    {
                        *request = Some(TreeAction::Stage(if picked.paths.contains(path) {
                            picked.paths.iter().cloned().collect()
                        } else {
                            vec![path.clone()]
                        }));
                        ui.close();
                    }
                    if ui.button(tr("在文件资源管理器中显示")).clicked() {
                        *request = Some(TreeAction::Reveal(path.clone()));
                        ui.close();
                    }
                    if *status == '?' && ui.button(tr("Add without Content")).clicked() {
                        *request = Some(TreeAction::Advanced(Advanced::IntentToAdd(path.clone())));
                        ui.close();
                    }
                    if ui.button(tr("Stash Selected Files…")).clicked() {
                        *request = Some(TreeAction::Advanced(Advanced::StashFiles(
                            if picked.paths.contains(path) {
                                picked.paths.iter().cloned().collect()
                            } else {
                                vec![path.clone()]
                            },
                        )));
                        ui.close();
                    }
                    if ui.button(tr("Show History")).clicked() {
                        *request = Some(TreeAction::Inspect(path.clone(), "File History".into()));
                        ui.close();
                    }
                    if ui.button(tr("Annotate / Blame")).clicked() {
                        *request = Some(TreeAction::Inspect(path.clone(), "Annotate".into()));
                        ui.close();
                    }
                    if ui.button(tr("Rollback…")).clicked() {
                        *request = Some(TreeAction::Restore(path.clone()));
                        ui.close();
                    }
                    if *status == 'U' {
                        if ui.button(tr("Resolve: Accept Ours…")).clicked() {
                            *request = Some(TreeAction::Resolve(path.clone(), "ours".into()));
                            ui.close();
                        }
                        if ui.button(tr("Resolve: Accept Theirs…")).clicked() {
                            *request = Some(TreeAction::Resolve(path.clone(), "theirs".into()));
                            ui.close();
                        }
                    }
                });
                if ui
                    .add_enabled(
                        actions_enabled,
                        egui::Button::new(if *status == 'U' {
                            "↔"
                        } else if staged {
                            "−"
                        } else {
                            "+"
                        })
                        .small()
                        .frame(false),
                    )
                    .on_hover_text(if *status == 'U' {
                        tr("解决冲突")
                    } else if staged {
                        tr("取消暂存")
                    } else {
                        tr("暂存")
                    })
                    .clicked()
                {
                    *request = Some(if *status == 'U' {
                        TreeAction::Inspect(path.clone(), "Resolve Conflicts".into())
                    } else {
                        TreeAction::Stage(vec![path.clone()])
                    });
                }
            });
        }
    }
    fn commit_panel(&mut self, ctx: &egui::Context) {
        let panel = egui::SidePanel::left("commit")
            .default_width(340.0)
            .width_range(300.0..=600.0)
            .frame(egui::Frame::new().fill(PANEL).inner_margin(0))
            .resizable(true)
            .show(ctx, |ui| {
                if self.modal_open() { ui.disable(); }
                ui.horizontal(|ui| {
                    crate::appearance::toolbar(ui);
                    ui.set_height(41.0);
                    ui.add_space(12.0);
                    ui.strong(tr("Commit"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_sized([28.0, 28.0], egui::Button::new("−"))
                            .on_hover_text(tr("Hide Tool Window")).clicked() {
                            self.commit_visible = false;
                        }
                    });
                });
                ui.separator();
                egui::TopBottomPanel::bottom("commit-message-panel")
                    .default_height(196.0)
                    .height_range(152.0..=350.0)
                    .resizable(true)
                    .frame(egui::Frame::new().fill(PANEL).inner_margin(0))
                    .show_inside(ui, |ui| self.commit_message(ui));
                egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.filter)
                        .hint_text(tr("筛选文件…"))
                        .margin(egui::vec2(7.0, 6.0))
                        .desired_width(f32::INFINITY),
                );
                ui.horizontal(|ui| {
                    crate::appearance::toolbar(ui);
                    if ui.add_enabled(!self.busy, egui::Button::new(tr("暂存全部"))).clicked() { self.mutate(Action::Stage { files:self.trees[1].paths().into_iter().chain(self.trees[2].paths()).collect(),unstage:false }); }
                    if ui.add_enabled(!self.busy, egui::Button::new(tr("取消全部暂存"))).clicked() { self.mutate(Action::Stage { files:self.trees[0].paths(),unstage:true }); }
                });
                let mut request = None;
                let mut selected_group = false;
                egui::ScrollArea::vertical()
                    .id_salt("changes")
                    .max_height(ui.available_height().max(40.0))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.spacing_mut().interact_size.y = 24.0;
                        ui.spacing_mut().button_padding = egui::vec2(4.0, 2.0);
                        ui.scope(|ui| {
                            for (group, label) in [(3, "Merge Conflicts"), (0, "Staged"), (1, "Unstaged"), (2, "Unversioned Files")]
                            {
                                let count = self.state.as_ref().map_or(0, |s| {
                                    s.changes
                                        .iter()
                                        .filter(|c| {
                                            if group == 3 {
                                                c.conflict()
                                            } else if group == 0 {
                                                c.staged()
                                            } else if group == 2 {
                                                c.index == '?'
                                            } else {
                                                c.unstaged() && c.index != '?'
                                            }
                                        })
                                        .count()
                                });
                                if group == 3 && count == 0 { continue; }
                                egui::CollapsingHeader::new(format!("{}  {count}", tr(label)))
                                    .id_salt(group)
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        let mut visible = Vec::new();
                                        if self.filter.is_empty() {
                                            Self::tree(
                                                ui,
                                                &self.trees[group],
                                                "",
                                                self.selected
                                                    .as_ref()
                                                    .filter(|(_, s, c)| {
                                                        *s == (group == 0) && c.is_none()
                                                    })
                                                    .map(|(f, _, _)| f.as_str()),
                                                group == 0,
                                                !self.busy,
                                                &mut self.picked[group],
                                                &mut visible,
                                                &mut request,
                                            );
                                        } else if let Some(state) = &self.state {
                                            let mut filtered = Tree::default();
                                            for file in &state.changes {
                                                if file
                                                    .path
                                                    .to_lowercase()
                                                    .contains(&self.filter.to_lowercase())
                                                    && (if group == 3 {
                                                        file.conflict()
                                                    } else if group == 0 {
                                                        file.staged()
                                                    } else if group == 2 {
                                                        file.index == '?'
                                                    } else {
                                                        file.unstaged() && file.index != '?'
                                                    })
                                                {
                                                    filtered.insert(
                                                        &file.path,
                                                        &file.path,
                                                        if group == 3 { 'U' } else if group == 0 {
                                                            file.index
                                                        } else {
                                                            file.work
                                                        },
                                                    );
                                                }
                                            }
                                            Self::tree(
                                                ui,
                                                &filtered,
                                                "",
                                                None,
                                                group == 0,
                                                !self.busy,
                                                &mut self.picked[group],
                                                &mut visible,
                                                &mut request,
                                            );
                                        }
                                        self.picked[group].visible = visible;
                                    });
                                if request.is_some() {
                                    selected_group = group == 0;
                                    break;
                                }
                            }
                        });
                    });
                if let Some(request) = request {
                    match request {
                        TreeAction::Advanced(action) => self.confirmation = Some((tr("对选中文件执行该 Git 操作？").into(), Action::Advanced(action))),
                        TreeAction::Inspect(file,kind) => if let Some(root) = self.root() { self.submit(Job::FileView(root,kind,Some(file)),tr("正在读取文件历史…")); },
                        TreeAction::Restore(file) => self.confirmation = Some((tf("丢弃 {file} 的未暂存修改，恢复为暂存区版本？", &[("file", format!("{}", file))]),Action::Advanced(Advanced::Restore(file)))),
                        TreeAction::Resolve(file,side) => self.confirmation = Some((tf("使用 {side} 整个版本覆盖冲突文件 {file} 并标记已解决？变基时 ours 是目标分支，theirs 是正在重放的提交。", &[("side", format!("{}", side)), ("file", format!("{}", file))]),Action::Advanced(Advanced::Resolve { file,side }))),
                        TreeAction::Select(file) => self.select(file, selected_group, None),
                        TreeAction::Focus(file) => {
                            self.focused_diff = true;
                            self.select(file, selected_group, None);
                        }
                        TreeAction::Stage(files) => {
                            let resolving = self.state.as_ref().is_some_and(|state| state.changes.iter().any(|change| change.conflict() && files.contains(&change.path)));
                            let action = Action::Stage { files, unstage: selected_group };
                            if resolving { self.confirmation = Some((tr("已在外部完成冲突处理，将选中文件暂存并标记已解决？").into(), action)); }
                            else { self.mutate(action); }
                        },
                        TreeAction::Reveal(file) => {
                            if let Some(root) = self.root() {
                                self.submit(Job::Reveal(root, file), tr("正在定位文件…"));
                            }
                        }
                    }
                }
                });
            });
        if ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| panel.response.rect.contains(p))
        }) {
            self.focused_tool = Some("commit");
        }
    }
    fn commit_message(&mut self, ui: &mut egui::Ui) {
        let Some(root) = self.root() else { return };
        let message = self
            .preferences
            .drafts
            .get(&root)
            .cloned()
            .unwrap_or_default();
        let state = self.state.as_ref().unwrap();
        let staged = state.changes.iter().any(git::Change::staged);
        let operation = state.operation;
        let conflicts = state.changes.iter().any(git::Change::conflict);
        egui::TopBottomPanel::bottom("commit-actions")
            .exact_height(48.0)
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(8, 8)),
            )
            .show_inside(ui, |ui| {
                ui.add_enabled_ui(!self.busy && !conflicts, |ui| {
                    if operation {
                        if ui.button(tr("Continue Operation…")).clicked() {
                            self.confirmation = Some((
                                tr("所有冲突已经解决，继续当前 Git 操作？").into(),
                                Action::Advanced(Advanced::Continue),
                            ));
                        }
                        return;
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                (staged || self.amend) && !message.trim().is_empty(),
                                egui::Button::new(if self.amend {
                                    tr("Amend Commit")
                                } else {
                                    tr("Commit")
                                })
                                .min_size(egui::vec2(90.0, 30.0))
                                .fill(Color32::from_rgb(53, 116, 240)),
                            )
                            .clicked()
                        {
                            self.commit_changes(message.clone(), false);
                        }
                        if ui
                            .add_enabled(
                                (staged || self.amend) && !message.trim().is_empty(),
                                egui::Button::new(tr("Commit and Push…"))
                                    .min_size(egui::vec2(150.0, 30.0)),
                            )
                            .clicked()
                        {
                            self.commit_changes(message.clone(), true);
                        }
                    });
                });
            });
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.add_enabled_ui(!self.busy && !operation && !conflicts, |ui| {
                    if ui.checkbox(&mut self.amend, tr("Amend")).changed() && self.amend {
                        self.submit(
                            Job::CommitMessage(root.clone()),
                            tr("正在读取上次提交说明…"),
                        );
                    }
                });
            });
        let rect = ui.available_rect_before_wrap();
        ui.painter().rect_filled(rect, 0.0, BG);
        ui.painter().hline(
            rect.x_range(),
            rect.top(),
            egui::Stroke::new(1.0, Color32::from_rgb(57, 59, 64)),
        );
        let draft = self.preferences.drafts.entry(root).or_default();
        ui.add_sized(
            rect.size(),
            egui::TextEdit::multiline(draft)
                .id_salt("commit-message")
                .font(egui::TextStyle::Monospace)
                .frame(false)
                .margin(egui::vec2(10.0, 8.0))
                .hint_text(RichText::new(tr("提交说明…")).color(MUTED)),
        );
    }
    fn commit_changes(&mut self, message: String, push: bool) {
        if self.busy
            || self.modal_open()
            || self.dialog.is_some()
            || self.confirmation.is_some()
            || message.trim().is_empty()
            || !self.state.as_ref().is_some_and(|state| {
                !state.operation
                    && !state.changes.iter().any(git::Change::conflict)
                    && (self.amend || state.changes.iter().any(git::Change::staged))
            })
        {
            return;
        }
        self.push_after_commit = push;
        let action = if self.amend {
            Action::Advanced(Advanced::Amend(message))
        } else {
            Action::Commit(message)
        };
        if self.amend {
            self.confirmation = Some((
                tr("Amend 将改写上一次提交，提交哈希会变化。已推送提交需要重新审阅后才能推送。")
                    .into(),
                action,
            ));
        } else {
            self.mutate(action);
        }
    }
    fn log_panel(&mut self, ctx: &egui::Context) {
        let panel = egui::TopBottomPanel::bottom("git")
            .default_height(230.0)
            .height_range(150.0..=600.0)
            .resizable(true)
            .frame(egui::Frame::new().fill(PANEL).inner_margin(0))
            .show(ctx, |ui| {
                ui.set_min_height(ui.available_height());
                ui.spacing_mut().item_spacing.y = 0.0;
                if self.modal_open() {
                    ui.disable();
                }
                ui.horizontal(|ui| {
                    crate::appearance::toolbar(ui);
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.set_height(41.0);
                    ui.add_space(12.0);
                    ui.strong("Git");
                    ui.add_space(12.0);
                    for (i, name) in [
                        "Log",
                        "Branches",
                        "Stash",
                        "Worktrees",
                        "Pull Requests",
                        "Shelf",
                    ]
                    .iter()
                    .enumerate()
                    {
                        if crate::appearance::tool_tab(
                            ui,
                            tr(name),
                            self.log_tab == i,
                            self.focused_tool == Some("git"),
                        )
                        .clicked()
                        {
                            self.log_tab = i;
                            self.focused_tool = Some("git");
                            if i == 5 {
                                if let Some(root) = self.root() {
                                    self.submit(Job::Shelves(root), tr("正在读取 Shelf…"));
                                }
                            }
                            if i == 3 {
                                if let Some(root) = self.root() {
                                    self.submit(Job::Trees(root), tr("正在读取 Worktree…"));
                                }
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new("−")
                                    .frame(false)
                                    .min_size(egui::vec2(28.0, 28.0)),
                            )
                            .on_hover_text(tr("Hide Tool Window"))
                            .clicked()
                        {
                            self.log_visible = false;
                        }
                    });
                });
                ui.painter().hline(
                    ui.max_rect().x_range(),
                    ui.cursor().top(),
                    egui::Stroke::new(1.0, Color32::from_rgb(57, 59, 64)),
                );
                crate::appearance::panel_body(ui, |ui| {
                    egui::Frame::new().inner_margin(8).show(ui, |ui| {
                        if self.busy && self.log_tab != 0 {
                            ui.disable();
                        }
                        match self.log_tab {
                            0 => self.log_content(ui),
                            1 => self.branches(ui),
                            2 => self.stashes(ui),
                            4 => self.pulls_panel(ui),
                            5 => self.shelf_panel(ui),
                            _ => self.worktree_content(ui),
                        }
                    });
                });
            });
        if std::env::args().any(|arg| arg == "--smoke")
            && std::env::var("GIT_WORKBENCH_SMOKE_VIEW").as_deref() == Ok("TabCycle")
        {
            let key = egui::Id::new("smoke-git-height");
            let height = panel.response.rect.height();
            let previous = ctx.data(|data| data.get_temp::<f32>(key));
            if let Some(previous) = previous {
                assert!(
                    (height - previous).abs() < 0.5,
                    "Switching tab {} changed height: {} -> {}",
                    self.log_tab,
                    previous,
                    height
                );
            }
            ctx.data_mut(|data| data.insert_temp(key, height));
            if self.started.elapsed().as_secs() >= 20 {
                if let Some(path) = std::env::var_os("GIT_WORKBENCH_CAPTURE") {
                    let path = PathBuf::from(path).with_extension("layout.json");
                    if !path.exists() {
                        std::fs::write(path, format!("{{\"tabs\":6,\"height\":{height}}}"))
                            .expect("Write tab verification");
                    }
                }
            }
        }
        if ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| panel.response.rect.contains(p))
        }) {
            self.focused_tool = Some("git");
        }
    }
    fn log_content(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            crate::appearance::toolbar(ui);
            ui.add(
                egui::TextEdit::singleline(&mut self.log_filter.text)
                    .hint_text(tr("Text"))
                    .desired_width(220.0)
                    .margin(egui::vec2(6.0, 5.0)),
            );
            ui.menu_button(tr("User"), |ui| {
                ui.set_min_width(240.0);
                form_ui::field(ui, "Author", "", &mut self.log_filter.author);
            });
            ui.menu_button(tr("Date"), |ui| {
                ui.set_min_width(240.0);
                form_ui::field(
                    ui,
                    "After · YYYY-MM-DD",
                    "YYYY-MM-DD",
                    &mut self.log_filter.after,
                );
                form_ui::field(
                    ui,
                    "Before · YYYY-MM-DD",
                    "YYYY-MM-DD",
                    &mut self.log_filter.before,
                );
            });
            ui.menu_button(tr("Path"), |ui| {
                ui.set_min_width(300.0);
                form_ui::field(ui, "Path", "", &mut self.log_filter.file);
            });
            if ui.button(tr("Filter")).clicked() {
                if let Some(root) = self.root() {
                    self.submit(
                        Job::History(root, self.log_ref.clone(), 0, self.log_filter.clone()),
                        tr("正在筛选日志…"),
                    );
                }
            }
            if ui.button(tr("Clear")).clicked() {
                self.log_filter = git::HistoryFilter::default();
                if let Some(root) = self.root() {
                    self.submit(
                        Job::History(root, self.log_ref.clone(), 0, self.log_filter.clone()),
                        tr("正在读取日志…"),
                    );
                }
            }
        });
        egui::SidePanel::left("log-refs")
            .default_width(170.0)
            .width_range(120.0..=400.0)
            .show_inside(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                let mut chosen = None;
                if ui
                    .selectable_label(self.log_ref == "--all", tr("All branches"))
                    .clicked()
                {
                    chosen = Some("--all".into());
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if let Some(state) = &self.state {
                        for branch in &state.branches {
                            if ui
                                .selectable_label(self.log_ref == *branch, branch)
                                .on_hover_text(branch)
                                .clicked()
                            {
                                chosen = Some(branch.clone());
                            }
                        }
                    }
                });
                if let Some(reference) = chosen {
                    self.log_ref = reference;
                    if let Some(root) = self.root() {
                        self.submit(
                            Job::History(root, self.log_ref.clone(), 0, self.log_filter.clone()),
                            tr("正在筛选日志…"),
                        );
                    }
                }
            });
        egui::SidePanel::right("log-files")
            .default_width(230.0)
            .show_inside(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                ui.label(
                    RichText::new(self.log_commit.get(..8).unwrap_or(tr("Changed Files")))
                        .color(MUTED),
                );
                let mut file = None;
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for path in &self.log_files {
                        ui.horizontal(|ui| {
                            file_icon(ui, path);
                            if ui
                                .selectable_label(
                                    self.selected.as_ref().is_some_and(|(f, _, c)| {
                                        f == path && c.as_ref() == Some(&self.log_commit)
                                    }),
                                    path,
                                )
                                .clicked()
                            {
                                file = Some(path.clone());
                            }
                        });
                    }
                });
                if let Some(file) = file {
                    self.select(file, false, Some(self.log_commit.clone()));
                }
            });
        let mut selected = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| {
                let graph_width = self.graph.iter().map(|row| row.width).max().unwrap_or(1);
                let table_height = (ui.available_height() - 38.0).max(60.0);
                egui_extras::TableBuilder::new(ui)
                    .id_salt("commit-history-table")
                    .sense(egui::Sense::click())
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .max_scroll_height(table_height)
                    .column(egui_extras::Column::exact(
                        (graph_width as f32 * 16.0 + 12.0).max(32.0),
                    ))
                    .column(egui_extras::Column::remainder().at_least(100.0).clip(true))
                    .column(
                        egui_extras::Column::initial(100.0)
                            .range(60.0..=180.0)
                            .clip(true),
                    )
                    .column(egui_extras::Column::exact(72.0))
                    .column(egui_extras::Column::exact(122.0))
                    .header(26.0, |mut header| {
                        for title in ["", "Commit", "Author", "Hash", "Date"] {
                            header.col(|ui| {
                                ui.label(RichText::new(tr(title)).color(MUTED));
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(26.0, self.log.len(), |mut row| {
                            let index = row.index();
                            let commit = self.log[index].clone();
                            row.set_selected(self.log_commit == commit.hash);
                            row.col(|ui| {
                                if let Some(graph) = self.graph.get(index) {
                                    crate::graph::draw(ui, graph, graph_width);
                                }
                            });
                            row.col(|ui| {
                                if !commit.refs.is_empty() {
                                    ui.add_sized(
                                        egui::vec2((ui.available_width() * 0.35).min(160.0), 24.0),
                                        egui::Label::new(
                                            RichText::new(&commit.refs)
                                                .small()
                                                .color(Color32::from_rgb(115, 189, 121)),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(&commit.refs);
                                }
                                ui.add(egui::Label::new(&commit.subject).truncate())
                                    .on_hover_text(&commit.subject);
                            });
                            row.col(|ui| {
                                ui.add(egui::Label::new(&commit.author).truncate())
                                    .on_hover_text(&commit.author);
                            });
                            row.col(|ui| {
                                ui.label(
                                    RichText::new(commit.hash.get(..8).unwrap_or(&commit.hash))
                                        .monospace()
                                        .color(MUTED),
                                );
                            });
                            row.col(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(
                                            commit.date.get(..16).unwrap_or(&commit.date),
                                        )
                                        .small()
                                        .color(MUTED),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(&commit.date);
                            });
                            let response = row.response();
                            if response.clicked() {
                                selected = Some(commit.hash.clone());
                            }
                            response.context_menu(|ui| self.commit_menu(ui, &commit.hash));
                        });
                    });
                if ui.small_button(tr("加载更多提交")).clicked() {
                    if let Some(root) = self.root() {
                        self.submit(
                            Job::History(
                                root,
                                self.log_ref.clone(),
                                self.log.len(),
                                self.log_filter.clone(),
                            ),
                            tr("正在读取更多日志…"),
                        );
                    }
                }
            });
        if let Some(commit) = selected {
            if let Some(root) = self.root() {
                self.log_files.clear();
                self.submit(Job::Files(root, commit), tr("正在读取提交文件…"));
            }
        }
    }
    fn branches(&mut self, ui: &mut egui::Ui) {
        if ui.button(tr("+ New Branch")).clicked() {
            self.field.clear();
            self.dialog = Some("New Branch".into());
        }
        let mut local = Tree::default();
        let mut remote = Tree::default();
        if let Some(state) = &self.state {
            for name in &state.branches {
                if state.local_branches.contains(name) {
                    local.insert(name, name, 'L');
                } else {
                    remote.insert(name, name, 'R');
                }
            }
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (label, tree, is_local) in [("Local", &local, true), ("Remote", &remote, false)] {
                egui::CollapsingHeader::new(tr(label))
                    .default_open(true)
                    .show(ui, |ui| self.branch_tree(ui, tree, label, is_local));
            }
        });
    }
    fn branch_tree(&mut self, ui: &mut egui::Ui, tree: &Tree, prefix: &str, local: bool) {
        for (name, children) in &tree.directories {
            let path = format!("{prefix}/{name}");
            egui::CollapsingHeader::new(name)
                .id_salt(&path)
                .default_open(true)
                .show(ui, |ui| self.branch_tree(ui, children, &path, local));
        }
        for (name, _) in &tree.files {
            let current = self.state.as_ref().is_some_and(|s| s.branch == *name);
            let label = name.rsplit('/').next().unwrap_or(name);
            let response = ui
                .selectable_label(
                    current,
                    if current {
                        RichText::new(label).strong()
                    } else {
                        RichText::new(label)
                    },
                )
                .on_hover_text(name);
            response.context_menu(|ui| self.branch_menu(ui, name, local));
            if response.double_clicked() {
                if local {
                    self.confirmation = Some((
                        tf("切换到本地分支 {name}？", &[("name", format!("{}", name))]),
                        Action::Branch {
                            name: name.clone(),
                            create: false,
                        },
                    ));
                } else {
                    self.field = name.clone();
                    self.path_field = label.into();
                    self.dialog = Some("Git: Track Branch".into());
                }
            }
        }
    }
    fn stashes(&mut self, ui: &mut egui::Ui) {
        if ui.button(tr("Clear Stashes…")).clicked() {
            self.confirmation = Some((
                tr("删除当前仓库的全部 Stash？不会修改工作文件，此操作不能从 Stash 列表撤销。")
                    .into(),
                Action::Advanced(Advanced::StashClear),
            ));
        }
        if ui.button(tr("Stash Changes…")).clicked() {
            self.field = "WIP".into();
            self.dialog = Some("Stash Changes".into());
        }
        let stashes = self
            .state
            .as_ref()
            .map(|s| s.stashes.clone())
            .unwrap_or_default();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (reference, hash, message) in stashes {
                ui.horizontal(|ui| {
                    ui.label(format!("{reference}  {message}"));
                    if ui.small_button(tr("View Changes")).clicked() {
                        if let Some(root) = self.root() {
                            self.submit(
                                Job::Compare(root, format!("{hash}^1"), hash.clone()),
                                tr("正在读取 Stash 差异…"),
                            );
                        }
                    }
                    if ui.small_button(tr("Unstash as…")).clicked() {
                        self.field.clear();
                        self.path_field = reference.clone();
                        self.dialog = Some("Git: Stash as Branch".into());
                    }
                    if ui.small_button(tr("Apply")).clicked() {
                        self.confirmation = Some((
                            tf(
                                "应用 {reference}？保留该 Stash。",
                                &[("reference", format!("{}", reference))],
                            ),
                            Action::StashApply(hash.clone()),
                        ));
                    }
                    if ui.small_button(tr("Drop…")).clicked() {
                        self.confirmation = Some((
                            tf(
                                "删除 {reference}：{message}？此操作不可撤销。",
                                &[
                                    ("reference", format!("{}", reference)),
                                    ("message", format!("{}", message)),
                                ],
                            ),
                            Action::StashDrop {
                                reference: reference.clone(),
                                hash: hash.clone(),
                            },
                        ));
                    }
                    if ui.small_button(tr("Pop…")).clicked() {
                        self.confirmation = Some((
                            tf(
                                "应用 {reference}，成功后删除记录？",
                                &[("reference", format!("{}", reference))],
                            ),
                            Action::Advanced(Advanced::StashPop { reference, hash }),
                        ));
                    }
                });
            }
        });
    }
    fn worktree_content(&mut self, ui: &mut egui::Ui) {
        if ui.button(tr("+ New Worktree…")).clicked() {
            self.field.clear();
            self.path_field.clear();
            self.form_option = 0;
            self.dialog = Some("New Worktree".into());
        }
        let trees = self.worktrees.clone();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (index, item) in trees.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!("{}   {}", item.branch, item.path.display()));
                    if ui.small_button(tr("打开")).clicked() {
                        self.submit(Job::Open(item.path.clone()), tr("正在打开 Worktree…"));
                    }
                    if index > 0
                        && ui
                            .small_button(if item.locked {
                                tr("Unlock")
                            } else {
                                tr("Lock")
                            })
                            .clicked()
                    {
                        self.confirmation = Some((
                            format!(
                                "{} {}？",
                                if item.locked {
                                    tr("解锁")
                                } else {
                                    tr("锁定")
                                },
                                item.path.display()
                            ),
                            Action::Advanced(Advanced::WorktreeLock {
                                path: item.path.clone(),
                                lock: !item.locked,
                            }),
                        ));
                    }
                    if index > 0
                        && self.root().as_ref() != Some(&item.path)
                        && ui.small_button(tr("Move…")).clicked()
                    {
                        self.field = item.path.to_string_lossy().into();
                        self.path_field.clear();
                        self.dialog = Some("Git: Move Worktree".into());
                    }
                    if index > 0
                        && self.root().as_ref() != Some(&item.path)
                        && ui.small_button(tr("移除…")).clicked()
                    {
                        self.confirmation = Some((
                            tf(
                                "移除工作目录 {0}？仅允许干净工作树，保留分支。",
                                &[("0", format!("{}", item.path.display()))],
                            ),
                            Action::WorktreeRemove(item.path.clone()),
                        ));
                    }
                });
            }
        });
    }
    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some((title, text)) = self.information.clone() {
            let mut open = true;
            egui::Window::new(tr(&title))
                .id(egui::Id::new(&title))
                .open(&mut open)
                .default_size([850.0, 500.0])
                .show(ctx, |ui| {
                    egui::ScrollArea::both().show(ui, |ui| {
                        ui.monospace(text);
                    });
                });
            if !open {
                self.information = None;
            }
        }
        if let Some((description, action)) = self.confirmation.clone() {
            egui::Modal::new(egui::Id::new("confirm-git-operation")).show(ctx, |ui| {
                ui.set_width(480.0);
                ui.heading(tr("确认 Git 操作"));
                ui.add_space(10.0);
                ui.label(description);
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!self.busy, egui::Button::new(tr("确认")))
                        .clicked()
                    {
                        self.confirmation = None;
                        self.mutate(action);
                    }
                    if ui.button(tr("取消")).clicked() {
                        self.confirmation = None;
                    }
                });
            });
        }
        let Some(title) = self.dialog.clone() else {
            return;
        };
        if title == "Review Pull Request" {
            return;
        }
        if title == "Push Commits" || title == "Push Rejected" {
            self.push_dialog(ctx, &title);
            return;
        }
        if title == "Interactive Rebase" {
            self.rebase_dialog(ctx);
            return;
        }
        if title.starts_with("Git: ") {
            self.operation_dialog(ctx, &title);
            return;
        }
        let mut open = true;
        let mut close = false;
        egui::Window::new(tr(&title))
            .id(egui::Id::new(&title))
            .open(&mut open)
            .collapsible(false)
            .default_width(620.0)
            .min_size([500.0, 200.0])
            .default_pos(ctx.content_rect().center() - egui::vec2(310.0, 140.0))
            .show(ctx, |ui| {
                ui.add_enabled_ui(!self.busy && self.confirmation.is_none(), |ui| {
                    if title == "Fetch" {
                        ui.label(tr("Remote"));
                        egui::ComboBox::from_label(tr("Remote"))
                            .selected_text(&self.remote)
                            .show_ui(ui, |ui| {
                                if let Some(state) = &self.state {
                                    for remote in &state.remotes {
                                        ui.selectable_value(
                                            &mut self.remote,
                                            remote.clone(),
                                            remote,
                                        );
                                    }
                                }
                            });
                        match form_ui::footer(ui, "Fetch", !self.remote.is_empty()) {
                            form_ui::FormAction::Submit => {
                                self.mutate(Action::Fetch(self.remote.clone()));
                                close = true;
                            }
                            form_ui::FormAction::Cancel => close = true,
                            form_ui::FormAction::None => {}
                        }
                    } else {
                        let label = if title == "Stash Changes" {
                            "Message"
                        } else {
                            "Branch name"
                        };
                        form_ui::field(ui, label, "", &mut self.field);
                        if title == "New Worktree" {
                            form_ui::field(
                                ui,
                                tr("新工作目录（绝对路径）"),
                                "",
                                &mut self.path_field,
                            );
                            ui.radio_value(&mut self.form_option, 0, tr("Create new branch"));
                            ui.radio_value(&mut self.form_option, 1, tr("Use existing branch"));
                        }
                        let valid = (title == "Stash Changes" || !self.field.trim().is_empty())
                            && (title != "New Worktree"
                                || PathBuf::from(&self.path_field).is_absolute());
                        if !valid {
                            ui.label(
                                RichText::new(tr("请填写必填项；工作目录需要使用绝对路径。"))
                                    .small()
                                    .color(MUTED),
                            );
                        }
                        let action = form_ui::footer(
                            ui,
                            if title == "Stash Changes" {
                                "Stash Changes"
                            } else {
                                "Create"
                            },
                            valid,
                        );
                        close = action == form_ui::FormAction::Cancel;
                        if action == form_ui::FormAction::Submit {
                            let action = match title.as_str() {
                                "New Branch" => Action::Branch {
                                    name: self.field.clone(),
                                    create: true,
                                },
                                "New Worktree" => Action::WorktreeAdd {
                                    path: PathBuf::from(&self.path_field),
                                    branch: self.field.clone(),
                                    create: self.form_option == 0,
                                },
                                _ => Action::StashSave(self.field.clone()),
                            };
                            self.mutate(action);
                            close = true;
                        }
                    }
                });
            });
        if !open || close {
            self.dialog = None;
        }
    }
}

enum TreeAction {
    Advanced(Advanced),
    Inspect(String, String),
    Restore(String),
    Resolve(String, String),
    Select(String),
    Focus(String),
    Stage(Vec<String>),
    Reveal(String),
}
fn file_icon(ui: &mut egui::Ui, path: &str) {
    let extension = path.rsplit('.').next().unwrap_or("");
    if matches!(extension, "ts" | "tsx") {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, 2.0, Color32::from_rgb(49, 120, 198));
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            if extension == "tsx" { "TSX" } else { "TS" },
            FontId::monospace(if extension == "tsx" { 8.0 } else { 10.0 }),
            Color32::WHITE,
        );
        return;
    }
    let image = match extension {
        "js" | "jsx" => {
            egui::include_image!("assets/jetbrains/javaScript_dark.svg")
        }
        "kt" | "kts" => egui::include_image!("assets/jetbrains/kotlin_dark.svg"),
        "c" | "h" => egui::include_image!("assets/jetbrains/c_dark.svg"),
        "cpp" | "hpp" | "cc" => egui::include_image!("assets/jetbrains/cpp_dark.svg"),
        "cs" => egui::include_image!("assets/jetbrains/Csharp_dark.svg"),
        "toml" => egui::include_image!("assets/jetbrains/toml_dark.svg"),
        "sql" => egui::include_image!("assets/jetbrains/sql_dark.svg"),
        "sh" | "ps1" | "bat" => egui::include_image!("assets/jetbrains/shell_dark.svg"),
        "png" | "jpg" | "jpeg" | "svg" | "gif" | "webp" => {
            egui::include_image!("assets/jetbrains/image_dark.svg")
        }
        "zip" | "jar" | "gz" => egui::include_image!("assets/jetbrains/archive_dark.svg"),
        "properties" | "ini" => {
            egui::include_image!("assets/jetbrains/properties_dark.svg")
        }
        "txt" => egui::include_image!("assets/jetbrains/text_dark.svg"),
        "rs" => egui::include_image!("assets/jetbrains/rust_dark.svg"),
        "java" => egui::include_image!("assets/jetbrains/java_dark.svg"),
        "json" => egui::include_image!("assets/jetbrains/json_dark.svg"),
        "css" | "scss" => egui::include_image!("assets/jetbrains/css_dark.svg"),
        "md" => egui::include_image!("assets/jetbrains/markdown_dark.svg"),
        "py" => egui::include_image!("assets/jetbrains/python_dark.svg"),
        "go" => egui::include_image!("assets/jetbrains/go_dark.svg"),
        "yml" | "yaml" => egui::include_image!("assets/jetbrains/yaml_dark.svg"),
        "html" | "vue" => egui::include_image!("assets/jetbrains/html_dark.svg"),
        "xml" => egui::include_image!("assets/jetbrains/xml_dark.svg"),
        _ => egui::include_image!("assets/jetbrains/unknown_dark.svg"),
    };
    ui.add(egui::Image::new(image).fit_to_exact_size(egui::vec2(16.0, 16.0)));
}

impl eframe::App for Workbench {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        BG.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if !self.window_checked {
            if self.startup_maximized {
                // Viewport output is applied by eframe after swap_buffers.
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
            if let Some(rect) = ctx.input(|input| input.viewport().inner_rect) {
                if rect.width() < 1000.0 || rect.height() < 680.0 {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                        1360.0, 900.0,
                    )));
                }
                self.window_checked = true;
            }
        }
        self.receive();
        self.receive_diff();
        let focused = ctx.input(|input| input.focused);
        if focused
            && !self.window_focused
            && !self.busy
            && self.dialog.is_none()
            && self.confirmation.is_none()
            && !self.modal_open()
            && self.last_refresh.elapsed() > Duration::from_secs(3)
        {
            self.refresh();
        }
        self.window_focused = focused;
        if !self.busy {
            if let Some((job, message)) = self.followups.pop_front() {
                let previous_error = std::mem::take(&mut self.error);
                self.submit(job, message);
                self.error = previous_error;
            }
        }
        if !self.modal_open() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::O)) {
                self.submit(Job::Pick, tr("请选择仓库目录"));
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F5)) {
                self.refresh();
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::Num0)) {
                self.commit_visible = !self.commit_visible;
                self.focused_diff = false;
            }
            if ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::K)
            }) {
                self.request_push();
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::K)) {
                self.commit_visible = true;
                self.focused_diff = false;
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::Num9)) {
                self.log_visible = !self.log_visible;
                self.focused_diff = false;
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::D)) {
                self.focused_diff = true;
            }
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.focused_diff = false;
            self.dialog = None;
            self.confirmation = None;
            self.hosting.accounts_open = false;
            self.hosting.create_open = false;
            self.hosting.confirmation = None;
        }
        if !self.modal_open()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter))
        {
            if let Some(root) = self.root() {
                if let Some(message) = self.preferences.drafts.get(&root).cloned() {
                    self.commit_changes(message, false);
                }
            }
        }
        if std::env::args().any(|arg| arg == "--smoke")
            && std::env::var("GIT_WORKBENCH_SMOKE_VIEW").as_deref() == Ok("TabCycle")
            && self.started.elapsed().as_secs() >= 6
        {
            self.log_tab = ((self.started.elapsed().as_secs() - 6) / 2 % 6) as usize;
        }
        self.toolbar(ctx);
        egui::TopBottomPanel::bottom("status")
            .exact_height(28.0)
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(8, 0)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().interact_size.y = 20.0;
                ui.spacing_mut().button_padding = egui::vec2(6.0, 2.0);
                ui.horizontal_centered(|ui| {
                    if self.busy {
                        ui.add(egui::Spinner::new().size(16.0));
                    }
                    ui.label(tr(&self.message));
                    if let Some(state) = &self.state {
                        ui.separator();
                        ui.label(tf(
                            "{0} 个改动 · {1}",
                            &[
                                ("0", format!("{}", state.changes.len())),
                                ("1", format!("{}", state.branch)),
                            ],
                        ));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button(tr("Language"), |ui| {
                            for (language, label) in [
                                (Language::System, tr("Follow System")),
                                (Language::Chinese, "简体中文"),
                                (Language::English, "English"),
                            ] {
                                if ui
                                    .selectable_value(
                                        &mut self.preferences.language,
                                        language,
                                        label,
                                    )
                                    .changed()
                                {
                                    crate::i18n::set_language(language);
                                    if !self.busy && self.error.is_empty() {
                                        self.message = "就绪".into();
                                    }
                                    self.save_preferences = true;
                                    ctx.request_repaint();
                                    ui.close();
                                }
                            }
                        });
                    });
                });
            });
        if !self.error.is_empty() {
            egui::TopBottomPanel::top("error").show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(Color32::from_rgb(247, 84, 100), &self.error);
                    if ui.button(tr("刷新")).clicked() {
                        self.refresh();
                    }
                    if ui.button("×").clicked() {
                        self.error.clear();
                    }
                });
            });
        }
        if self.state.is_none() {
            self.welcome(ctx);
        } else {
            egui::SidePanel::left("tools")
                .exact_width(40.0)
                .frame(egui::Frame::new().fill(PANEL).inner_margin(0))
                .resizable(false)
                .show(ctx, |ui| {
                    if crate::appearance::stripe_button(
                        ui,
                        if self.focused_tool == Some("commit") && self.commit_visible {
                            egui::include_image!("assets/jetbrains/tool_commit_selected.svg")
                        } else {
                            egui::include_image!("assets/jetbrains/tool_commit_dark.svg")
                        },
                        self.commit_visible,
                        self.focused_tool == Some("commit") && self.commit_visible,
                    )
                    .on_hover_text(tr("Commit · Alt+0"))
                    .clicked()
                    {
                        self.commit_visible = !self.commit_visible;
                        self.focused_tool = self.commit_visible.then_some("commit");
                        self.focused_diff = false;
                    }
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                        if crate::appearance::stripe_button(
                            ui,
                            if self.focused_tool == Some("git") && self.log_visible {
                                egui::include_image!("assets/jetbrains/tool_vcs_selected.svg")
                            } else {
                                egui::include_image!("assets/jetbrains/tool_vcs_dark.svg")
                            },
                            self.log_visible,
                            self.focused_tool == Some("git") && self.log_visible,
                        )
                        .on_hover_text("Git · Alt+9")
                        .clicked()
                        {
                            self.log_visible = !self.log_visible;
                            self.focused_tool = self.log_visible.then_some("git");
                            self.focused_diff = false;
                        }
                    });
                });
            if !self.focused_diff && self.log_visible {
                self.log_panel(ctx);
            }
            if !self.focused_diff && self.commit_visible {
                self.commit_panel(ctx);
            }
            self.diff_panel(ctx);
        }
        self.dialogs(ctx);
        self.hosting_dialogs(ctx);
        if self.save_preferences && !std::env::args().any(|argument| argument == "--smoke") {
            if let Some(storage) = frame.storage_mut() {
                eframe::set_value(storage, "projects", &self.preferences);
                storage.flush();
                self.save_preferences = false;
            }
        }
        self.file_history_windows(ctx);
        if self.diff_window {
            let mut open = true;
            egui::Window::new(tr("Diff Preview"))
                .open(&mut open)
                .default_size([1120.0, 650.0])
                .show(ctx, |ui| self.diff_content(ui, ctx));
            self.diff_window = open;
        }
        // Event driven: no constant polling or rendering while idle.
        if std::env::args().any(|a| a == "--smoke") {
            self.smoke_interaction(ctx);
            if !self.busy && self.selected.is_none() && self.error.is_empty() {
                if let Some(file) = self.state.as_ref().and_then(|s| {
                    s.changes
                        .iter()
                        .find(|c| {
                            if std::env::var("GIT_WORKBENCH_SMOKE_VIEW").as_deref()
                                == Ok("DiffBlocks")
                            {
                                c.path.ends_with(".sql")
                            } else {
                                c.path.ends_with(".ts") || c.path.ends_with(".rs")
                            }
                        })
                        .map(|c| (c.path.clone(), c.staged()))
                }) {
                    self.select(file.0, file.1, None);
                }
            }
            let smoke_id = egui::Id::new("smoke-view-opened");
            if !self.busy
                && !self.diff_loading
                && self.selected.is_some()
                && !ctx.data(|data| data.get_temp::<bool>(smoke_id).unwrap_or(false))
            {
                match std::env::var("GIT_WORKBENCH_SMOKE_VIEW").as_deref() {
                    Ok("Push") => {
                        self.request_push();
                        if let Some(root) = self.root() {
                            self.submit(
                                Job::Preview(root, self.remote.clone(), self.target.clone()),
                                tr("正在读取推送预览…"),
                            );
                        }
                    }
                    Ok("Selection") => {
                        self.diff_selected = self
                            .rows
                            .iter()
                            .enumerate()
                            .filter(|(_, row)| matches!(row.kind, 'M' | '+' | '-'))
                            .take(1)
                            .map(|(index, _)| index)
                            .collect();
                    }
                    Ok("Accounts") => self.hosting.accounts_open = true,
                    Ok("Clone") => self.form("Clone", ""),
                    Ok("NewWorktree") => {
                        self.dialog = Some("New Worktree".into());
                        self.field.clear();
                        self.path_field.clear();
                    }
                    Ok("Conflict") => {
                        if let Some(choice) = self.conflict_choices.first_mut() {
                            *choice = Some(git::conflict::Choice::Both);
                        }
                    }
                    _ => {}
                }
                ctx.data_mut(|data| data.insert_temp(smoke_id, true));
            }
            if self.started.elapsed() > Duration::from_secs(45) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.request_repaint_after(Duration::from_secs(1));
            }
            if !self.busy && self.started.elapsed() > Duration::from_secs(10) {
                if let Some(destination) = std::env::var_os("GIT_WORKBENCH_CAPTURE") {
                    let path = PathBuf::from(destination);
                    if !path.exists() {
                        let screenshot = ctx.input(|i| {
                            i.events.iter().find_map(|event| {
                                if let egui::Event::Screenshot { image, .. } = event {
                                    Some(image.clone())
                                } else {
                                    None
                                }
                            })
                        });
                        if let Some(image) = screenshot {
                            if let Ok(file) = std::fs::File::create(&path) {
                                let mut encoder = png::Encoder::new(
                                    file,
                                    image.width() as u32,
                                    image.height() as u32,
                                );
                                encoder.set_color(png::ColorType::Rgba);
                                encoder.set_depth(png::BitDepth::Eight);
                                if let Ok(mut writer) = encoder.write_header() {
                                    let bytes: Vec<u8> =
                                        image.pixels.iter().flat_map(|p| p.to_array()).collect();
                                    let _ = writer.write_image_data(&bytes);
                                }
                            }
                        } else {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                                egui::UserData::default(),
                            ));
                        }
                    }
                }
            }
        }
    }
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if !std::env::args().any(|a| a == "--smoke") {
            eframe::set_value(storage, "projects", &self.preferences);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shift_selection_uses_visible_order_and_keeps_anchor() {
        let mut selection = FileSelection {
            visible: ["src/a.rs", "src/b.rs", "README.md"]
                .map(String::from)
                .to_vec(),
            ..Default::default()
        };
        selection.click("src/a.rs", false, false);
        selection.click("README.md", false, true);
        assert_eq!(selection.paths.len(), 3);
        assert_eq!(selection.anchor.as_deref(), Some("src/a.rs"));
        selection.click("src/b.rs", false, true);
        assert_eq!(
            selection.paths,
            ["src/a.rs", "src/b.rs"].map(String::from).into()
        );
        selection.click("src/b.rs", true, false);
        assert_eq!(selection.paths, ["src/a.rs"].map(String::from).into());
        selection.click("README.md", false, false);
        assert_eq!(selection.paths, ["README.md"].map(String::from).into());
    }
    #[test]
    fn bundled_typescript_and_tsx_have_distinct_working_grammars() {
        let syntax: SyntaxSet = syntect::dumps::from_uncompressed_data(include_bytes!(concat!(
            env!("OUT_DIR"),
            "/syntaxes.pack"
        )))
        .unwrap();
        let theme = idea_theme();
        for (extension, name, source) in [
            (
                "ts",
                "TypeScript",
                "export interface Project { id: string; }\n",
            ),
            (
                "tsx",
                "TypeScriptReact",
                "const view = <div title=\"test\">{42}</div>;\n",
            ),
        ] {
            let grammar = syntax.find_syntax_by_extension(extension).unwrap();
            assert_eq!(grammar.name, name);
            let mut parser = HighlightLines::new(grammar, &theme);
            let spans = parser.highlight_line(source, &syntax).unwrap();
            assert_eq!(
                spans.iter().map(|(_, text)| *text).collect::<String>(),
                source
            );
            assert!(
                spans
                    .iter()
                    .any(|(style, _)| Some(style.foreground) != theme.settings.foreground)
            );
        }
    }
    #[test]
    fn diff_alignment_keeps_both_revisions_and_line_numbers() {
        let rows = diff_rows("@@ -2,2 +2,3 @@\n same\n-old\n+new\n+added\n");
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[2].kind, 'M');
        assert_eq!(rows[2].left.as_ref().unwrap(), &(3, "old".into()));
        assert_eq!(rows[3].right.as_ref().unwrap(), &(4, "added".into()));
    }
    #[test]
    fn multiple_files_keep_headers_separate_from_added_lines() {
        let rows = diff_rows(
            "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n-old\n+new\ndiff --git a/目录 b.py b/目录 b.py\n--- a/目录 b.py\n+++ b/目录 b.py\n@@ -0,0 +1 @@\n+print('test')\n",
        );
        let names: Vec<_> = rows
            .iter()
            .filter(|row| row.kind == 'F')
            .map(|row| row.left.as_ref().unwrap().1.as_str())
            .collect();
        assert_eq!(names, ["a.rs", "目录 b.py"]);
        assert_eq!(
            rows.last().unwrap().right.as_ref().unwrap(),
            &(1, "print('test')".into())
        );
    }
    #[test]
    fn tree_retains_real_paths_and_nested_directories() {
        let mut tree = Tree::default();
        tree.insert("src/目录/a.ts", "src/目录/a.ts", 'M');
        assert_eq!(
            tree.directories["src"].directories["目录"].files[0].0,
            "src/目录/a.ts"
        );
    }
}
