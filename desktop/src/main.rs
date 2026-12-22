mod backend;
mod config;
mod display;
mod environment;
mod focus_button;
mod icons;
mod keyboard_focus;
mod keyring;
mod layout;
mod research;
mod shortcuts;
mod theme;
mod view;

use backend::{Client, Discovery, Library, Problem};
use config::{Config, Preference};
use iced::{Element, Subscription, Task, system, window};
use icons::Icon;
use layout::Layout;
use std::{io::ErrorKind, path::PathBuf, time::Duration};
use tokio::sync::oneshot;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Overview,
    Libraries,
    Research,
    Audit,
    Duplicates,
    Evidence,
    Backup,
    Connections,
    Setup,
    Diagnostics,
    Settings,
}

impl Page {
    const ALL: [Self; 11] = [
        Self::Overview,
        Self::Libraries,
        Self::Research,
        Self::Audit,
        Self::Duplicates,
        Self::Evidence,
        Self::Backup,
        Self::Connections,
        Self::Setup,
        Self::Diagnostics,
        Self::Settings,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Libraries => "Libraries",
            Self::Research => "Research",
            Self::Audit => "Library audit",
            Self::Duplicates => "Duplicates",
            Self::Evidence => "Evidence archives",
            Self::Backup => "Backups and recovery",
            Self::Connections => "Connections",
            Self::Setup => "Environment setup",
            Self::Diagnostics => "Diagnostics",
            Self::Settings => "Settings",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Overview => Icon::Overview,
            Self::Libraries => Icon::Libraries,
            Self::Research => Icon::Research,
            Self::Audit => Icon::Audit,
            Self::Duplicates => Icon::Duplicates,
            Self::Evidence => Icon::Evidence,
            Self::Backup => Icon::Backup,
            Self::Connections => Icon::Connections,
            Self::Setup => Icon::Setup,
            Self::Diagnostics => Icon::Diagnostics,
            Self::Settings => Icon::Settings,
        }
    }
}

#[derive(Clone, Copy)]
enum Field {
    Jar,
    User,
    Groups,
    Proxy,
    Maintenance,
}

#[derive(Clone)]
enum Ui {
    Navigate(Page),
    ToggleSidebar,
    ToggleReader,
    ScanEnvironment,
    PrepareAutomaticRoutes,
    ReviewJar(PathBuf),
    EditKey(String),
    StoreKey,
    RemoveKey,
    CopyKeyPage,
    SelectLibrary(String),
    CycleLibrary,
    EditManifest(String),
    EditRoot(String),
    SelectEvidence(String),
    EditDigest(String),
    EditSearch(String),
    FocusSearch,
    Search,
    Read(research::Query),
    BackToResults,
    CopyResearch(String),
    CopyBibTeX,
    MovePage(bool),
    ToggleManualStart,
    ChooseTheme(Preference),
    CycleTheme,
    Edit(Field, String),
    Save,
    Probe,
    StartStop,
    Connect,
    ApproveBundle,
    SearchLibrary(String),
    Discover,
    Tab(bool),
}

