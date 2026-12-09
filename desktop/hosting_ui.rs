use super::*;

pub(super) struct HostingUi {
    pub account: Account,
    token: String,
    pub account_message: String,
    pub pulls: Vec<Pull>,
    pub detail: Option<PullDetail>,
    pub comment: String,
    pub accounts_open: bool,
    pub create_open: bool,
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
    pub confirmation: Option<(String, HostingAction)>,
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
            tr("正在加载 Pull Requests…"),
        );
    }
    pub(super) fn pulls_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button(tr("Accounts…")).clicked() {
                self.hosting.accounts_open = true;
            }
            ui.label(&self.hosting.account.project);
            egui::ComboBox::from_id_salt("pull-state")
                .selected_text(tr(&self.hosting.filter))
                .show_ui(ui, |ui| {
                    for state in ["open", "closed", "all"] {
                        if ui
                            .selectable_value(&mut self.hosting.filter, state.into(), tr(state))
                            .changed()
                        {
                            self.hosting.page = 1;
                            self.load_pulls();
                        }
                    }
                });
            if ui.button(tr("Refresh")).clicked() {
                self.load_pulls();
            }
            if ui.button(tr("New Pull Request…")).clicked() {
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
                .add_enabled(self.hosting.page > 1, egui::Button::new(tr("Previous")))
                .clicked()
            {
                self.hosting.page -= 1;
                self.load_pulls();
            }
            ui.label(tf("Page {0}", &[("0", format!("{}", self.hosting.page))]));
            if ui
                .add_enabled(
                    self.hosting.pulls.len() == 50,
                    egui::Button::new(tr("Next")),
                )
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
                        ui.label(tr("配置账号及仓库后，点击 Refresh。"));
                    }
                });
                if let Some(number) = selected {
                    self.submit(
                        Job::Pull(self.hosting.account.clone(), number),
                        tr("正在读取评审详情…"),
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
                        ui.label(tf("Checks: {0}", &[("0", format!("{}", detail.checks))]));
                    }
                    if !detail.review_status.is_empty() {
                        ui.label(&detail.review_status);
                    }
                    if ui.button(tr("Review…")).clicked() {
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
            let mut close = false;
            egui::Window::new(tr("Accounts — GitHub / GitLab"))
                .id(egui::Id::new("accounts-dialog"))
                .open(&mut open)
                .collapsible(false)
                .default_width(580.0)
                .min_width(520.0)
                .default_pos(ctx.content_rect().center() - egui::vec2(290.0, 240.0))
                .show(ctx, |ui| {
                    if self.busy || self.hosting.confirmation.is_some() {
                        ui.disable();
                    }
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
                    ui.add_space(12.0);
                    form_ui::field(
                        ui,
                        "Account username",
                        "",
                        &mut self.hosting.account.username,
                    );
                    form_ui::field(
                        ui,
                        "API URL",
                        "https://api.github.com",
                        &mut self.hosting.account.api_url,
                    );
                    form_ui::field(
                        ui,
                        "Repository",
                        "owner/repository",
                        &mut self.hosting.account.project,
                    );
                    form_ui::field_with_password(
                        ui,
                        "Access token",
                        tr("使用已保存的令牌，或输入新令牌"),
                        &mut self.hosting.token,
                        true,
                    );
                    ui.label(
                        RichText::new(tr(
                            "令牌保存在 Windows 凭据管理器，项目配置仅保存服务地址与仓库。",
                        ))
                        .small()
                        .color(MUTED),
                    );
                    if !self.hosting.account_message.is_empty() {
                        ui.label(&self.hosting.account_message);
                    }
                    let valid = !self.hosting.account.username.trim().is_empty()
                        && !self.hosting.account.project.trim().is_empty()
                        && url::Url::parse(&self.hosting.account.api_url)
                            .is_ok_and(|url| url.scheme() == "https" && url.host_str().is_some());
                    if !valid {
                        ui.label(
                            RichText::new(tr("请填写账号、有效的 HTTPS 服务地址和仓库路径。"))
                                .small()
                                .color(MUTED),
                        );
                    }
                    ui.add_enabled_ui(!self.busy, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(valid, egui::Button::new(tr("Save Repository")))
                                .clicked()
                            {
                                if let Some(root) = self.root() {
                                    self.preferences
                                        .accounts
                                        .insert(root, self.hosting.account.clone());
                                }
                                self.hosting.account_message = tr("仓库设置已保存。").into();
                                self.save_preferences = true;
                            }
                            if ui.button(tr("Remove Saved Token")).clicked() {
                                self.hosting.account_message =
                                    crate::hosting::forget_token(&self.hosting.account)
                                        .map(|_| tr("已移除该服务的应用凭据。").into())
                                        .unwrap_or_else(|e| e);
                            }
                        });
                    });
                    match form_ui::footer(ui, "Verify and Save", valid && !self.busy) {
                        form_ui::FormAction::Submit => {
                            let token = std::mem::take(&mut self.hosting.token);
                            self.submit(
                                Job::Account(self.hosting.account.clone(), token),
                                tr("正在验证账号…"),
                            );
                        }
                        form_ui::FormAction::Cancel => close = true,
                        form_ui::FormAction::None => {}
                    }
                });
            self.hosting.accounts_open = open && !close;
        }
        if self.hosting.create_open {
            let mut open = true;
            let mut close = false;
            egui::Window::new(tr("Create Pull / Merge Request"))
                .id(egui::Id::new("create-pull-dialog"))
                .open(&mut open)
                .collapsible(false)
                .default_width(560.0)
                .min_width(520.0)
                .default_pos(ctx.content_rect().center() - egui::vec2(280.0, 270.0))
                .show(ctx, |ui| {
                    if self.busy || self.hosting.confirmation.is_some() {
                        ui.disable();
                    }
                    for (label, value) in [
                        ("Title", &mut self.hosting.title),
                        ("Source branch", &mut self.hosting.head),
                        ("Target branch", &mut self.hosting.base),
                    ] {
                        form_ui::field(ui, label, "", value);
                    }
                    ui.label(tr("Description"));
                    ui.add(
                        egui::TextEdit::multiline(&mut self.hosting.comment)
                            .desired_width(f32::INFINITY)
                            .margin(egui::vec2(9.0, 8.0))
                            .desired_rows(5),
                    );
                    let valid = !self.hosting.title.trim().is_empty()
                        && !self.hosting.head.trim().is_empty()
                        && !self.hosting.base.trim().is_empty()
                        && self.hosting.head.trim() != self.hosting.base.trim();
                    if !valid {
                        ui.label(
                            RichText::new(tr("请输入标题，并选择不同的源分支和目标分支。"))
                                .small()
                                .color(MUTED),
                        );
                    }
                    let action = form_ui::footer(ui, "Create…", valid && !self.busy);
                    close = action == form_ui::FormAction::Cancel;
                    if action == form_ui::FormAction::Submit {
                        self.hosting.confirmation = Some((
                            tf(
                                "创建请求：{0}\n{1} → {2}",
                                &[
                                    ("0", format!("{}", self.hosting.title)),
                                    ("1", format!("{}", self.hosting.head)),
                                    ("2", format!("{}", self.hosting.base)),
                                ],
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
            self.hosting.create_open = open && !close;
        }
        if self.dialog.as_deref() == Some("Review Pull Request") {
            let mut open = true;
            egui::Window::new(tr("Review Pull Request"))
                .id(egui::Id::new("review-dialog"))
                .open(&mut open)
                .collapsible(false)
                .default_width(820.0)
                .min_width(650.0)
                .max_height((ctx.content_rect().height() - 100.0).max(400.0))
                .vscroll(true)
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
                                        if ui.button(tr("Reply using message below…")).clicked() {
                                            self.hosting.confirmation = Some((
                                                tf(
                                                    "回复 {0} 的讨论",
                                                    &[("0", format!("{}", discussion.path))],
                                                ),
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
                                                tr("Unresolve…")
                                            } else {
                                                tr("Resolve…")
                                            })
                                            .clicked()
                                        {
                                            self.hosting.confirmation = Some((
                                                tf(
                                                    "{0}讨论：{1}",
                                                    &[
                                                        (
                                                            "0",
                                                            format!(
                                                                "{}",
                                                                if discussion.resolved {
                                                                    tr("重新打开")
                                                                } else {
                                                                    tr("解决")
                                                                }
                                                            ),
                                                        ),
                                                        ("1", format!("{}", discussion.path)),
                                                    ],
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
                            if ui.button(tr("Comment…")).clicked() {
                                self.hosting.confirmation = Some((
                                    tr("发布评论").into(),
                                    HostingAction::Comment {
                                        pull: detail.pull.clone(),
                                        body: self.hosting.comment.clone(),
                                    },
                                ));
                            }
                            egui::ComboBox::from_id_salt("verdict")
                                .selected_text(tr(&self.hosting.verdict))
                                .show_ui(ui, |ui| {
                                    for value in ["COMMENT", "APPROVE", "REQUEST_CHANGES"] {
                                        ui.selectable_value(
                                            &mut self.hosting.verdict,
                                            value.into(),
                                            tr(value),
                                        );
                                    }
                                });
                            if ui
                                .add_enabled(
                                    !self.preferences.review_submissions.contains(&draft_key),
                                    egui::Button::new(tr("Submit Review…")),
                                )
                                .clicked()
                            {
                                self.hosting.confirmation = Some((
                                    tf(
                                        "提交评审：{0}",
                                        &[("0", format!("{}", tr(&self.hosting.verdict)))],
                                    ),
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
                                ui.label(tr("New line"));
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
                                        egui::Button::new(tr("Add to Review")),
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
                                        egui::Button::new(tr("Line Comment…")),
                                    )
                                    .on_hover_text(
                                        position
                                            .as_ref()
                                            .err()
                                            .map(String::as_str)
                                            .unwrap_or(tr("发布这条代码评论")),
                                    )
                                    .clicked()
                                {
                                    self.hosting.confirmation = Some((
                                        tf(
                                            "评论 {0}:{1}",
                                            &[
                                                ("0", format!("{}", file.path)),
                                                ("1", format!("{}", self.hosting.line)),
                                            ],
                                        ),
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
                                tr("上次评审提交未确认。请先检查服务端评论和草稿，避免重复发布。"),
                            );
                            ui.horizontal(|ui| {
                                if ui.button(tr("已核对未发布，允许重新提交")).clicked()
                                {
                                    self.preferences.review_submissions.remove(&draft_key);
                                    self.save_preferences = true;
                                }
                                if ui.button(tr("已确认发布，清除本地草稿")).clicked() {
                                    self.preferences.review_submissions.remove(&draft_key);
                                    self.preferences.review_drafts.remove(&draft_key);
                                    self.save_preferences = true;
                                }
                            });
                        }
                        if !drafts.is_empty() {
                            ui.label(tf(
                                "Pending Review · {0} 条本地草稿，绑定当前提交",
                                &[("0", format!("{}", drafts.len()))],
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
                                                    egui::Button::new(tr("Remove")).small(),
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
                            egui::ComboBox::from_label(tr("Checkout remote"))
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
                            if ui.button(tr("Checkout Review Branch…")).clicked() {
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
                                    tf(
                                        "从 {0} 拉取 #{1}, 新建 review/{2}？",
                                        &[
                                            ("0", format!("{}", self.hosting.checkout_remote)),
                                            ("1", format!("{}", detail.pull.number)),
                                            ("2", format!("{}", detail.pull.number)),
                                        ],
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
                                && ui.button(tr("Rebase Source…")).clicked()
                            {
                                self.hosting.confirmation = Some((
                                    tr("请求 GitLab 变基源分支；完成后需重新刷新、审阅并合并。")
                                        .into(),
                                    HostingAction::Rebase {
                                        pull: detail.pull.clone(),
                                    },
                                ));
                            }
                        });
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_id_salt("merge-method")
                                .selected_text(tr(&self.hosting.merge_method))
                                .show_ui(ui, |ui| {
                                    for value in ["merge", "squash", "rebase"] {
                                        if self.hosting.account.provider == Provider::GitHub
                                            || value != "rebase"
                                        {
                                            ui.selectable_value(
                                                &mut self.hosting.merge_method,
                                                value.into(),
                                                tr(value),
                                            );
                                        }
                                    }
                                });
                            if ui.button(tr("Merge…")).clicked() {
                                self.hosting.confirmation = Some((
                                    tf(
                                        "合并 #{0} 至 {1}（{2}）",
                                        &[
                                            ("0", format!("{}", detail.pull.number)),
                                            ("1", format!("{}", detail.pull.base)),
                                            ("2", format!("{}", tr(&self.hosting.merge_method))),
                                        ],
                                    ),
                                    HostingAction::Merge {
                                        pull: detail.pull.clone(),
                                        method: self.hosting.merge_method.clone(),
                                    },
                                ));
                            }
                            for (label, open) in [("Close…", false), ("Reopen…", true)] {
                                if ui.button(tr(label)).clicked() {
                                    self.hosting.confirmation = Some((
                                        format!("{} #{}", tr(label), detail.pull.number),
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
            egui::Modal::new(egui::Id::new("confirm-hosting-operation")).show(ctx, |ui| {
                ui.set_width(580.0);
                ui.heading(tr("Confirm Remote Action"));
                ui.add_space(12.0);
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
                let decision = form_ui::footer(ui, "Confirm", !self.busy);
                if decision == form_ui::FormAction::Submit {
                    if let HostingAction::ReviewBatch { pull, .. } = &action {
                        self.preferences.review_submissions.insert(
                            crate::hosting::review_draft_key(&self.hosting.account, pull),
                        );
                        self.save_preferences = true;
                        // Flush the attempt marker at the end of this frame
                        // before the worker sends any remote writes next frame.
                        self.followups.push_front((
                            Job::HostingWrite(self.hosting.account.clone(), action),
                            tr("正在提交到托管服务…"),
                        ));
                        ctx.request_repaint();
                    } else {
                        self.submit(
                            Job::HostingWrite(self.hosting.account.clone(), action),
                            tr("正在提交到托管服务…"),
                        );
                    }
                    self.hosting.confirmation = None;
                    self.hosting.create_open = false;
                }
                if decision == form_ui::FormAction::Cancel {
                    self.hosting.confirmation = None;
                }
            });
        }
    }
}
