use crate::{App, Config, Field, Message, Page, PendingSave, Preference, Problem, SaveKind};
use iced::Task;
use std::io::ErrorKind;

impl App {
    pub(super) fn edit(&mut self, field: Field, value: String) -> Task<Message> {
        *match field {
            Field::Jar => &mut self.draft.jar,
            Field::User => &mut self.draft.user,
            Field::Groups => &mut self.draft.groups,
            Field::Proxy => &mut self.draft.proxy,
            Field::Maintenance => &mut self.draft.maintenance_dir,
        } = value;
        Task::none()
    }

    pub(super) fn choose_theme(&mut self, preference: Preference) -> Task<Message> {
        self.config.theme = preference;
        self.draft.theme = preference;
        self.persist(self.config.clone(), SaveKind::Appearance)
    }

    pub(super) fn save_settings(&mut self) -> Task<Message> {
        self.launch_pending = false;
        if let Err(message) = self.draft.validate() {
            self.settings_message = Some(message);
            return Task::none();
        }
        self.persist(self.draft.clone(), SaveKind::Settings)
    }

    pub(super) fn approve_bundle(&mut self) -> Task<Message> {
        let Some(path) = self.proposed_bundle() else {
            return Task::none();
        };
        let snapshot = Config {
            jar: path.to_owned(),
            user: "auto".into(),
            groups: "auto".into(),
            ..self.config.clone()
        };
        if let Err(message) = snapshot.validate() {
            self.settings_message = Some(message);
            return Task::none();
        }
        self.settings_message = None;
        self.persist(snapshot, SaveKind::Bundle)
    }

    fn persist(&mut self, snapshot: Config, kind: SaveKind) -> Task<Message> {
        let approve_backend = kind != SaveKind::Appearance;
        let Some(path) = self.config_path.clone() else {
            if approve_backend {
                self.settings_message = Some("No private configuration directory is available.");
            } else {
                self.appearance_error = true;
            }
            return Task::none();
        };
        if self.saving.is_some() {
            if approve_backend {
                self.queued_save = Some(snapshot);
            } else {
                self.theme_pending = true;
            }
            return Task::none();
        }
        self.saving = Some(PendingSave {
            kind,
            snapshot: snapshot.clone(),
        });
        if approve_backend {
            self.settings_message = Some("Saving backend settings…");
        }
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    if approve_backend {
                        snapshot.save_backend(&path)
                    } else {
                        Config::save_theme(&path, snapshot.theme)
                    }
                    .map_err(|error| error.kind())
                })
                .await
                .unwrap_or(Err(ErrorKind::Other))
            },
            Message::Saved,
        )
    }

    pub(super) fn finish_save(&mut self, result: Result<(), ErrorKind>) -> Task<Message> {
        let Some(PendingSave { kind, mut snapshot }) = self.saving.take() else {
            return Task::none();
        };
        let approve_backend = kind != SaveKind::Appearance;
        let success = result.is_ok();
        let latest_theme = self.config.theme;
        if !approve_backend {
            self.appearance_error = !success;
        }
        let mut probe = Task::none();
        let mut scan = Task::none();
        if approve_backend {
            self.settings_message = Some(match result {
                Ok(()) => "Backend settings saved.",
                Err(ErrorKind::TimedOut) => {
                    "Another window has locked the settings file. Try saving again."
                }
                Err(ErrorKind::InvalidData) => {
                    "Backend settings could not be saved. Repair the existing settings file first."
                }
                Err(ErrorKind::PermissionDenied) => {
                    "Backend settings could not be saved. Check settings file and directory permissions."
                }
                Err(_) => {
                    "Backend settings could not be saved. Check the configuration directory and available storage."
                }
            });
            if success {
                snapshot.theme = latest_theme;
                snapshot.chatgpt = self.config.chatgpt;
                if kind == SaveKind::Bundle
                    && self.draft.jar.is_empty()
                    && self.draft.user.is_empty()
                    && self.draft.groups.is_empty()
                    && self.draft.proxy == self.config.proxy
                    && self.draft.maintenance_dir == self.config.maintenance_dir
                    && self.draft.manual_start == self.config.manual_start
                {
                    self.draft = snapshot.clone();
                }
                self.config = snapshot;
                if matches!(
                    self.problem,
                    Some(Problem::Settings | Problem::RoutesMissing)
                ) {
                    self.problem = None;
                }
                self.jar_present = None;
                probe = self.probe();
                self.environment = None;
                if self.environment_scanning {
                    self.environment_stale = true;
                } else if self.page == Page::Setup {
                    scan = self.scan_environment();
                }
            }
        }
        let save = if let Some(mut queued) = self.queued_save.take() {
            queued.theme = latest_theme;
            self.persist(queued, SaveKind::Settings)
        } else if std::mem::take(&mut self.theme_pending)
            || (approve_backend && success && self.appearance_error)
        {
            // Write the current appearance separately from backend approval.
            self.persist(self.config.clone(), SaveKind::Appearance)
        } else {
            Task::none()
        };
        Task::batch([probe, scan, save])
    }

    // A one-click approval is only offered for a fresh, unambiguous setup.
    // In particular, never infer approval from a JAR in the working directory.
    pub(super) fn proposed_bundle(&self) -> Option<&str> {
        if self.jar_present != Some(false)
            || self.probing
            || self.client.is_some()
            || self.activity.is_some()
            || !self.config.jar.is_empty()
            || !self.draft.jar.is_empty()
            || !self.offer_automatic_routes()
            || self.config.proxy != self.draft.proxy
            || self.config.maintenance_dir != self.draft.maintenance_dir
            || self.config.manual_start != self.draft.manual_start
            || std::env::var_os("MNEMOSYNE_BACKEND_JAR").is_some_and(|s| !s.is_empty())
        {
            return None;
        }
        let path = self.packaged_jar.as_deref()?;
        path.is_absolute().then(|| path.to_str()).flatten()
    }
}
