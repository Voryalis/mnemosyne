use crate::{Activity, App, Client, Discovery, Message, Page, Problem, backend};
use iced::Task;
use tokio::sync::oneshot;

impl App {
    fn record(&mut self, problem: Problem) {
        tracing::warn!(diagnostic = ?problem, "Desktop operation reported a problem");
        self.problem = Some(problem);
    }

    pub(super) fn probe(&mut self) -> Task<Message> {
        if self.probing {
            self.probe_pending = true;
            return Task::none();
        }
        self.probing = true;
        let config = self.config.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || backend::jar_path(&config).is_some())
                    .await
                    .unwrap_or(false)
            },
            Message::Probed,
        )
    }

    pub(super) fn finish_probe(&mut self, present: bool) -> Task<Message> {
        self.probing = false;
        // Only the first probe can consume launch intent, including when a rescan is queued.
        let launch = std::mem::take(&mut self.launch_pending);
        if std::mem::take(&mut self.probe_pending) {
            return self.probe();
        }
        self.jar_present = Some(present);
        if present && self.problem == Some(Problem::JarMissing) {
            self.problem = None;
        }
        if launch && present && self.client.is_none() {
            return self.connect();
        }
        Task::none()
    }

    pub(super) fn needs_setup(&self) -> bool {
        self.activity.is_none()
            && self.client.is_none()
            && (self.jar_present == Some(false)
                || !backend::library_routes_configured(&self.config))
    }

    pub(super) fn can_start(&self) -> bool {
        self.saving.is_none() && !self.keyring_busy && !self.tunnel.saving
    }

    pub(super) fn cancel_operation(&mut self) {
        self.check_after_start = false;
        if let Some(sender) = self.cancel.take() {
            let _ = sender.send(());
        }
    }

    pub(super) fn stop(&mut self) -> Task<Message> {
        let Some(client) = self.client.take() else {
            return Task::none();
        };
        self.tunnel.stop();
        self.activity = Some(Activity::Stopping);
        Task::perform(client.stop(), |()| Message::Stopped)
    }

    pub(super) fn connect(&mut self) -> Task<Message> {
        if self.activity.is_some() || self.closing {
            return Task::none();
        }
        if self.client.is_some() {
            return self.discover();
        }
        if self.needs_setup() || !self.can_start() || self.jar_present != Some(true) {
            return Task::none();
        }
        self.check_after_start = true;
        self.start_stop()
    }

    pub(super) fn start_stop(&mut self) -> Task<Message> {
        if self.cancel.is_some() {
            self.cancel_operation();
            return Task::none();
        }
        if self.activity.is_some() || self.closing {
            return Task::none();
        }
        self.launch_pending = false;
        if self.client.is_some() {
            self.stop()
        } else if self.needs_setup() {
            self.open_page(Page::Setup)
        } else if self.can_start() {
            self.activity = Some(Activity::Starting);
            self.problem = None;
            let (sender, receiver) = oneshot::channel();
            self.cancel = Some(sender);
            let config = self.config.clone();
            let path = self.config_path.clone();
            Task::perform(backend::start(config, path, receiver), Message::Started)
        } else {
            Task::none()
        }
    }

    pub(super) fn finish_start(&mut self, result: Result<Client, Problem>) -> Task<Message> {
        self.cancel = None;
        self.activity = None;
        let check = std::mem::take(&mut self.check_after_start);
        match result {
            Ok(client) => {
                self.client = Some(client);
                if check && !self.closing {
                    return self.discover();
                }
            }
            Err(Problem::Canceled) => {}
            Err(Problem::JarMissing) => {
                self.packaged_jar = None;
                self.jar_present = Some(false);
                self.environment = None;
                self.record(Problem::JarMissing);
            }
            Err(problem) => self.record(problem),
        }
        Task::none()
    }

    pub(super) fn discover(&mut self) -> Task<Message> {
        if self.activity.is_some() || self.closing {
            return Task::none();
        }
        let Some(client) = self.client.take() else {
            return Task::none();
        };
        self.activity = Some(Activity::Discovering);
        let (sender, receiver) = oneshot::channel();
        self.cancel = Some(sender);
        Task::perform(client.discover_cancellable(receiver), |(client, result)| {
            if matches!(result, Err(Problem::Canceled)) {
                Message::Stopped
            } else {
                Message::Discovered(client, result)
            }
        })
    }

    pub(super) fn finish_discovery(
        &mut self,
        client: Option<Client>,
        result: Result<Discovery, Problem>,
    ) -> Task<Message> {
        self.cancel = None;
        self.activity = None;
        self.discovery = Some(false);
        let previous_choice = self.library_choice.take();
        self.libraries.clear();
        self.clear_reads();
        self.problem = None;
        match result {
            Ok(discovery) if discovery.discovery_status == "ok" => {
                self.discovery = Some(true);
                self.libraries = discovery.library_details;
                let mut readable = self.libraries.iter().filter(|library| library.read);
                self.library_choice = match (readable.next(), readable.next()) {
                    (Some(only), None) => Some(only.alias.clone()),
                    _ => previous_choice.filter(|alias| self.can_read(alias)),
                };
            }
            Ok(_) => self.record(Problem::ZoteroDiscovery),
            Err(problem) => self.record(problem),
        }
        self.client = client;
        if self.client.is_some() && self.libraries.iter().any(|library| library.read) {
            return self.start_tunnel();
        }
        self.tunnel.stop();
        Task::none()
    }

    pub(super) fn clear_session(&mut self) {
        self.tunnel.stop();
        self.cancel = None;
        self.activity = None;
        self.discovery = None;
        self.libraries.clear();
        self.clear_reads();
    }

    pub(super) fn check_child(&mut self) -> Task<Message> {
        if self.client.as_mut().is_some_and(Client::exited) {
            self.client = None;
            self.clear_session();
            self.record(Problem::Exited);
        }
        Task::none()
    }
}
