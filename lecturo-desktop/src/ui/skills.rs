//! Skills screen: browse/install from the marketplace, manage installed
//! skills, and run an enabled free skill against the open document.

use std::sync::Arc;

use gpui::{relative, FontWeight};

use super::widgets::FocusableControl;
use super::*;
use crate::reader::{read_epub_text, PdfEngine};

impl DesktopApp {
    pub(super) fn refresh_skills_installed(&mut self) {
        self.installed_skills = self.skills_service.list_installed().unwrap_or_default();
    }

    pub(super) fn refresh_skill_runs(&mut self) {
        let document_id = self
            .selected_doc
            .as_ref()
            .map(|document| document.id.clone());
        self.skill_runs = self
            .skills_service
            .list_runs(document_id.as_deref())
            .unwrap_or_default();
    }

    pub(super) fn refresh_skills_screen(&mut self) {
        self.refresh_skills_installed();
        self.refresh_skill_runs();
    }

    pub(super) fn browse_skills(&mut self, cx: &mut Context<Self>) {
        if self.skills_browsing {
            return;
        }
        let url = self
            .settings_data
            .marketplace_url
            .clone()
            .unwrap_or_default();
        if url.trim().is_empty() {
            self.skills_status = "Set the skills marketplace URL in Settings first.".to_owned();
            cx.notify();
            return;
        }
        self.skills_browsing = true;
        self.skills_status = "Loading the marketplace…".to_owned();
        let skills = Arc::clone(&self.skills_service);
        let tx = self.task_tx.clone();
        let url = url.trim().to_owned();
        std::thread::spawn(move || {
            let result = skills.browse(&url).map_err(|error| format!("{error:#}"));
            let _ = tx.send(TaskMessage::SkillsCatalogDone { result });
        });
        cx.notify();
    }

    pub(super) fn finish_skill_catalog(
        &mut self,
        result: Result<Vec<RemoteSkill>, String>,
        cx: &mut Context<Self>,
    ) {
        self.skills_browsing = false;
        match result {
            Ok(items) => {
                let count = items.len();
                self.skills_catalog = items;
                self.skills_catalog_loaded = true;
                self.skills_status = if count == 0 {
                    "The catalog is empty.".to_owned()
                } else {
                    format!("Found {count} skill(s).")
                };
                self.notify_success(self.skills_status.clone());
                self.refresh_skills_installed();
            }
            Err(error) => {
                self.skills_status =
                    format!("Could not load the catalog: {}", util::user_error(&error));
                self.notify_error(self.skills_status.clone(), Some(error));
            }
        }
        cx.notify();
    }

    pub(super) fn install_skill(&mut self, remote: RemoteSkill, cx: &mut Context<Self>) {
        match self.skills_service.install(&remote) {
            Ok(()) => {
                self.skills_status = format!("Installed “{}”.", remote.name);
                self.notify_success(self.skills_status.clone());
                self.refresh_skills_installed();
            }
            Err(error) => {
                let raw = format!("{error:#}");
                self.skills_status = format!(
                    "Could not install “{}”: {}",
                    remote.name,
                    util::user_error(&raw)
                );
                self.notify_error(self.skills_status.clone(), Some(raw));
            }
        }
        cx.notify();
    }

    pub(super) fn request_uninstall_skill(&mut self, skill_id: &str, cx: &mut Context<Self>) {
        let Some(name) = self
            .installed_skills
            .iter()
            .find(|skill| skill.skill_id == skill_id)
            .map(|skill| skill.name.clone())
        else {
            return;
        };
        self.ask_confirm(
            format!("Uninstall “{name}”?"),
            "The skill is removed from your installed skills. Earlier runs stay in the Skill runs list.",
            "Uninstall skill",
            ConfirmAction::UninstallSkill {
                skill_id: skill_id.to_owned(),
            },
            cx,
        );
    }