enum Message {
    Ui(Ui),
    SystemTheme(iced::theme::Mode),
    WindowSized(iced::Size),
    EnvironmentScanned(environment::Report),
    KeyringChanged(keyring::Change, Result<(), keyring::Error>),
    Saved(Result<(), ErrorKind>),
    Probed(bool),
    PackagedJar(Option<PathBuf>),
    Started(Result<Client, Problem>),
    Stopped,
    Discovered(Option<Client>, Result<Discovery, Problem>),
    ReadFinished {
        screen: Page,
        query: research::Query,
        client: Option<Client>,
        result: Result<research::Reply, Problem>,
    },
    CheckChild,
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Activity {
    Starting,
    Discovering,
    Reading,
    Stopping,
}

const INITIAL_SIZE: iced::Size = iced::Size::new(1060.0, 702.0);

#[derive(Default)]
struct App {
    config: Config,
    draft: Config,
    config_path: Option<PathBuf>,
    page: Page,
    layout: Option<Layout>,
    sidebar_expanded: bool,
    show_reader_tools: bool,
    environment: Option<environment::Report>,
    key_input: String,
    keyring_busy: bool,
    keyring_message: Option<(&'static str, bool)>,
    confirm_key_removal: bool,
    environment_scanning: bool,
    environment_stale: bool,
    mode: iced::theme::Mode,
    jar_present: Option<bool>,
    packaged_jar: Option<PathBuf>,
    launch_pending: bool,
    check_after_start: bool,
    client: Option<Client>,
    activity: Option<Activity>,
    cancel: Option<oneshot::Sender<()>>,
    discovery: Option<bool>,
    libraries: Vec<Library>,
    library_choice: Option<String>,
    manifest: String,
    root: String,
    evidence_key: Option<String>,
    digest: String,
    search_input: String,
    read_result: Option<ReadResult>,
    read_back: Vec<ReadResult>,
    read_problem: Option<(Page, Problem)>,
    problem: Option<Problem>,
    settings_message: Option<&'static str>,
    saving: Option<PendingSave>,
    appearance_error: bool,
    theme_pending: bool,
    queued_save: Option<Config>,
    probing: bool,
    probe_pending: bool,
    closing: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SaveKind {
    Appearance,
    Settings,
    Bundle,
}

struct PendingSave {
    kind: SaveKind,
    snapshot: Config,
}

struct ReadResult {
    screen: Page,
    query: research::Query,
    reply: research::Reply,
    offsets: Vec<research::Position>,
}

impl App {
    fn boot() -> (Self, Task<Message>) {
        let path = config::config_path();
        let (config, settings_message) = match path.as_deref().map(Config::load) {
            Some(Ok(config)) => (config, None),
            Some(Err(_)) => (
                Config::default(),
                Some("Settings could not be loaded. Check file ownership and permissions."),
            ),
            None => (
                Config::default(),
                Some("No private configuration directory is available."),
            ),
        };
        let mut app = Self {
            launch_pending: config.connect_on_launch(),
            draft: config.clone(),
            config,
            config_path: path,
            settings_message,
            ..Self::default()
        };
        let bundle = Task::perform(
            async {
                tokio::task::spawn_blocking(|| {
                    std::env::current_exe()
                        .ok()
                        .and_then(|exe| backend::bundled_jar(&exe))
                })
                .await
                .unwrap_or_default()
            },
            Message::PackagedJar,
        );
        let task = Task::batch([
            app.probe(),
            bundle,
            system::theme().map(Message::SystemTheme),
        ]);
        (app, task)
    }

    fn layout(&self) -> Layout {
        self.layout
            .unwrap_or_else(|| Layout::at(INITIAL_SIZE.width))
    }

    fn open_page(&mut self, page: Page) -> Task<Message> {
        let navigating = self.page != page;
        if navigating {
            self.key_input = String::new();
            self.confirm_key_removal = false;
        }
        self.page = page;
        let reset_scroll = if navigating {
            keyboard_focus::reset_scroll()
        } else {
            Task::none()
        };
        let scan = if page == Page::Setup && self.environment.is_none() {
            self.scan_environment()
        } else {
            Task::none()
        };
        Task::batch([reset_scroll, scan])
    }

    fn scan_environment(&mut self) -> Task<Message> {
        if self.environment_scanning || self.closing {
            return Task::none();
        }
        self.environment_scanning = true;
        Task::perform(
            environment::discover(self.config.clone()),
            Message::EnvironmentScanned,
        )
    }

    fn palette(&self) -> theme::Tokens {
        theme::tokens(theme::effective(self.config.theme, self.mode))
    }

    fn style(&self) -> iced::Theme {
        self.palette()
            .iced(theme::effective(self.config.theme, self.mode).to_string())
    }

    fn record(&mut self, problem: Problem) {
        tracing::warn!(diagnostic = ?problem, "Desktop operation reported a problem");
        self.problem = Some(problem);
    }

    fn probe(&mut self) -> Task<Message> {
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

    fn finish_save(&mut self, result: Result<(), ErrorKind>) -> Task<Message> {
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

    fn needs_setup(&self) -> bool {
        self.activity.is_none()
            && self.client.is_none()
            && (self.jar_present == Some(false)
                || !backend::library_routes_configured(&self.config))
    }

    // A one-click approval is only offered for a fresh, unambiguous setup.
    // In particular, never infer approval from a JAR in the working directory.
    fn proposed_bundle(&self) -> Option<&str> {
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

    fn offer_automatic_routes(&self) -> bool {
        !backend::library_routes_configured(&self.config)
            && !backend::library_routes_configured(&self.draft)
    }

    fn prepare_automatic_routes(&mut self) {
        self.draft.user = "auto".into();
        self.draft.groups = "auto".into();
        self.settings_message = Some(
            "Review the library settings before saving. Automatic discovery needs a Zotero key.",
        );
    }

    fn can_start(&self) -> bool {
        self.saving.is_none() && !self.keyring_busy
    }

    fn cancel_operation(&mut self) {
        self.check_after_start = false;
        if let Some(sender) = self.cancel.take() {
            let _ = sender.send(());
        }
    }

    fn stop(&mut self) -> Task<Message> {
        let Some(client) = self.client.take() else {
            return Task::none();
        };
        self.activity = Some(Activity::Stopping);
        Task::perform(client.stop(), |()| Message::Stopped)
    }

    fn current_text(&self) -> Option<&ReadResult> {
        self.read_result
            .as_ref()
            .filter(|r| r.screen == self.page && r.query.is_text())
    }

    fn listed_file(&self, key: &str) -> bool {
        matches!(&self.read_result,
            Some(ReadResult {screen: Page::Evidence, reply: research::Reply::Standalone(page), ..})
                if self.page == Page::Evidence && page.items.iter().any(|file| file.key == key && file.verifiable()))
    }

    fn clear_evidence(&mut self) {
        self.evidence_key = None;
        self.digest.clear();
    }

    fn clear_reads(&mut self) {
        self.manifest.clear();
        self.root.clear();
        self.clear_evidence();
        self.show_reader_tools = false;
        self.library_choice = None;
        self.read_result = None;
        self.read_back.clear();
        self.read_problem = None;
    }

    fn worker_ready(&self) -> bool {
        self.client
            .as_ref()
            .and_then(|client| client.worker.as_ref())
            .is_some_and(|worker| worker.directory == self.config.maintenance_dir)
    }

    fn accepts_worker_query(&self, query: &research::Query) -> bool {
        use research::{Query, Reply};
        if !self.worker_ready() || !query.valid_worker_request() {
            return false;
        }
        let current = self.read_result.as_ref().filter(|r| r.screen == self.page);
        match (self.page, query) {
            (Page::Backup, Query::Backups { .. }) => true,
            (Page::Backup, Query::Inspect { id }) => {
                matches!(current.map(|r| &r.reply), Some(Reply::Backups(page))
                    if page.items.iter().any(|entry| &entry.backup_id == id))
            }
            (Page::Evidence, Query::Manifest { id, root, preview })
                if id == &self.manifest && root == &self.root =>
            {
                preview.as_ref().is_none_or(|expected| {
                    matches!(current.map(|r| (&r.query, &r.reply)),
                        Some((Query::Manifest { id: prior, root: parent, .. }, Reply::Preview(plan)))
                            if id == prior && root == parent && **expected == plan.expected())
                })
            }
            _ => false,
        }
    }

    fn read(&mut self, query: research::Query) -> Task<Message> {
        if query.needs_worker() && !self.accepts_worker_query(&query) {
            return Task::none();
        }
        if let research::Query::Verify { key, expected } = &query
            && (!self.listed_file(key)
                || self.evidence_key.as_ref() != Some(key)
                || expected != self.digest.trim()
                || !research::valid_digest(expected))
        {
            return Task::none();
        }
        let Some(library) = self.library_choice.clone() else {
            return Task::none();
        };
        if self.activity.is_some()
            || self.closing
            || !self
                .libraries
                .iter()
                .any(|entry| entry.read && entry.alias == library)
        {
            return Task::none();
        }
        let Some(client) = self.client.take() else {
            return Task::none();
        };
        let screen = self.page;
        self.activity = Some(Activity::Reading);
        self.read_problem = None;
        let (sender, receiver) = oneshot::channel();
        self.cancel = Some(sender);
        let show_progress = query.is_text();
        let task = Task::perform(
            async move {
                let (client, result) = client.read_cancellable(&library, &query, receiver).await;
                Message::ReadFinished {
                    screen,
                    query,
                    client,
                    result,
                }
            },
            |message| message,
        );
        if show_progress {
            Task::batch([task, keyboard_focus::reset_scroll()])
        } else {
            task
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let action = match message {
            Message::Ui(Ui::Navigate(page)) => self.open_page(page),
            Message::Ui(Ui::ToggleReader) if self.current_text().is_some() => {
                self.show_reader_tools = !self.show_reader_tools;
                keyboard_focus::reset_scroll()
            }
            Message::Ui(Ui::ToggleSidebar) => {
                self.sidebar_expanded = !self.sidebar_expanded;
                Task::none()
            }
            Message::Ui(Ui::ScanEnvironment) if self.page == Page::Setup => {
                Task::batch([self.probe(), self.scan_environment()])
            }
            Message::Ui(Ui::PrepareAutomaticRoutes) if self.page == Page::Setup => {
                self.prepare_automatic_routes();
                self.open_page(Page::Settings)
            }
            Message::Ui(Ui::ReviewJar(path)) if self.page == Page::Setup => {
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
            Message::Ui(Ui::EditKey(value)) if self.page == Page::Setup && !self.keyring_busy => {
                if value.len() <= 256 {
                    self.key_input = value;
                }
                self.confirm_key_removal = false;
                Task::none()
            }
            Message::Ui(Ui::CopyKeyPage) => iced::clipboard::write(keyring::ZOTERO_KEYS.to_owned()),
            Message::Ui(Ui::StoreKey) if self.page == Page::Setup && !self.keyring_busy => {
                let key = std::mem::take(&mut self.key_input);
                if !keyring::valid_key(&key) {
                    self.keyring_message = Some(("Enter the alphanumeric Zotero API key.", false));
                    return Task::none();
                }
                self.keyring_busy = true;
                self.confirm_key_removal = false;
                self.keyring_message = None;
                Task::perform(keyring::change(keyring::Change::Store, key), |result| {
                    Message::KeyringChanged(keyring::Change::Store, result)
                })
            }
            Message::Ui(Ui::RemoveKey) if self.page == Page::Setup && !self.keyring_busy => {
                if !std::mem::take(&mut self.confirm_key_removal) {
                    self.confirm_key_removal = true;
                    return Task::none();
                }
                self.key_input = String::new();
                self.keyring_busy = true;
                self.keyring_message = None;
                Task::perform(
                    keyring::change(keyring::Change::Remove, String::new()),
                    |result| Message::KeyringChanged(keyring::Change::Remove, result),
                )
            }
            Message::KeyringChanged(change, result) => {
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
            Message::Ui(Ui::CycleLibrary)
                if (self.current_text().is_none() || self.show_reader_tools)
                    && matches!(
                        self.page,
                        Page::Libraries
                            | Page::Research
                            | Page::Duplicates
                            | Page::Audit
                            | Page::Evidence
                            | Page::Backup
                    )
                    && self.activity.is_none() =>
            {
                let readable: Vec<_> = self
                    .libraries
                    .iter()
                    .filter(|library| library.read)
                    .collect();
                if !readable.is_empty() {
                    let index = readable
                        .iter()
                        .position(|library| Some(&library.alias) == self.library_choice.as_ref())
                        .map_or(0, |index| (index + 1) % readable.len());
                    return self.update(Message::Ui(Ui::SelectLibrary(
                        readable[index].alias.clone(),
                    )));
                }
                Task::none()
            }
            Message::Ui(Ui::SelectLibrary(alias)) if self.activity.is_none() => {
                if self.library_choice.as_ref() != Some(&alias)
                    && self
                        .libraries
                        .iter()
                        .any(|library| library.alias == alias && library.read)
                {
                    self.clear_reads();
                    self.library_choice = Some(alias);
                }
                Task::none()
            }
            Message::Ui(edit @ (Ui::EditManifest(_) | Ui::EditRoot(_)))
                if self.page == Page::Evidence && self.activity.is_none() =>
            {
                match edit {
                    Ui::EditManifest(input) => self.manifest = input.trim().into(),
                    Ui::EditRoot(input) => self.root = input.trim().into(),
                    _ => unreachable!(),
                }
                if self.read_result.as_ref().is_some_and(|result| {
                    result.screen == Page::Evidence
                        && matches!(result.query, research::Query::Manifest { .. })
                }) {
                    self.read_result = None;
                    self.read_back.clear();
                }
                self.read_problem = None;
                Task::none()
            }
            Message::Ui(Ui::SelectEvidence(key))
                if self.activity.is_none() && self.listed_file(&key) =>
            {
                self.digest.clear();
                self.evidence_key = Some(key);
                self.read_problem = None;
                Task::none()
            }
            Message::Ui(Ui::EditDigest(value))
                if self.page == Page::Evidence
                    && self.evidence_key.is_some()
                    && self.activity.is_none() =>
            {
                self.digest = if value.len() <= 256 {
                    value
                } else {
                    String::new()
                };
                Task::none()
            }
            Message::Ui(Ui::EditSearch(value)) if self.activity.is_none() && value.len() <= 512 => {
                self.search_input = value;
                Task::none()
            }
            Message::Ui(Ui::FocusSearch) => {
                self.show_reader_tools = true;
                self.open_page(Page::Research)
                    .chain(keyboard_focus::reset_scroll())
                    .chain(iced::widget::operation::focus(keyboard_focus::SEARCH_FIELD))
            }
            Message::Ui(Ui::Search)
                if self.page == Page::Research && !self.search_input.trim().is_empty() =>
            {
                self.read(research::Query::Search {
                    query: self.search_input.trim().to_owned(),
                    start: 0,
                })
            }
            Message::Ui(Ui::Read(query))
                if matches!(
                    self.page,
                    Page::Libraries
                        | Page::Research
                        | Page::Duplicates
                        | Page::Audit
                        | Page::Evidence
                        | Page::Backup
                ) =>
            {
                self.read(query)
            }
            Message::Ui(Ui::BackToResults) if self.activity.is_none() => {
                if self
                    .read_back
                    .last()
                    .is_some_and(|result| result.screen == self.page)
                {
                    self.read_result = self.read_back.pop();
                    self.read_problem = None;
                    keyboard_focus::reveal_result()
                } else {
                    Task::none()
                }
            }
            Message::Ui(Ui::CopyResearch(value)) => iced::clipboard::write(value),
            Message::Ui(Ui::CopyBibTeX) => match self.read_result.as_ref() {
                Some(ReadResult {
                    screen,
                    reply: research::Reply::BibTeX(entry),
                    ..
                }) if *screen == self.page && !entry.trim().is_empty() => {
                    iced::clipboard::write(entry.clone())
                }
                _ => Task::none(),
            },
            Message::ReadFinished {
                screen,
                query,
                client,
                result,
            } => {
                self.cancel = None;
                self.activity = None;
                self.client = client;
                if self.client.is_none() {
                    self.discovery = None;
                    self.libraries.clear();
                    self.clear_reads();
                }
                match result {
                    Ok(reply) if self.client.is_some() => {
                        self.clear_evidence();
                        let new_search = matches!(query, research::Query::Search { start: 0, .. });
                        let previous = self.read_result.take().filter(|item| item.screen == screen);
                        if query.is_text()
                            && !previous.as_ref().is_some_and(|prior| prior.query.is_text())
                        {
                            self.show_reader_tools = false;
                        }
                        let mut offsets = Vec::new();
                        if let Some(previous) = previous {
                            if query.drills_from(&previous.query) {
                                self.read_back.push(previous);
                            } else if query.at(previous.query.position()).as_ref()
                                == Some(&previous.query)
                            {
                                offsets = previous.offsets;
                                research::update_offsets(
                                    &mut offsets,
                                    previous.query.position(),
                                    query.position(),
                                );
                            } else {
                                self.read_back.clear();
                            }
                        } else {
                            self.read_back.clear();
                        }
                        self.read_result = Some(ReadResult {
                            screen,
                            query,
                            reply,
                            offsets,
                        });
                        if screen != self.page {
                            Task::none()
                        } else if new_search
                            || (self.current_text().is_some() && !self.show_reader_tools)
                        {
                            keyboard_focus::reset_scroll()
                        } else {
                            keyboard_focus::reveal_result()
                        }
                    }
                    Ok(_) => {
                        self.read_problem = Some((screen, Problem::Exited));
                        Task::none()
                    }
                    Err(problem) => {
                        let problem = match (problem, query) {
                            (Problem::ReadTool, research::Query::Attachment { .. }) => {
                                Problem::AttachmentRead
                            }
                            _ => problem,
                        };
                        self.read_problem = Some((screen, problem));
                        if screen == self.page {
                            keyboard_focus::reset_scroll()
                        } else {
                            Task::none()
                        }
                    }
                }
            }
            Message::EnvironmentScanned(report) => {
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
            Message::WindowSized(size) => {
                self.layout = Some(Layout::at(size.width));
                Task::none()
            }
            Message::Ui(Ui::MovePage(forward)) => {
                let index = Page::ALL
                    .iter()
                    .position(|page| *page == self.page)
                    .unwrap_or(0);
                let step = if forward { 1 } else { Page::ALL.len() - 1 };
                self.open_page(Page::ALL[(index + step) % Page::ALL.len()])
            }
            Message::Ui(Ui::CycleTheme) => {
                let index = Preference::ALL
                    .iter()
                    .position(|pref| *pref == self.config.theme)
                    .unwrap_or(0);
                return self.update(Message::Ui(Ui::ChooseTheme(
                    Preference::ALL[(index + 1) % Preference::ALL.len()],
                )));
            }
            Message::Ui(Ui::ChooseTheme(preference)) => {
                self.config.theme = preference;
                self.draft.theme = preference;
                self.persist(self.config.clone(), SaveKind::Appearance)
            }
            Message::SystemTheme(mode) => {
                self.mode = mode;
                Task::none()
            }
            Message::Ui(Ui::Edit(field, value)) => {
                *match field {
                    Field::Jar => &mut self.draft.jar,
                    Field::User => &mut self.draft.user,
                    Field::Groups => &mut self.draft.groups,
                    Field::Proxy => &mut self.draft.proxy,
                    Field::Maintenance => &mut self.draft.maintenance_dir,
                } = value;
                Task::none()
            }
            Message::Ui(Ui::ToggleManualStart) => {
                self.draft.manual_start = !self.draft.manual_start;
                self.settings_message = Some("Save settings to apply the startup preference.");
                Task::none()
            }
            Message::Ui(Ui::Save) => {
                self.launch_pending = false;
                if let Err(message) = self.draft.validate() {
                    self.settings_message = Some(message);
                    return Task::none();
                }
                self.persist(self.draft.clone(), SaveKind::Settings)
            }
            Message::Saved(success) => self.finish_save(success),
            Message::PackagedJar(path) => {
                self.packaged_jar = path;
                Task::none()
            }
            Message::Ui(Ui::ApproveBundle)
                if self.page == Page::Overview && self.can_start() && !self.closing =>
            {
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
            Message::Ui(Ui::SearchLibrary(alias))
                if self.page == Page::Overview
                    && self.activity.is_none()
                    && self.client.is_some()
                    && self
                        .libraries
                        .iter()
                        .any(|entry| entry.read && entry.alias == alias) =>
            {
                let _ = self.update(Message::Ui(Ui::SelectLibrary(alias)));
                self.update(Message::Ui(Ui::FocusSearch))
            }
            Message::Ui(Ui::Connect) if self.activity.is_none() && !self.closing => {
                if self.client.is_some() {
                    return self.update(Message::Ui(Ui::Discover));
                }
                if self.needs_setup() || !self.can_start() || self.jar_present != Some(true) {
                    return Task::none();
                }
                self.check_after_start = true;
                self.update(Message::Ui(Ui::StartStop))
            }
            Message::Ui(Ui::Probe) => self.probe(),
            Message::Probed(present) => {
                self.probing = false;
                // Only the initial probe may connect. Rescans and saves must never
                // restart a stopped, failed or canceled session.
                let launch = std::mem::take(&mut self.launch_pending);
                if std::mem::take(&mut self.probe_pending) {
                    self.probe()
                } else {
                    self.jar_present = Some(present);
                    if present && self.problem == Some(Problem::JarMissing) {
                        self.problem = None;
                    }
                    if launch
                        && present
                        && !self.closing
                        && self.activity.is_none()
                        && self.client.is_none()
                    {
                        return self.update(Message::Ui(Ui::Connect));
                    }
                    Task::none()
                }
            }
            Message::Ui(Ui::StartStop) if self.cancel.is_some() => {
                self.cancel_operation();
                Task::none()
            }
            Message::Ui(Ui::StartStop) if self.activity.is_none() && !self.closing => {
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
            Message::Started(result) => {
                self.cancel = None;
                self.activity = None;
                let check = std::mem::take(&mut self.check_after_start);
                match result {
                    Ok(client) => {
                        self.client = Some(client);
                        if check && !self.closing {
                            return self.update(Message::Ui(Ui::Discover));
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
            Message::Stopped => {
                self.cancel = None;
                self.activity = None;
                self.discovery = None;
                self.libraries.clear();
                self.clear_reads();
                Task::none()
            }
            Message::Ui(Ui::Discover) if self.activity.is_none() && !self.closing => {
                let Some(mut client) = self.client.take() else {
                    return Task::none();
                };
                self.activity = Some(Activity::Discovering);
                let (sender, receiver) = oneshot::channel();
                self.cancel = Some(sender);
                Task::perform(
                    async move {
                        let result = tokio::select! {
                            biased;
                            _ = receiver => None,
                            reply = client.discover() => Some(reply),
                        };
                        if let Some(result) = result {
                            if matches!(
                                result,
                                Err(Problem::Timeout | Problem::Protocol | Problem::Exited)
                            ) || client.exited()
                            {
                                client.stop().await;
                                Message::Discovered(None, result.and(Err(Problem::Exited)))
                            } else {
                                Message::Discovered(Some(client), result)
                            }
                        } else {
                            client.stop().await;
                            Message::Stopped
                        }
                    },
                    |message| message,
                )
            }
            Message::Discovered(client, result) => {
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
                            _ => previous_choice.filter(|alias| {
                                self.libraries
                                    .iter()
                                    .any(|entry| entry.read && entry.alias == *alias)
                            }),
                        };
                    }
                    Ok(_) => self.record(Problem::ZoteroDiscovery),
                    Err(problem) => self.record(problem),
                }
                self.client = client;
                Task::none()
            }
            Message::CheckChild => {
                if self.client.as_mut().is_some_and(Client::exited) {
                    self.client = None;
                    self.libraries.clear();
                    self.clear_reads();
                    self.discovery = None;
                    self.record(Problem::Exited);
                }
                Task::none()
            }
            Message::Close => {
                self.closing = true;
                self.cancel_operation();
                Task::none()
            }
            Message::Ui(Ui::Tab(forward)) => keyboard_focus::move_focus(forward),
            _ => Task::none(),
        };
        if self.closing && self.activity.is_none() && self.can_start() {
            return if self.client.is_some() {
                self.stop()
            } else {
                iced::exit()
            };
        }
        action
    }

    fn view(&self) -> Element<'_, Message> {
        shortcuts::with_shortcuts(view::view(self)).map(Message::Ui)
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut inputs = vec![
            system::theme_changes().map(Message::SystemTheme),
            window::close_requests().map(|_| Message::Close),
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Window(
                    window::Event::Opened { size, .. } | window::Event::Resized(size),
                ) => Some(Message::WindowSized(size)),
                _ => None,
            }),
            iced::event::listen_with(shortcuts::tab).map(Message::Ui),
        ];
        if self.client.is_some() {
            inputs.push(iced::time::every(Duration::from_secs(3)).map(|_| Message::CheckChild));
        }
        Subscription::batch(inputs)
    }
}

struct DesktopExecutor(tokio::runtime::Runtime);

impl iced::Executor for DesktopExecutor {
    fn new() -> std::io::Result<Self> {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .max_blocking_threads(2)
            .enable_all()
            .build()
            .map(Self)
    }

    fn spawn(&self, future: impl Future<Output = ()> + Send + 'static) {
        drop(self.0.spawn(future));
    }

    fn block_on<T>(&self, future: impl Future<Output = T>) -> T {
        self.0.block_on(future)
    }

    fn enter<T>(&self, f: impl FnOnce() -> T) -> T {
        let _guard = self.0.enter();
        f()
    }
}

fn main() -> iced::Result {
    display::select();
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();
    iced::application(App::boot, App::update, App::view)
        .title("MNEMOSYNE")
        .theme(App::style)
        .subscription(App::subscription)
        .executor::<DesktopExecutor>()
        .window(window::Settings {
            size: INITIAL_SIZE,
            min_size: Some(iced::Size::new(520.0, 400.0)),
            exit_on_close_request: false,
            ..window::Settings::default()
        })
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_rejected_attachment_read_suggests_checking_file_size() {
        let mut app = App::default();
        for (query, problem, expected) in [
            (
                research::Query::Attachment {
                    key: "ATTACH01".into(),
                    parent: "PARENT01".into(),
                    page: 1,
                    offset: 0,
                },
                Problem::ReadTool,
                Problem::AttachmentRead,
            ),
            (
                research::Query::Attachment {
                    key: "ATTACH01".into(),
                    parent: "PARENT01".into(),
                    page: 1,
                    offset: 0,
                },
                Problem::Timeout,
                Problem::Timeout,
            ),
            (
                research::Query::Collections { start: 0 },
                Problem::ReadTool,
                Problem::ReadTool,
            ),
        ] {
            let _ = app.update(Message::ReadFinished {
                screen: Page::Research,
                query,
                client: None,
                result: Err(problem),
            });
            assert_eq!(app.read_problem, Some((Page::Research, expected)));
        }
        assert!(Problem::AttachmentRead.description().contains("25 MiB"));
    }

    #[test]
    fn back_is_local_to_the_active_screen_and_clears_stale_errors() {
        let prior = ReadResult {
            screen: Page::Research,
            query: research::Query::Search {
                query: "rail".into(),
                start: 20,
            },
            reply: research::Reply::Search(research::SearchPage {
                results: vec![],
                next_start: None,
            }),
            offsets: vec![research::Position::default()],
        };
        let mut app = App {
            page: Page::Libraries,
            read_back: vec![prior],
            read_problem: Some((Page::Research, Problem::AttachmentRead)),
            ..App::default()
        };
        let _ = app.update(Message::Ui(Ui::BackToResults));
        assert_eq!(app.read_back.len(), 1);
        app.page = Page::Research;
        app.activity = Some(Activity::Reading);
        let _ = app.update(Message::Ui(Ui::BackToResults));
        assert_eq!(app.read_back.len(), 1);
        app.activity = None;
        let _ = app.update(Message::Ui(Ui::BackToResults));
        assert!(app.read_back.is_empty() && app.read_problem.is_none());
        let current = app.read_result.unwrap();
        assert_eq!(current.query.start(), 20);
        assert_eq!(current.offsets.len(), 1);
    }

    #[test]
    fn failed_backend_save_keeps_the_approved_path_when_theme_changes() {
        let directory = tempfile::tempdir().unwrap();
        let config = Config {
            jar: "/fixture/approved.jar".into(),
            ..Config::default()
        };
        let mut app = App {
            draft: Config {
                jar: "/fixture/reviewed.jar".into(),
                ..config.clone()
            },
            config,
            config_path: Some(directory.path().join("settings.json")),
            ..App::default()
        };
        let _ = app.update(Message::Ui(Ui::Save));
        assert_eq!(app.config.jar, "/fixture/approved.jar");
        assert!(!app.can_start());
        let _ = app.update(Message::Ui(Ui::StartStop));
        assert!(app.activity.is_none());
        let _ = app.update(Message::Ui(Ui::ChooseTheme(Preference::AquaGraphite)));
        assert_eq!(app.config.theme, Preference::AquaGraphite);
        let _ = app.update(Message::Saved(Err(ErrorKind::PermissionDenied)));
        let queued = app.saving.as_ref().unwrap();
        assert!(queued.kind == SaveKind::Appearance);
        assert_eq!(queued.snapshot.jar, "/fixture/approved.jar");
        assert_eq!(queued.snapshot.theme, Preference::AquaGraphite);
        let _ = app.update(Message::Saved(Ok(())));
        assert_eq!(app.config.jar, "/fixture/approved.jar");
        assert_eq!(app.draft.jar, "/fixture/reviewed.jar");
        assert!(app.settings_message.unwrap().contains("could not be saved"));
        assert!(!app.appearance_error);
        assert!(app.can_start());
    }

    #[test]
    fn queued_explicit_saves_only_apply_the_snapshots_that_succeeded() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = App {
            config_path: Some(directory.path().join("settings.json")),
            draft: Config {
                groups: "42".into(),
                ..Config::default()
            },
            ..App::default()
        };
        let _ = app.update(Message::Ui(Ui::Save));
        let _ = app.update(Message::Ui(Ui::Edit(Field::Groups, "43".into())));
        let _ = app.update(Message::Ui(Ui::Save));
        let _ = app.update(Message::Ui(Ui::Edit(Field::Groups, "44".into())));
        let _ = app.update(Message::Ui(Ui::ChooseTheme(Preference::ObsidianGraphite)));
        let _ = app.update(Message::Saved(Ok(())));
        assert_eq!(app.config.groups, "42");
        assert!(!app.can_start());
        let _ = app.update(Message::Saved(Ok(())));
        assert_eq!(app.config.groups, "43");
        assert_eq!(app.draft.groups, "44");
        let appearance = app.saving.as_ref().unwrap();
        assert!(appearance.kind == SaveKind::Appearance);
        assert_eq!(appearance.snapshot.theme, Preference::ObsidianGraphite);
        let _ = app.update(Message::Saved(Ok(())));
        assert!(app.can_start());
    }

    #[test]
    fn setup_discards_a_discovery_scan_started_before_backend_approval() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = App {
            page: Page::Setup,
            config_path: Some(directory.path().join("settings.json")),
            environment_scanning: true,
            draft: Config {
                jar: "/fixture/approved.jar".into(),
                ..Config::default()
            },
            ..App::default()
        };
        let _ = app.update(Message::Ui(Ui::Save));
        let _ = app.update(Message::Saved(Ok(())));

        let _ = app.update(Message::EnvironmentScanned(environment::Report {
            findings: Vec::new(),
            jars: vec![PathBuf::from("/fixture/stale.jar")],
        }));
        assert!(app.environment.is_none());
        assert!(app.environment_scanning);

        let _ = app.update(Message::EnvironmentScanned(environment::Report {
            findings: Vec::new(),
            jars: vec![PathBuf::from("/fixture/approved.jar")],
        }));
        assert!(!app.environment_scanning);
        assert_eq!(
            app.environment.unwrap().jars,
            [PathBuf::from("/fixture/approved.jar")]
        );
    }

    #[test]
    fn changing_file_or_library_discards_the_expected_digest() {
        let query = research::Query::Standalone { start: 0 };
        let reply = research::Reply::parse(
            &query,
            serde_json::json!({"items":[
                {"key":"ATTACH01","linkMode":"imported_file"},
                {"key":"ATTACH02","linkMode":"imported_url"},
                {"key":"ATTACH03","linkMode":"linked_file"}
            ]}),
        )
        .unwrap();
        let mut app = App {
            page: Page::Evidence,
            libraries: ["group:42", "group:43"]
                .map(|alias| Library {
                    alias: alias.into(),
                    name: "Study".into(),
                    read: true,
                    write: false,
                })
                .into(),
            library_choice: Some("group:42".into()),
            read_result: Some(ReadResult {
                screen: Page::Evidence,
                query,
                reply,
                offsets: vec![],
            }),
            ..App::default()
        };
        let _ = app.update(Message::Ui(Ui::SelectEvidence("ATTACH03".into())));
        assert!(app.evidence_key.is_none());
        for key in ["ATTACH01", "ATTACH02"] {
            let _ = app.update(Message::Ui(Ui::SelectEvidence(key.into())));
            assert_eq!(app.evidence_key.as_deref(), Some(key));
            assert!(app.digest.is_empty());
            let _ = app.update(Message::Ui(Ui::EditDigest("a".repeat(64))));
            assert_eq!(app.digest.len(), 64);
        }
        let _ = app.update(Message::Ui(Ui::CycleLibrary));
        assert_eq!(app.library_choice.as_deref(), Some("group:43"));
        assert!(app.read_result.is_none() && app.evidence_key.is_none() && app.digest.is_empty());
    }

    #[test]
    fn unreadable_library_cannot_be_selected() {
        let mut app = App {
            libraries: vec![Library {
                alias: "group:99".into(),
                name: "Synthetic".into(),
                read: false,
                write: false,
            }],
            ..App::default()
        };
        let _ = app.update(Message::Ui(Ui::SelectLibrary("group:99".into())));
        assert!(app.library_choice.is_none());
    }

    #[test]
    fn reviewing_discovered_jar_changes_only_the_draft() {
        let discovered = PathBuf::from("/fixture/discovered.jar");
        let config = Config {
            jar: "/fixture/approved.jar".into(),
            ..Config::default()
        };
        let mut app = App {
            draft: config.clone(),
            config,
            page: Page::Setup,
            environment: Some(environment::Report {
                findings: Vec::new(),
                jars: vec![discovered.clone()],
            }),
            ..App::default()
        };
        let _ = app.update(Message::Ui(Ui::ReviewJar(PathBuf::from(
            "/fixture/unlisted.jar",
        ))));
        assert_eq!(app.page, Page::Setup);
        assert_eq!(&app.draft.jar, "/fixture/approved.jar");
        let _ = app.update(Message::Ui(Ui::ReviewJar(discovered)));
        assert_eq!(app.page, Page::Settings);
        assert_eq!(&app.draft.jar, "/fixture/discovered.jar");
        assert_eq!(&app.config.jar, "/fixture/approved.jar");
    }

    #[test]
    fn discovery_selects_only_an_unambiguous_or_previously_readable_library() {
        let mut app = App::default();
        let library = |alias: &str, read| Library {
            alias: alias.into(),
            name: "Transport".into(),
            read,
            write: false,
        };
        let discovered = |library_details| {
            Message::Discovered(
                None,
                Ok(Discovery {
                    discovery_status: "ok".into(),
                    library_details,
                }),
            )
        };
        let _ = app.update(discovered(vec![
            library("group:42", true),
            library("group:43", true),
        ]));
        assert!(app.library_choice.is_none());
        let _ = app.update(discovered(vec![
            library("group:42", false),
            library("group:43", true),
        ]));
        assert_eq!(app.library_choice.as_deref(), Some("group:43"));
        let _ = app.update(discovered(vec![
            library("group:42", true),
            library("group:43", true),
        ]));
        assert_eq!(app.library_choice.as_deref(), Some("group:43"));
        let _ = app.update(discovered(vec![
            library("group:42", true),
            library("group:43", false),
            library("personal", true),
        ]));
        assert!(app.library_choice.is_none());
    }

    #[test]
    fn reviewing_a_bundle_preserves_manual_routes_and_waits_for_approval() {
        let jar = PathBuf::from("/fixture/target/mnemosyne.jar");
        let mut app = App {
            page: Page::Setup,
            environment: Some(environment::Report {
                findings: Vec::new(),
                jars: vec![jar.clone()],
            }),
            ..App::default()
        };
        let inherited_routes = backend::library_routes_configured(&app.config);
        let _ = app.update(Message::Ui(Ui::ReviewJar(jar.clone())));
        let expected = if inherited_routes { "" } else { "auto" };
        assert_eq!(app.draft.groups, expected);
        assert_eq!(app.draft.user, expected);
        assert!(app.config.jar.is_empty() && app.config.user.is_empty());
        assert!(app.saving.is_none());
        app.page = Page::Setup;
        app.draft.groups = "42".into();
        app.draft.user.clear();
        let _ = app.update(Message::Ui(Ui::ReviewJar(jar)));
        assert_eq!(app.draft.groups, "42");
        assert!(app.draft.user.is_empty());
    }

    #[test]
    fn missing_jar_opens_setup_and_recovery_clears_only_the_resolved_error() {
        let mut app = App::default();
        app.config.groups = "42".into();
        let _ = app.update(Message::Started(Err(Problem::JarMissing)));
        let _ = app.update(Message::Ui(Ui::StartStop));
        assert_eq!(app.page, Page::Setup);
        assert!(app.activity.is_none());
        let _ = app.update(Message::Probed(true));
        assert!(!app.needs_setup());
        assert!(app.problem.is_none());
        app.problem = Some(Problem::CredentialsUnavailable);
        let _ = app.update(Message::Probed(true));
        assert_eq!(app.problem, Some(Problem::CredentialsUnavailable));
        let _ = app.update(Message::KeyringChanged(keyring::Change::Store, Ok(())));
        assert!(app.problem.is_none());
    }

    #[test]
    fn onboarding_prepares_a_draft_without_replacing_a_saved_route() {
        let config = Config {
            user: "42".into(),
            groups: "100".into(),
            ..Config::default()
        };
        let mut app = App {
            draft: config.clone(),
            config,
            page: Page::Setup,
            ..App::default()
        };
        let _ = app.update(Message::Ui(Ui::PrepareAutomaticRoutes));
        assert_eq!(app.page, Page::Settings);
        assert_eq!((&*app.config.user, &*app.config.groups), ("42", "100"));
        assert_eq!((&*app.draft.user, &*app.draft.groups), ("auto", "auto"));
        assert!(app.saving.is_none());
    }

    #[test]
    fn launch_connects_once_and_never_retries_after_failure_or_stop() {
        let mut app = App {
            config: Config {
                jar: "/approved.jar".into(),
                groups: "42".into(),
                ..Config::default()
            },
            launch_pending: true,
            ..App::default()
        };
        let _ = app.update(Message::Probed(true));
        assert!(app.activity == Some(Activity::Starting) && app.check_after_start);
        let _ = app.update(Message::Started(Err(Problem::CredentialsUnavailable)));
        let _ = app.update(Message::Probed(true));
        assert!(app.activity.is_none() && !app.check_after_start);
        assert_eq!(app.problem, Some(Problem::CredentialsUnavailable));
        let _ = app.update(Message::Ui(Ui::Connect));
        let _ = app.update(Message::Ui(Ui::StartStop));
        let _ = app.update(Message::Started(Err(Problem::Canceled)));
        let _ = app.update(Message::Probed(true));
        assert!(app.activity.is_none() && !app.check_after_start);
    }

    #[test]
    fn missing_jar_and_close_consume_launch_intent() {
        for closing in [false, true] {
            let mut app = App {
                config: Config {
                    jar: "/approved.jar".into(),
                    groups: "42".into(),
                    ..Config::default()
                },
                launch_pending: true,
                closing,
                ..App::default()
            };
            let _ = app.update(Message::Probed(closing));
            assert!(!app.launch_pending && app.activity.is_none());
            let _ = app.update(Message::Probed(true));
            assert!(app.activity.is_none());
        }
    }

    #[test]
    fn bundle_approval_requires_a_successful_save_and_separate_connection() {
        let directory = tempfile::tempdir().unwrap();
        let jar = "/fixture/target/mnemosyne.jar";
        let mut app = App {
            config_path: Some(directory.path().join("settings.json")),
            jar_present: Some(false),
            ..App::default()
        };
        let _ = app.update(Message::PackagedJar(Some(jar.into())));
        assert!(app.saving.is_none() && app.config.jar.is_empty());
        if !app.offer_automatic_routes()
            || std::env::var_os("MNEMOSYNE_BACKEND_JAR").is_some_and(|s| !s.is_empty())
        {
            assert!(app.proposed_bundle().is_none());
            return;
        }
        assert_eq!(app.proposed_bundle(), Some(jar));
        let _ = app.update(Message::Ui(Ui::ApproveBundle));
        assert!(app.saving.is_some() && app.config.jar.is_empty());
        let _ = app.update(Message::Saved(Err(ErrorKind::PermissionDenied)));
        assert!(app.draft.jar.is_empty() && app.config.jar.is_empty());
        let _ = app.update(Message::Ui(Ui::ApproveBundle));
        let _ = app.update(Message::Saved(Ok(())));
        assert_eq!(app.config.jar, jar);
        assert_eq!(app.draft.jar, jar);
        assert_eq!(app.config.groups, "auto");
        assert_eq!(app.config.user, "auto");
        let _ = app.update(Message::Ui(Ui::Connect));
        assert!(app.activity.is_none());
        let _ = app.update(Message::Probed(true));
        assert!(app.activity.is_none());
        let _ = app.update(Message::Ui(Ui::Connect));
        assert!(app.check_after_start && app.activity == Some(Activity::Starting));
        let _ = app.update(Message::Started(Err(Problem::CredentialsUnavailable)));
        assert!(!app.check_after_start && app.activity.is_none());
        assert_eq!(app.problem, Some(Problem::CredentialsUnavailable));
        let _ = app.update(Message::Ui(Ui::Connect));
        let _ = app.update(Message::Ui(Ui::StartStop));
        assert!(!app.check_after_start);
    }

    #[test]
    fn overview_never_overrides_an_explicit_backend_or_library_choice() {
        let mut app = App {
            jar_present: Some(false),
            packaged_jar: Some("relative.jar".into()),
            ..App::default()
        };
        assert!(app.proposed_bundle().is_none());
        app.packaged_jar = Some("/fixture/target/mnemosyne.jar".into());
        app.draft.groups = "42".into();
        assert!(app.proposed_bundle().is_none());
        app.draft.groups.clear();
        app.config.user = "12".into();
        assert!(app.proposed_bundle().is_none());
        app.config.user.clear();
        app.draft.jar = "/my/draft.jar".into();
        assert!(app.proposed_bundle().is_none());
        app.draft.jar.clear();
        app.config.jar = "/my/saved.jar".into();
        assert!(app.proposed_bundle().is_none());
    }

    #[test]
    fn reader_toggle_keeps_the_passage_history_and_only_applies_to_the_current_screen() {
        let mut app = App {
            page: Page::Research,
            read_result: Some(ReadResult {
                screen: Page::Research,
                query: research::Query::Note {
                    key: "NOTE0001".into(),
                    offset: 2048,
                },
                reply: research::Reply::Note(research::TextChunk {
                    text: "Second passage".into(),
                    offset: 2048,
                    next_offset: None,
                    truncated: false,
                }),
                offsets: vec![research::Position::default()],
            }),
            ..App::default()
        };
        for visible in [true, false] {
            let _ = app.update(Message::Ui(Ui::ToggleReader));
            assert_eq!(app.show_reader_tools, visible);
            let result = app.current_text().unwrap();
            assert_eq!(result.query.start(), 2048);
            assert_eq!(result.offsets, [research::Position::default()]);
        }
        let _ = app.update(Message::Ui(Ui::Navigate(Page::Duplicates)));
        let _ = app.update(Message::Ui(Ui::ToggleReader));
        assert!(app.current_text().is_none() && !app.show_reader_tools);
        let _ = app.update(Message::Ui(Ui::FocusSearch));
        assert!(app.current_text().is_some() && app.show_reader_tools);
        app.clear_reads();
        assert!(app.current_text().is_none() && !app.show_reader_tools);
    }
}
