use super::*;

pub(super) struct HostingUi {
    pub account: Account,
    token: String,
    pub account_message: String,
    pub pulls: Vec<Pull>,
    pub detail: Option<PullDetail>,
    pub comment: String,
    accounts_open: bool,
    create_open: bool,
    page: usize,
    filter: String,
    pub file: Option<usize>,
    pub line: u32,
    title: String,
    head: String,
    base: String,
    verdict: String,
    merge_method: String,
    checkout_remote: String,
    confirmation: Option<(String, HostingAction)>,
}
impl Default for HostingUi {
    fn default() -> Self {
        Self {
            account: Account::default(),
            token: String::new(),
            account_message: String::new(),
            pulls: Vec::new(),
            detail: None,
            comment: String::new(),
            accounts_open: false,
            create_open: false,
            page: 1,
            filter: "open".into(),
            file: None,
            line: 1,
            title: String::new(),
            head: String::new(),
            base: "main".into(),
            verdict: "COMMENT".into(),
            merge_method: "merge".into(),
            checkout_remote: "origin".into(),
            confirmation: None,
        }
    }
}
impl Workbench {
    pub(super) fn load_pulls(&mut self) {
        self.submit(
            Job::Pulls(
                self.hosting.account.clone(),
                self.hosting.page,
                self.hosting.filter.clone(),
            ),
            "正在加载 Pull Requests…",
        );
    }
    pub(super) fn pulls_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("Accounts…").clicked() {
                self.hosting.accounts_open = true;
            }
            ui.label(&self.hosting.account.project);
            egui::ComboBox::from_id_salt("pull-state")
                .selected_text(&self.hosting.filter)
                .show_ui(ui, |ui| {
                    for state in ["open", "closed", "all"] {
                        if ui
                            .selectable_value(&mut self.hosting.filter, state.into(), state)
                            .changed()
                        {
                            self.hosting.page = 1;
                            self.load_pulls();
                        }
                    }
                });
            if ui.button("Refresh").clicked() {
                self.load_pulls();
            }
            if ui.button("New Pull Request…").clicked() {
                self.hosting.head = self
                    .state
                    .as_ref()
                    .map(|s| s.branch.clone())
                    .unwrap_or_default();
                self.hosting.title.clear();
                self.hosting.comment.clear();
                self.hosting.create_open = true;
            }
            if ui
                .add_enabled(self.hosting.page > 1, egui::Button::new("Previous"))
                .clicked()
            {
                self.hosting.page -= 1;
                self.load_pulls();
            }
            ui.label(format!("Page {}", self.hosting.page));
            if ui
                .add_enabled(self.hosting.pulls.len() == 50, egui::Button::new("Next"))
                .clicked()
            {
                self.hosting.page += 1;
                self.load_pulls();
            }
        });
        egui::SidePanel::left("pull-list")
            .default_width(310.0)
            .resizable(true)
            .show_inside(ui, |ui| {
                let mut selected = None;
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for pull in &self.hosting.pulls {
                        if ui
                            .selectable_label(
                                self.hosting
                                    .detail
                                    .as_ref()
                                    .is_some_and(|d| d.pull.number == pull.number),
                                format!("#{}  {}", pull.number, pull.title),
                            )
                            .on_hover_text(format!(
                                "{} · {} → {}",
                                pull.author, pull.head, pull.base
                            ))
                            .clicked()
                        {
                            selected = Some(pull.number);
                        }
                    }
                    if self.hosting.pulls.is_empty() {
                        ui.label("配置账号及仓库后，点击 Refresh。");
                    }
                });
                if let Some(number) = selected {
                    self.submit(
                        Job::Pull(self.hosting.account.clone(), number),
                        "正在读取评审详情…",
                    );
                }
            });
        let mut selected_file = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| {
                let Some(detail) = &self.hosting.detail else {
                    return;
                };
                ui.horizontal(|ui| {
                    ui.strong(format!("#{} {}", detail.pull.number, detail.pull.title));
                    ui.label(format!(
                        "{} → {} · {}",
                        detail.pull.head, detail.pull.base, detail.pull.state
                    ));
                    if !detail.checks.is_empty() {
                        ui.label(format!("Checks: {}", detail.checks));
                    }
                    if !detail.review_status.is_empty() {
                        ui.label(&detail.review_status);
                    }
                    if ui.button("Review…").clicked() {
                        self.dialog = Some("Review Pull Request".into());
                    }
                });
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (index, file) in detail.files.iter().enumerate() {
                        ui.horizontal(|ui| {
                            file_icon(ui, &file.path);
                            if ui
                                .selectable_label(self.hosting.file == Some(index), &file.path)
                                .clicked()
                            {
                                selected_file = Some(index);
                            }
                        });
                    }
                });
            });
        if let Some(index) = selected_file {
            self.hosting.file = Some(index);
            let detail = self.hosting.detail.as_ref().unwrap();
            let file = &detail.files[index];
            let path = file.path.clone();
            self.display_diff(
                path,
                file.patch.clone(),
                false,
                Some(format!("PR #{}", detail.pull.number)),
            );
        }
    }
    pub(super) fn hosting_dialogs(&mut self, ctx: &egui::Context) {
        if self.hosting.accounts_open {
            let mut open = true;
            egui::Window::new("Accounts — GitHub / GitLab")
                .open(&mut open)
                .collapsible(false)
                .default_width(500.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        for provider in [Provider::GitHub, Provider::GitLab] {
                            if ui
                                .selectable_value(
                                    &mut self.hosting.account.provider,
                                    provider,
                                    format!("{provider:?}"),
                                )
                                .changed()
                            {
                                self.hosting.account.api_url = if provider == Provider::GitHub {
                                    "https://api.github.com"
                                } else {
                                    "https://gitlab.com/api/v4"
                                }
                                .into();
                                self.hosting.token.clear();
                                self.hosting.account_message.clear();
                            }
                        }
                    });
                    ui.label("Account username（同一服务可按账号分别保存令牌）");
                    ui.text_edit_singleline(&mut self.hosting.account.username);
                    ui.label("API URL（支持自建服务）");
                    ui.text_edit_singleline(&mut self.hosting.account.api_url);
                    ui.label("Repository · owner/repo 或 group/project");
                    ui.text_edit_singleline(&mut self.hosting.account.project);
                    ui.label("Access token");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.hosting.token)
                            .password(true)
                            .desired_width(f32::INFINITY),
                    );
                    ui.label("令牌保存在 Windows 凭据管理器，项目配置仅保存服务地址与仓库。");
                    ui.label(&self.hosting.account_message);
                    ui.add_enabled_ui(!self.busy, |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("Verify and Save").clicked() {
                                let token = std::mem::take(&mut self.hosting.token);
                                self.submit(
                                    Job::Account(self.hosting.account.clone(), token),
                                    "正在验证账号…",
                                );
                            }
                            if ui.button("Save Repository").clicked() {
                                if let Some(root) = self.root() {
                                    self.preferences
                                        .accounts
                                        .insert(root, self.hosting.account.clone());
                                }
                                self.hosting.account_message = "仓库设置已保存。".into();
                            }
                            if ui.button("Remove Saved Token").clicked() {
                                self.hosting.account_message =
                                    crate::hosting::forget_token(&self.hosting.account)
                                        .map(|_| "已移除该服务的应用凭据。".into())
                                        .unwrap_or_else(|e| e);
                            }
                        });
                    });
                });
            self.hosting.accounts_open = open;
        }
        if self.hosting.create_open {
            let mut open = true;
            egui::Window::new("Create Pull / Merge Request")
                .open(&mut open)
                .collapsible(false)
                .default_width(560.0)
                .show(ctx, |ui| {
                    for (label, value) in [
                        ("Title", &mut self.hosting.title),
                        ("Source branch", &mut self.hosting.head),
                        ("Target branch", &mut self.hosting.base),
                    ] {
                        ui.label(label);
                        ui.text_edit_singleline(value);
                    }
                    ui.label("Description");
                    ui.add(
                        egui::TextEdit::multiline(&mut self.hosting.comment)
                            .desired_width(f32::INFINITY)
                            .desired_rows(8),
                    );
                    if ui
                        .add_enabled(!self.busy, egui::Button::new("Create…"))
                        .clicked()
                    {
                        self.hosting.confirmation = Some((
                            format!(
                                "创建请求：{}\n{} → {}",
                                self.hosting.title, self.hosting.head, self.hosting.base
                            ),
                            HostingAction::Create {
                                title: self.hosting.title.clone(),
                                body: self.hosting.comment.clone(),
                                head: self.hosting.head.clone(),
                                base: self.hosting.base.clone(),
                            },
                        ));
                    }
                });
            self.hosting.create_open = open;
        }
        if self.dialog.as_deref() == Some("Review Pull Request") {
            let mut open = true;
            egui::Window::new("Review Pull Request")
                .open(&mut open)
                .collapsible(false)
                .default_width(650.0)
                .show(ctx, |ui| {
                    let Some(detail) = &self.hosting.detail else {
                        return;
                    };
                    let draft_key =
                        crate::hosting::review_draft_key(&self.hosting.account, &detail.pull);
                    let drafts = self
                        .preferences
                        .review_drafts
                        .get(&draft_key)
                        .cloned()
                        .unwrap_or_default();
                    ui.strong(format!("#{} {}", detail.pull.number, detail.pull.title));
                    for warning in &detail.warnings {
                        ui.colored_label(Color32::YELLOW, warning);
                    }
                    ui.label(format!(
                        "{} · {} → {} · {}",
                        detail.pull.author, detail.pull.head, detail.pull.base, detail.pull.state
                    ));
                    egui::ScrollArea::vertical()
                        .max_height(180.0)
                        .show(ui, |ui| {
                            ui.label(&detail.pull.body);
                            ui.separator();
                            for note in &detail.notes {
                                ui.label(note);
                                ui.separator();
                            }
                            for discussion in &detail.threads {
                                ui.strong(format!(
                                    "{} · {}",
                                    discussion.path,
                                    if discussion.resolved {
                                        "Resolved"
                                    } else {
                                        "Open"
                                    }
                                ));
                                ui.label(&discussion.body);
                                ui.add_enabled_ui(!self.busy, |ui| {
                                    ui.horizontal(|ui| {
                                        if ui.button("Reply using message below…").clicked() {
                                            self.hosting.confirmation = Some((
                                                format!("回复 {} 的讨论", discussion.path),
                                                HostingAction::ThreadReply {
                                                    pull: detail.pull.clone(),
                                                    id: discussion.id.clone(),
                                                    reply_id: discussion.reply_id,
                                                    body: self.hosting.comment.clone(),
                                                },
                                            ));
                                        }
                                        if ui
                                            .button(if discussion.resolved {
                                                "Unresolve…"
                                            } else {
                                                "Resolve…"
                                            })
                                            .clicked()
                                        {
                                            self.hosting.confirmation = Some((
                                                format!(
                                                    "{}讨论：{}",
                                                    if discussion.resolved {
                                                        "重新打开"
                                                    } else {
                                                        "解决"
                                                    },
                                                    discussion.path
                                                ),
                                                HostingAction::ResolveThread {
                                                    pull: detail.pull.clone(),
                                                    id: discussion.id.clone(),
                                                    resolved: !discussion.resolved,
                                                },
                                            ));
                                        }
                                    });
                                });
                                ui.separator();
                            }
                        });
                    ui.add(
                        egui::TextEdit::multiline(&mut self.hosting.comment)
                            .desired_rows(5)
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_enabled_ui(!self.busy, |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("Comment…").clicked() {
                                self.hosting.confirmation = Some((
                                    "发布评论".into(),
                                    HostingAction::Comment {
                                        pull: detail.pull.clone(),
                                        body: self.hosting.comment.clone(),
                                    },
                                ));
                            }
                            egui::ComboBox::from_id_salt("verdict")
                                .selected_text(&self.hosting.verdict)
                                .show_ui(ui, |ui| {
                                    for value in ["COMMENT", "APPROVE", "REQUEST_CHANGES"] {
                                        ui.selectable_value(
                                            &mut self.hosting.verdict,
                                            value.into(),
                                            value,
                                        );
                                    }
                                });
                            if ui
                                .add_enabled(
                                    !self.preferences.review_submissions.contains(&draft_key),
                                    egui::Button::new("Submit Review…"),
                                )
                                .clicked()
                            {
                                self.hosting.confirmation = Some((
                                    format!("提交评审：{}", self.hosting.verdict),
                                    if drafts.is_empty() {
                                        HostingAction::Review {
                                            pull: detail.pull.clone(),
                                            body: self.hosting.comment.clone(),
                                            verdict: self.hosting.verdict.clone(),
                                        }
                                    } else {
                                        HostingAction::ReviewBatch {
                                            pull: detail.pull.clone(),
                                            body: self.hosting.comment.clone(),
                                            verdict: self.hosting.verdict.clone(),
                                            comments: drafts.clone(),
                                        }
                                    },
                                ));
                            }
                        });
                        if let Some(file) = self.hosting.file.and_then(|i| detail.files.get(i)) {
                            ui.horizontal(|ui| {
                                ui.label(&file.path);
                                ui.label("New line");
                                ui.add(
                                    egui::DragValue::new(&mut self.hosting.line)
                                        .range(1..=u32::MAX),
                                );
                                let position =
                                    crate::hosting::review_old_line(&file.patch, self.hosting.line);
                                if ui
                                    .add_enabled(
                                        !self.hosting.comment.trim().is_empty()
                                            && drafts.len() < 100
                                            && position.is_ok()
                                            && !self
                                                .preferences
                                                .review_submissions
                                                .contains(&draft_key),
                                        egui::Button::new("Add to Review"),
                                    )
                                    .clicked()
                                {
                                    self.preferences
                                        .review_drafts
                                        .entry(draft_key.clone())
                                        .or_default()
                                        .push(crate::hosting::ReviewComment {
                                            path: file.path.clone(),
                                            old_path: if file.old_path.is_empty() {
                                                file.path.clone()
                                            } else {
                                                file.old_path.clone()
                                            },
                                            line: self.hosting.line,
                                            old_line: position.as_ref().ok().copied().flatten(),
                                            body: std::mem::take(&mut self.hosting.comment),
                                            base_sha: detail.base_sha.clone(),
                                            start_sha: detail.start_sha.clone(),
                                        });
                                    self.save_preferences = true;
                                }
                                if ui
                                    .add_enabled(
                                        position.is_ok() && !self.hosting.comment.trim().is_empty(),
                                        egui::Button::new("Line Comment…"),
                                    )
                                    .on_hover_text(
                                        position
                                            .as_ref()
                                            .err()
                                            .map(String::as_str)
                                            .unwrap_or("发布这条代码评论"),
                                    )
                                    .clicked()
                                {
                                    self.hosting.confirmation = Some((
                                        format!("评论 {}:{}", file.path, self.hosting.line),
                                        HostingAction::Inline {
                                            pull: detail.pull.clone(),
                                            body: self.hosting.comment.clone(),
                                            path: file.path.clone(),
                                            old_path: if file.old_path.is_empty() {
                                                file.path.clone()
                                            } else {
                                                file.old_path.clone()
                                            },
                                            line: self.hosting.line,
                                            old_line: position.as_ref().ok().copied().flatten(),
                                            base_sha: detail.base_sha.clone(),
                                            start_sha: detail.start_sha.clone(),
                                        },
                                    ));
                                }
                            });
                        }
                        if self.preferences.review_submissions.contains(&draft_key) {
                            ui.colored_label(
                                egui::Color32::YELLOW,
                                "上次评审提交未确认。请先检查服务端评论和草稿，避免重复发布。",
                            );
                            ui.horizontal(|ui| {
                                if ui.button("已核对未发布，允许重新提交").clicked() {
                                    self.preferences.review_submissions.remove(&draft_key);
                                    self.save_preferences = true;
                                }
                                if ui.button("已确认发布，清除本地草稿").clicked() {
                                    self.preferences.review_submissions.remove(&draft_key);
                                    self.preferences.review_drafts.remove(&draft_key);
                                    self.save_preferences = true;
                                }
                            });
                        }
                        if !drafts.is_empty() {
                            ui.label(format!(
                                "Pending Review · {} 条本地草稿，绑定当前提交",
                                drafts.len()
                            ));
                            egui::ScrollArea::vertical()
                                .id_salt("pending-review")
                                .max_height(140.0)
                                .show(ui, |ui| {
                                    for (index, draft) in drafts.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            ui.label(format!(
                                                "{}:{}  {}",
                                                draft.path, draft.line, draft.body
                                            ));
                                            if ui
                                                .add_enabled(
                                                    !self
                                                        .preferences
                                                        .review_submissions
                                                        .contains(&draft_key),
                                                    egui::Button::new("Remove").small(),
                                                )
                                                .clicked()
                                            {
                                                if let Some(items) = self
                                                    .preferences
                                                    .review_drafts
                                                    .get_mut(&draft_key)
                                                {
                                                    items.remove(index);
                                                    self.save_preferences = true;
                                                }
                                            }
                                        });
                                    }
                                });
                        }
                        ui.separator();
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_label("Checkout remote")
                                .selected_text(&self.hosting.checkout_remote)
                                .show_ui(ui, |ui| {
                                    if let Some(state) = &self.state {
                                        for remote in &state.remotes {
                                            ui.selectable_value(
                                                &mut self.hosting.checkout_remote,
                                                remote.clone(),
                                                remote,
                                            );
                                        }
                                    }
                                });
                            if ui.button("Checkout Review Branch…").clicked() {
                                let reference = format!(
                                    "refs/{}/{}/head",
                                    if self.hosting.account.provider == Provider::GitHub {
                                        "pull"
                                    } else {
                                        "merge-requests"
                                    },
                                    detail.pull.number
                                );
                                self.confirmation = Some((
                                    format!(
                                        "从 {} 拉取 #{}, 新建 review/{}？",
                                        self.hosting.checkout_remote,
                                        detail.pull.number,
                                        detail.pull.number
                                    ),
                                    Action::Advanced(Advanced::CheckoutReview {
                                        remote: self.hosting.checkout_remote.clone(),
                                        reference,
                                        head: detail.pull.head_sha.clone(),
                                        branch: format!("review/{}", detail.pull.number),
                                    }),
                                ));
                            }
                            if self.hosting.account.provider == Provider::GitLab
                                && ui.button("Rebase Source…").clicked()
                            {
                                self.hosting.confirmation = Some((
                                    "请求 GitLab 变基源分支；完成后需重新刷新、审阅并合并。".into(),
                                    HostingAction::Rebase {
                                        pull: detail.pull.clone(),
                                    },
                                ));
                            }
                        });
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_id_salt("merge-method")
                                .selected_text(&self.hosting.merge_method)
                                .show_ui(ui, |ui| {
                                    for value in ["merge", "squash", "rebase"] {
                                        if self.hosting.account.provider == Provider::GitHub
                                            || value != "rebase"
                                        {
                                            ui.selectable_value(
                                                &mut self.hosting.merge_method,
                                                value.into(),
                                                value,
                                            );
                                        }
                                    }
                                });
                            if ui.button("Merge…").clicked() {
                                self.hosting.confirmation = Some((
                                    format!(
                                        "合并 #{} 至 {}（{}）",
                                        detail.pull.number,
                                        detail.pull.base,
                                        self.hosting.merge_method
                                    ),
                                    HostingAction::Merge {
                                        pull: detail.pull.clone(),
                                        method: self.hosting.merge_method.clone(),
                                    },
                                ));
                            }
                            for (label, open) in [("Close…", false), ("Reopen…", true)] {
                                if ui.button(label).clicked() {
                                    self.hosting.confirmation = Some((
                                        format!("{label} #{}", detail.pull.number),
                                        HostingAction::State {
                                            pull: detail.pull.clone(),
                                            open,
                                        },
                                    ));
                                }
                            }
                        });
                    });
                });
            if !open {
                self.dialog = None;
            }
        }
        if let Some((message, action)) = self.hosting.confirmation.clone() {
            let mut open = true;
            egui::Window::new("Confirm Remote Action")
                .open(&mut open)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "{:?} · {}",
                        self.hosting.account.provider, self.hosting.account.project
                    ));
                    ui.label(&message);
                    match &action {
                        HostingAction::ReviewBatch { body, comments, .. } => {
                            ui.label(body);
                            egui::ScrollArea::vertical()
                                .max_height(280.0)
                                .show(ui, |ui| {
                                    for comment in comments {
                                        ui.label(format!(
                                            "{}:{}\n{}",
                                            comment.path, comment.line, comment.body
                                        ));
                                        ui.separator();
                                    }
                                });
                        }
                        HostingAction::Comment { body, .. }
                        | HostingAction::ThreadReply { body, .. }
                        | HostingAction::Review { body, .. }
                        | HostingAction::Inline { body, .. }
                        | HostingAction::Create { body, .. } => {
                            ui.label(body);
                        }
                        _ => {}
                    }
                    if ui
                        .add_enabled(!self.busy, egui::Button::new("Confirm"))
                        .clicked()
                    {
                        if let HostingAction::ReviewBatch { pull, .. } = &action {
                            self.preferences.review_submissions.insert(
                                crate::hosting::review_draft_key(&self.hosting.account, pull),
                            );
                            self.save_preferences = true;
                            // Flush the attempt marker at the end of this frame
                            // before the worker sends any remote writes next frame.
                            self.followups.push_front((
                                Job::HostingWrite(self.hosting.account.clone(), action),
                                "正在提交到托管服务…",
                            ));
                            ctx.request_repaint();
                        } else {
                            self.submit(
                                Job::HostingWrite(self.hosting.account.clone(), action),
                                "正在提交到托管服务…",
                            );
                        }
                        self.hosting.confirmation = None;
                        self.hosting.create_open = false;
                    }
                    if ui.button("Cancel").clicked() {
                        self.hosting.confirmation = None;
                    }
                });
            if !open {
                self.hosting.confirmation = None;
            }
        }
    }
}