    pub(super) fn perform_uninstall_skill(&mut self, skill_id: &str, cx: &mut Context<Self>) {
        let name = self
            .installed_skills
            .iter()
            .find(|skill| skill.skill_id == skill_id)
            .map(|skill| skill.name.clone())
            .unwrap_or_else(|| skill_id.to_owned());
        match self.skills_service.uninstall(skill_id) {
            Ok(()) => {
                self.skills_status = format!("Uninstalled “{name}”.");
                self.notify_success(self.skills_status.clone());
                self.refresh_skills_installed();
            }
            Err(error) => {
                let raw = format!("{error:#}");
                self.skills_status =
                    format!("Could not uninstall “{name}”: {}", util::user_error(&raw));
                self.notify_error(self.skills_status.clone(), Some(raw));
            }
        }
        cx.notify();
    }

    pub(super) fn toggle_skill(&mut self, skill_id: &str, enabled: bool, cx: &mut Context<Self>) {
        match self.skills_service.set_enabled(skill_id, enabled) {
            Ok(()) => {
                self.refresh_skills_installed();
            }
            Err(error) => {
                let raw = format!("{error:#}");
                self.skills_status =
                    format!("Could not update the skill: {}", util::user_error(&raw));
                self.notify_error(self.skills_status.clone(), Some(raw));
            }
        }
        cx.notify();
    }

