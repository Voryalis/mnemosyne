use crate::{App, Message, Page, Problem, backend, environment, keyring};
use iced::Task;
use std::path::PathBuf;

impl App {
    pub(super) fn scan_environment(&mut self) -> Task<Message> {
        if self.environment_scanning || self.closing {
            return Task::none();
        }
        self.environment_scanning = true;
        Task::perform(
            environment::discover(self.config.clone()),
            Message::EnvironmentScanned,
        )
    }

    pub(super) fn finish_scan(&mut self, report: environment::Report) -> Task<Message> {
        self.environment_scanning = false;
        if std::mem::take(&mut self.environment_stale) {
            if self.page == Page::Setup {
                self.scan_environment()
            } else {
                Task::none()
            }
        } else {
            self.environment = Some(report);
            Task::none()
        }
    }

    pub(super) fn review_jar(&mut self, path: PathBuf) -> Task<Message> {
        if self
            .environment
            .as_ref()
            .is_some_and(|report| report.jars.contains(&path))
            && let Some(path) = path.to_str()
        {
            self.draft.jar = path.into();
            if self.offer_automatic_routes() {
                self.prepare_automatic_routes();
            } else {
                self.settings_message = Some("Review the backend path before saving.");
            }
            return self.open_page(Page::Settings);
        }
        Task::none()
    }

    pub(super) fn offer_automatic_routes(&self) -> bool {
        !backend::library_routes_configured(&self.config)
            && !backend::library_routes_configured(&self.draft)
    }

    pub(super) fn prepare_automatic_routes(&mut self) {
        self.draft.user = "auto".into();
        self.draft.groups = "auto".into();
        self.settings_message = Some(
            "Review the library settings before saving. Automatic discovery needs a Zotero key.",
        );
    }

    pub(super) fn change_key(&mut self, change: keyring::Change) -> Task<Message> {
        if self.page != Page::Setup || self.keyring_busy {
            return Task::none();
        }
        let key = match change {
            keyring::Change::Store => {
                let key = std::mem::take(&mut self.key_input);
                if !keyring::valid_key(&key) {
                    self.keyring_message = Some(("Enter the alphanumeric Zotero API key.", false));
                    return Task::none();
                }
                key
            }
            keyring::Change::Remove => {
                if !self.confirm_key_removal {
                    self.confirm_key_removal = true;
                    return Task::none();
                }
                self.key_input = String::new();
                String::new()
            }
        };
        self.keyring_busy = true;
        self.confirm_key_removal = false;
        self.keyring_message = None;
        Task::perform(keyring::change(change, key), move |result| {
            Message::KeyringChanged(change, result)
        })
    }

    pub(super) fn finish_key_change(
        &mut self,
        change: keyring::Change,
        result: Result<(), keyring::Error>,
    ) -> Task<Message> {
        self.keyring_busy = false;
        if result.is_ok()
            && matches!(change, keyring::Change::Store)
            && self.problem == Some(Problem::CredentialsUnavailable)
        {
            self.problem = None;
        }
        self.keyring_message = Some(match result {
            Ok(()) => (
                match change {
                    keyring::Change::Store => {
                        "Key saved in Secret Service. Start a new backend session to use it."
                    }
                    keyring::Change::Remove => {
                        "Key removed from Secret Service. Restart the backend to clear its current key."
                    }
                },
                true,
            ),
            Err(error) => (error.description(), false),
        });
        Task::none()
    }
}
