mod backend;
mod config;
mod display;
mod environment;
mod focus_button;
mod icons;
mod keyboard_focus;
mod keyring;
mod layout;
mod reading;
mod research;
mod session;
mod settings;
mod setup;
mod shortcuts;
mod theme;
mod tunnel;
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
    Tunnel(tunnel::Action),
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
    Tunnel(tunnel::Event),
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
    tunnel: tunnel::Tunnel,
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
            self.tunnel.clear_input();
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

    fn palette(&self) -> theme::Tokens {
        theme::tokens(theme::effective(self.config.theme, self.mode))
    }

    fn style(&self) -> iced::Theme {
        self.palette()
            .iced(theme::effective(self.config.theme, self.mode).to_string())
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let action = match message {
            Message::Ui(event) => self.handle_ui(event),
            Message::Tunnel(event) => self.tunnel_event(event),
            Message::WindowSized(size) => {
                self.layout = Some(Layout::at(size.width));
                Task::none()
            }
            Message::SystemTheme(mode) => {
                self.mode = mode;
                Task::none()
            }
            Message::EnvironmentScanned(report) => self.finish_scan(report),
            Message::KeyringChanged(change, result) => self.finish_key_change(change, result),
            Message::Saved(result) => self.finish_save(result),
            Message::Probed(present) => self.finish_probe(present),
            Message::PackagedJar(path) => {
                self.packaged_jar = path;
                Task::none()
            }
            Message::Started(result) => self.finish_start(result),
            Message::Stopped => {
                self.clear_session();
                Task::none()
            }
            Message::Discovered(client, result) => self.finish_discovery(client, result),
            Message::ReadFinished {
                screen,
                query,
                client,
                result,
            } => self.finish_read(screen, query, client, result),
            Message::CheckChild => self.check_child(),
            Message::Close => {
                self.closing = true;
                self.tunnel.stop();
                self.cancel_operation();
                Task::none()
            }
        };
        if self.closing && self.activity.is_none() && self.can_start() && !self.tunnel.running() {
            return if self.client.is_some() {
                self.stop()
            } else {
                iced::exit()
            };
        }
        action
    }

    fn handle_ui(&mut self, event: Ui) -> Task<Message> {
        match event {
            Ui::Tunnel(action) if self.page == Page::Connections => self.tunnel_action(action),
            Ui::Navigate(page) => self.open_page(page),
            Ui::ToggleReader if self.current_text().is_some() => {
                self.show_reader_tools = !self.show_reader_tools;
                keyboard_focus::reset_scroll()
            }
            Ui::ToggleSidebar => {
                self.sidebar_expanded = !self.sidebar_expanded;
                Task::none()
            }
            Ui::ScanEnvironment if self.page == Page::Setup => {
                Task::batch([self.probe(), self.scan_environment()])
            }
            Ui::PrepareAutomaticRoutes if self.page == Page::Setup => {
                self.prepare_automatic_routes();
                self.open_page(Page::Settings)
            }
            Ui::ReviewJar(path) if self.page == Page::Setup => self.review_jar(path),
            Ui::EditKey(value) if self.page == Page::Setup && !self.keyring_busy => {
                if value.len() <= 256 {
                    self.key_input = value;
                }
                self.confirm_key_removal = false;
                Task::none()
            }
            Ui::CopyKeyPage => iced::clipboard::write(keyring::ZOTERO_KEYS.to_owned()),
            Ui::StoreKey => self.change_key(keyring::Change::Store),
            Ui::RemoveKey => self.change_key(keyring::Change::Remove),
            Ui::CycleLibrary => self.cycle_library(),
            Ui::SelectLibrary(alias) => {
                self.select_library(alias);
                Task::none()
            }
            Ui::SearchLibrary(alias) if self.page == Page::Overview && self.client.is_some() => {
                if self.select_library(alias) {
                    return self.focus_search();
                }
                Task::none()
            }
            Ui::EditManifest(input) if self.page == Page::Evidence && self.activity.is_none() => {
                self.manifest = input.trim().into();
                self.invalidate_manifest()
            }
            Ui::EditRoot(input) if self.page == Page::Evidence && self.activity.is_none() => {
                self.root = input.trim().into();
                self.invalidate_manifest()
            }
            Ui::SelectEvidence(key) if self.activity.is_none() && self.listed_file(&key) => {
                self.digest.clear();
                self.evidence_key = Some(key);
                self.read_problem = None;
                Task::none()
            }
            Ui::EditDigest(value)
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
            Ui::EditSearch(value) if self.activity.is_none() && value.len() <= 512 => {
                self.search_input = value;
                Task::none()
            }
            Ui::FocusSearch => self.focus_search(),
            Ui::Search if self.page == Page::Research && !self.search_input.trim().is_empty() => {
                self.read(research::Query::Search {
                    query: self.search_input.trim().to_owned(),
                    start: 0,
                })
            }
            Ui::Read(query) if self.page.uses_library() => self.read(query),
            Ui::BackToResults if self.activity.is_none() => self.back_to_results(),
            Ui::CopyResearch(value) => iced::clipboard::write(value),
            Ui::CopyBibTeX => self.copy_bibtex(),
            Ui::MovePage(forward) => {
                let index = Page::ALL
                    .iter()
                    .position(|page| *page == self.page)
                    .unwrap_or(0);
                let step = if forward { 1 } else { Page::ALL.len() - 1 };
                self.open_page(Page::ALL[(index + step) % Page::ALL.len()])
            }
            Ui::CycleTheme => {
                let index = Preference::ALL
                    .iter()
                    .position(|pref| *pref == self.config.theme)
                    .unwrap_or(0);
                self.choose_theme(Preference::ALL[(index + 1) % Preference::ALL.len()])
            }
            Ui::ChooseTheme(preference) => self.choose_theme(preference),
            Ui::Edit(field, value) => self.edit(field, value),
            Ui::ToggleManualStart => {
                self.draft.manual_start = !self.draft.manual_start;
                self.settings_message = Some("Save settings to apply the startup preference.");
                Task::none()
            }
            Ui::Save => self.save_settings(),
            Ui::ApproveBundle
                if self.page == Page::Overview && self.can_start() && !self.closing =>
            {
                self.approve_bundle()
            }
            Ui::Connect => self.connect(),
            Ui::Probe => self.probe(),
            Ui::StartStop => self.start_stop(),
            Ui::Discover => self.discover(),
            Ui::Tab(forward) => keyboard_focus::move_focus(forward),
            _ => Task::none(),
        }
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
mod tests;