    pub(super) fn run_skill(&mut self, skill: Skill, cx: &mut Context<Self>) {
        if skill.is_paid() {
            self.skills_status =
                format!("“{}” is a paid skill; it is not runnable yet.", skill.name);
            cx.notify();
            return;
        }
        if !skill.enabled {
            self.skills_status = format!("Enable “{}” before running it.", skill.name);
            cx.notify();
            return;
        }
        let Some(document) = self.selected_doc.clone() else {
            self.skills_status = "Open a document to run a skill.".to_owned();
            cx.notify();
            return;
        };
        if self.skills_busy {
            self.skills_status = "A skill run is already in progress.".to_owned();
            cx.notify();
            return;
        }
        let provider = self.current_provider();
        self.skills_request_id += 1;
        let request_id = self.skills_request_id;
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.skills_cancel = Some(Arc::clone(&cancel));
        self.skills_busy = true;
        self.skills_running = Some(skill.skill_id.clone());
        self.skills_status = format!("Running “{}”…", skill.name);
        let library = Arc::clone(&self.library);
        let skills = Arc::clone(&self.skills_service);
        let tx = self.task_tx.clone();
        let document_for_thread = document.clone();
        let skill_for_thread = skill.clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<String, String> {
                if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                    return Err("Cancelled.".to_owned());
                }
                let bytes = library
                    .read_bytes(&document_for_thread)
                    .map_err(|error| format!("{error:#}"))?;
                let context_text = match document_for_thread.format {
                    DocumentFormat::Pdf => {
                        let engine = PdfEngine::load().map_err(|error| format!("{error:#}"))?;
                        engine
                            .extract_text(&bytes)
                            .map_err(|error| format!("{error:#}"))?
                    }
                    DocumentFormat::Epub => {
                        read_epub_text(&bytes).map_err(|error| format!("{error:#}"))?
                    }
                };
                if context_text.trim().is_empty() {
                    return Err("This document has no extractable text for the skill.".to_owned());
                }
                if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                    return Err("Cancelled.".to_owned());
                }
                skills
                    .run(
                        &document_for_thread,
                        &skill_for_thread,
                        &context_text,
                        &provider,
                    )
                    .map_err(|error| format!("{error:#}"))
            })();
            let _ = tx.send(TaskMessage::SkillRunDone {
                document_id: document_for_thread.id.clone(),
                skill_id: skill_for_thread.skill_id.clone(),
                skill_name: skill_for_thread.name.clone(),
                request_id,
                result,
            });
        });
        cx.notify();
    }

    pub(super) fn finish_skill_run(
        &mut self,
        document_id: &str,
        _skill_id: &str,
        skill_name: &str,
        request_id: u64,
        result: Result<String, String>,
        cx: &mut Context<Self>,
    ) {
        if request_id != self.skills_request_id {
            return;
        }
        self.skills_busy = false;
        self.skills_running = None;
        self.skills_cancel = None;
        let current = self
            .selected_doc
            .as_ref()
            .is_some_and(|document| document.id == document_id);
        if current {
            match result {
                Ok(conversation_id) => {
                    self.refresh_skill_runs();
                    self.skills_status = format!(
                        "“{skill_name}” finished. The result was opened in the chat panel."
                    );
                    self.notify_success(self.skills_status.clone());
                    if let Some(conversation) = self
                        .chat
                        .chats()
                        .get_conversation(&conversation_id)
                        .ok()
                        .flatten()
                    {
                        self.panel_open = true;
                        self.open_conversation_in_panel(conversation);
                        self.refresh_chat_lists();
                    }
                }
                Err(error) => {
                    self.refresh_skill_runs();
                    self.skills_status =
                        format!("“{skill_name}” failed: {}", util::user_error(&error));
                    self.notify_error(self.skills_status.clone(), Some(error));
                }
            }
            self.refresh_skills_installed();
        }
        cx.notify();
    }

    /// Stops a skill run: the worker checks the flag around its long steps and
    /// any result that still arrives is ignored by request id.
    pub(super) fn cancel_skill_run(&mut self, cx: &mut Context<Self>) {
        if !self.skills_busy {
            return;
        }
        if let Some(cancel) = self.skills_cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.skills_request_id += 1;
        self.skills_busy = false;
        self.skills_running = None;
        self.skills_status = "Skill run cancelled.".to_owned();
        self.notify_info("Skill run cancelled.");
        self.refresh_skill_runs();
        cx.notify();
    }

    pub(super) fn render_skills(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let look = self.look();
        let marketplace_url = self
            .settings_data
            .marketplace_url
            .clone()
            .unwrap_or_default();
        let current_doc_title = self
            .selected_doc
            .as_ref()
            .map(|document| document.title.clone());
        let mut screen = div()
            .id("skills-screen")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .child(self.screen_header(
                "Skills",
                "Install document-level skills from the marketplace and run them against the open document.",
                "skills-chat-toggle",
                cx,
            ));
        if !self.skills_status.is_empty() {
            screen = screen.child(div().px(px(28.0)).pb(px(10.0)).child(widgets::notice(
                &self.skills_status,
                util::looks_like_error(&self.skills_status),
                look,
            )));
        }
        let mut column = div().flex().flex_col().gap_4().w_full().max_w(px(920.0));

        // Marketplace card.
        let browse_handle = self.focus_handle_for("skills-browse", cx);
        let has_url = !marketplace_url.trim().is_empty();
        let browse_button = if has_url && !self.skills_browsing {
            widgets::primary_button("skills-browse", "Browse catalog").on_click(cx.listener(
                |this, _, _, cx| {
                    this.browse_skills(cx);
                },
            ))
        } else {
            widgets::disabled_button(
                "skills-browse",
                if self.skills_browsing {
                    "Loading…"
                } else {
                    "Browse catalog"
                },
            )
        };
        let mut marketplace = widgets::card(look).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Marketplace"),
                )
                .child(browse_button.control_focus(
                    &browse_handle,
                    if self.skills_browsing {
                        "Loading the skills marketplace"
                    } else if !has_url {
                        "Add a marketplace URL in Settings to browse skills"
                    } else {
                        "Browse the skills marketplace"
                    },
                    Role::Button,
                )),
        );
        if !has_url {
            let settings_handle = self.focus_handle_for("skills-open-settings", cx);
            marketplace = marketplace
                .child(widgets::meta(
                    "No marketplace URL is set. Add one under Settings → Advanced settings → Skills marketplace.",
                ))
                .child(
                    widgets::ghost_button("skills-open-settings", "Open Settings")
                        .control_focus(
                            &settings_handle,
                            "Open Settings to add a marketplace URL",
                            Role::Button,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.go_to(Screen::Settings, cx);
                        })),
                );
        } else {
            marketplace = marketplace.child(widgets::meta(format!("Catalog: {marketplace_url}")));
        }
        if !self.skills_catalog.is_empty() {
            let mut list = div().flex().flex_col().gap_2();
            for (index, remote) in self.skills_catalog.iter().enumerate() {
                let installed = self
                    .installed_skills
                    .iter()
                    .any(|skill| skill.skill_id == remote.skill_id);
                let paid = remote.is_paid();
                let remote_for_click = remote.clone();
                let install_handle = self.focus_handle_for(&format!("skill-install:{index}"), cx);
                let mut row = widgets::vellum_row(look)
                    .id(SharedString::from(format!("skill-catalog-{index}")))
                    .p_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .min_w(px(0.0))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(remote.name.clone()),
                            )
                            .child(widgets::meta(format!(
                                "{} · {}",
                                remote.meta(),
                                remote.description
                            ))),
                    )
                    .child(widgets::badge(
                        if paid {
                            remote
                                .price
                                .clone()
                                .filter(|price| !price.trim().is_empty())
                                .unwrap_or_else(|| "Paid".to_owned())
                        } else {
                            "Free".to_owned()
                        },
                        if paid {
                            theme::ERROR_CONTAINER
                        } else {
                            theme::SURFACE_HIGH
                        },
                        if paid {
                            theme::ON_ERROR_CONTAINER
                        } else {
                            theme::ON_SURFACE_VARIANT
                        },
                    ));
                if installed {
                    row = row.child(widgets::badge(
                        "Installed",
                        theme::PRIMARY_CONTAINER,
                        theme::ON_PRIMARY_CONTAINER,
                    ));
                } else {
                    row = row.child(
                        widgets::primary_button(
                            SharedString::from(format!("skill-install-{index}")),
                            "Install",
                        )
                        .control_focus(
                            &install_handle,
                            format!("Install {}", remote.name),
                            Role::Button,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.install_skill(remote_for_click.clone(), cx);
                        })),
                    );
                }
                list = list.child(row);
            }
            marketplace = marketplace.child(list);
        } else if self.skills_catalog_loaded {
            marketplace = marketplace.child(widgets::meta("The catalog is empty."));
        }
        column = column.child(marketplace);

        // Installed card.
        let mut installed_card = widgets::card(look).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Installed skills"),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(widgets::meta(format!(
                            "{} installed",
                            self.installed_skills.len()
                        )))
                        .when(self.skills_busy, |this| {
                            let handle = self.focus_handle_for("skills-cancel", cx);
                            this.child(
                                widgets::danger_button("skills-cancel", "Stop run")
                                    .control_focus(
                                        &handle,
                                        "Cancel the running skill",
                                        Role::Button,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cancel_skill_run(cx);
                                    })),
                            )
                        }),
                ),
        );
        match &current_doc_title {
            Some(title) => {
                installed_card =
                    installed_card.child(widgets::meta(format!("Runs against: {title}")));
            }
            None => {
                installed_card = installed_card.child(widgets::meta(
                    "Open a document in the reader to run an installed skill against it.",
                ));
            }
        }
        if self.installed_skills.is_empty() {
            installed_card = installed_card.child(widgets::meta(
                "No skills installed yet. Browse the marketplace above.",
            ));
        } else {
            for (index, skill) in self.installed_skills.iter().enumerate() {
                let paid = skill.is_paid();
                let skill_for_toggle = skill.clone();
                let skill_for_run = skill.clone();
                let skill_id_for_delete = skill.skill_id.clone();
                let toggle_handle = self.focus_handle_for(&format!("skill-toggle:{index}"), cx);
                let run_handle = self.focus_handle_for(&format!("skill-run:{index}"), cx);
                let delete_handle = self.focus_handle_for(&format!("skill-delete:{index}"), cx);
                let running = self.skills_running.as_deref() == Some(skill.skill_id.as_str());
                let runnable =
                    !paid && skill.enabled && current_doc_title.is_some() && !self.skills_busy;
                let run_reason = if paid {
                    "Paid skills aren't runnable in this version."
                } else if !skill.enabled {
                    "Enable this skill to run it."
                } else if current_doc_title.is_none() {
                    "Open a document in the reader to run this skill."
                } else if running {
                    "This skill is running — press Stop run to cancel."
                } else if self.skills_busy {
                    "Another skill run is in progress."
                } else {
                    ""
                };
                let run_button = if runnable {
                    widgets::primary_button(SharedString::from(format!("skill-run-{index}")), "Run")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.run_skill(skill_for_run.clone(), cx);
                        }))
                } else {
                    widgets::disabled_button(
                        SharedString::from(format!("skill-run-{index}")),
                        if running { "Running…" } else { "Run" },
                    )
                };
                let row = widgets::vellum_row(look)
                    .id(SharedString::from(format!("skill-installed-{index}")))
                    .p_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .min_w(px(0.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(skill.name.clone()),
                                    )
                                    .when(paid, |this| {
                                        this.child(widgets::badge(
                                            "Paid",
                                            theme::ERROR_CONTAINER,
                                            theme::ON_ERROR_CONTAINER,
                                        ))
                                    }),
                            )
                            .child(widgets::meta(format!(
                                "{} · {}",
                                [skill.author.as_str(), skill.version.as_str()]
                                    .into_iter()
                                    .filter(|part| !part.is_empty())
                                    .collect::<Vec<_>>()
                                    .join(" · "),
                                skill.description
                            )))
                            .when(!run_reason.is_empty(), |this| {
                                this.child(widgets::meta(run_reason))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(rgb(theme::ON_SURFACE_VARIANT))
                                    .child(if skill.enabled { "Enabled" } else { "Disabled" }),
                            )
                            .child(
                                widgets::switch(
                                    SharedString::from(format!("skill-toggle-{index}")),
                                    skill.enabled,
                                    look,
                                )
                                .control_focus(
                                    &toggle_handle,
                                    format!("Enable {}", skill.name),
                                    Role::Switch,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.toggle_skill(
                                            &skill_for_toggle.skill_id,
                                            !skill_for_toggle.enabled,
                                            cx,
                                        );
                                    },
                                )),
                            ),
                    )
                    .child(run_button.control_focus(
                        &run_handle,
                        if run_reason.is_empty() {
                            format!("Run {}", skill.name)
                        } else {
                            run_reason.to_owned()
                        },
                        Role::Button,
                    ))
                    .child(
                        widgets::ghost_danger_button(
                            SharedString::from(format!("skill-delete-{index}")),
                            "Uninstall",
                        )
                        .control_focus(
                            &delete_handle,
                            format!("Uninstall {}", skill.name),
                            Role::Button,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.request_uninstall_skill(&skill_id_for_delete, cx);
                        })),
                    );
                installed_card = installed_card.child(row);
            }
        }
        column = column.child(installed_card);

        // Runs card.
        let mut runs_card = widgets::card(look).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Skill runs"),
                )
                .child(widgets::meta(match &current_doc_title {
                    Some(title) => title.clone(),
                    None => "All documents".to_owned(),
                })),
        );
        if self.skill_runs.is_empty() {
            runs_card = runs_card.child(widgets::meta("No skill runs yet."));
        } else {
            for (index, run) in self.skill_runs.iter().enumerate() {
                let status_bg = match run.status {
                    crate::models::RunStatus::Done => theme::PRIMARY_CONTAINER,
                    crate::models::RunStatus::Failed => theme::ERROR_CONTAINER,
                    crate::models::RunStatus::Running => theme::SECONDARY_CONTAINER,
                };
                let status_fg = match run.status {
                    crate::models::RunStatus::Done => theme::ON_PRIMARY_CONTAINER,
                    crate::models::RunStatus::Failed => theme::ON_ERROR_CONTAINER,
                    crate::models::RunStatus::Running => theme::ON_SECONDARY_CONTAINER,
                };
                let detail = if run.status == crate::models::RunStatus::Failed {
                    util::user_error(&run.error)
                } else if run.status == crate::models::RunStatus::Running {
                    "In progress…".to_owned()
                } else {
                    util::preview(&run.result, 220)
                };
                runs_card = runs_card.child(
                    widgets::vellum_row(look)
                        .id(SharedString::from(format!("skill-run-{index}")))
                        .flex_col()
                        .items_start()
                        .gap_1()
                        .p_3()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(run.skill_name.clone()),
                                )
                                .child(widgets::badge(run.status.label(), status_bg, status_fg))
                                .child(widgets::meta(util::date_label(run.created_at))),
                        )
                        .child(
                            div()
                                .text_size(px(13.0))
                                .line_height(relative(1.4))
                                .text_color(rgb(theme::ON_SURFACE_VARIANT))
                                .child(detail),
                        ),
                );
            }
        }
        column = column.child(runs_card);

        screen.child(
            div()
                .id("skills-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .px(px(28.0))
                .pb(px(24.0))
                .child(column),
        )
    }
}
