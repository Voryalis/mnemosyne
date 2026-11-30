mod backend;
mod config;
mod display;
mod environment;
mod icons;
mod layout;
mod theme;
mod view;

use backend::{Client, Discovery, Library, Problem};
use config::{Config, Preference};
use iced::{Element, Subscription, Task, keyboard, system, window};
use icons::Icon;
use layout::Layout;
use std::{path::PathBuf, time::Duration};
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
}

#[derive(Clone)]
enum Ui {
    Navigate(Page),
    ToggleSidebar,
    ScanEnvironment,
    PrepareAutomaticRoutes,
    MovePage(bool),
    ChooseTheme(Preference),
    CycleTheme,
    Edit(Field, String),
    Save,
    Probe,
    StartStop,
    Discover,
    Tab(bool),
}

enum Message {
    Ui(Ui),
    SystemTheme(iced::theme::Mode),
    WindowSized(iced::Size),
    EnvironmentScanned(Vec<environment::Finding>),
    Saved(bool),
    Probed(bool),
    Started(Result<Client, Problem>),
    Stopped,
    Discovered(Client, Result<Discovery, Problem>),
    CheckChild,
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Activity {
    Starting,
    Discovering,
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
    environment: Option<Vec<environment::Finding>>,
    environment_scanning: bool,
    mode: iced::theme::Mode,
    jar_present: Option<bool>,
    client: Option<Client>,
    activity: Option<Activity>,
    cancel: Option<oneshot::Sender<()>>,
    discovery: Option<bool>,
    libraries: Vec<Library>,
    problem: Option<Problem>,
    settings_message: Option<&'static str>,
    saving: bool,
    save_pending: bool,
    probing: bool,
    probe_pending: bool,
    closing: bool,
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
            draft: config.clone(),
            config,
            config_path: path,
            settings_message,
            ..Self::default()
        };
        let task = Task::batch([app.probe(), system::theme().map(Message::SystemTheme)]);
        (app, task)
    }

    fn layout(&self) -> Layout {
        self.layout
            .unwrap_or_else(|| Layout::at(INITIAL_SIZE.width))
    }

    fn open_page(&mut self, page: Page) -> Task<Message> {
        self.page = page;
        if page == Page::Setup && self.environment.is_none() {
            return self.scan_environment();
        }
        Task::none()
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

    fn persist(&mut self) -> Task<Message> {
        let Some(path) = self.config_path.clone() else {
            self.settings_message = Some("No private configuration directory is available.");
            return Task::none();
        };
        if self.saving {
            self.save_pending = true;
            return Task::none();
        }
        self.saving = true;
        let config = self.config.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || config.save(&path).is_ok())
                    .await
                    .unwrap_or(false)
            },
            Message::Saved,
        )
    }

    fn cancel_operation(&mut self) {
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

    fn update(&mut self, message: Message) -> Task<Message> {
        let action = match message {
            Message::Ui(Ui::Navigate(page)) => self.open_page(page),
            Message::Ui(Ui::ToggleSidebar) => {
                self.sidebar_expanded = !self.sidebar_expanded;
                Task::none()
            }
            Message::Ui(Ui::ScanEnvironment) if self.page == Page::Setup => self.scan_environment(),
            Message::Ui(Ui::PrepareAutomaticRoutes) if self.page == Page::Setup => {
                self.draft.user = "auto".into();
                self.draft.groups = "auto".into();
                self.settings_message = Some(
                    "Review the automatic library routes, then save to use them on the next backend start.",
                );
                self.open_page(Page::Settings)
            }
            Message::EnvironmentScanned(report) => {
                self.environment_scanning = false;
                self.environment = Some(report);
                Task::none()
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
                self.persist()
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
                } = value;
                Task::none()
            }
            Message::Ui(Ui::Save) => {
                if let Err(message) = self.draft.validate() {
                    self.settings_message = Some(message);
                    return Task::none();
                }
                self.config = self.draft.clone();
                Task::batch([self.persist(), self.probe()])
            }
            Message::Saved(success) => {
                self.saving = false;
                self.settings_message = Some(if success {
                    "Preferences saved."
                } else {
                    "Preferences could not be saved. Check configuration directory permissions."
                });
                if std::mem::take(&mut self.save_pending) {
                    self.persist()
                } else {
                    Task::none()
                }
            }
            Message::Ui(Ui::Probe) => self.probe(),
            Message::Probed(present) => {
                self.probing = false;
                self.jar_present = Some(present);
                if std::mem::take(&mut self.probe_pending) {
                    self.probe()
                } else {
                    Task::none()
                }
            }
            Message::Ui(Ui::StartStop) if self.cancel.is_some() => {
                self.cancel_operation();
                Task::none()
            }
            Message::Ui(Ui::StartStop) if self.activity.is_none() && !self.closing => {
                if self.client.is_some() {
                    self.stop()
                } else {
                    self.activity = Some(Activity::Starting);
                    self.problem = None;
                    let (sender, receiver) = oneshot::channel();
                    self.cancel = Some(sender);
                    let config = self.config.clone();
                    let path = self.config_path.clone();
                    Task::perform(
                        async move {
                            tokio::select! {
                                biased;
                                _ = receiver => Err(Problem::Canceled),
                                result = backend::start(config, path) => result,
                            }
                        },
                        Message::Started,
                    )
                }
            }
            Message::Started(result) => {
                self.cancel = None;
                self.activity = None;
                match result {
                    Ok(client) => self.client = Some(client),
                    Err(Problem::Canceled) => {}
                    Err(problem) => self.record(problem),
                }
                Task::none()
            }
            Message::Stopped => {
                self.cancel = None;
                self.activity = None;
                self.discovery = None;
                self.libraries.clear();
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
                            Message::Discovered(client, result)
                        } else {
                            client.stop().await;
                            Message::Stopped
                        }
                    },
                    |message| message,
                )
            }
            Message::Discovered(mut client, result) => {
                self.cancel = None;
                self.activity = None;
                self.discovery = Some(false);
                self.libraries.clear();
                self.problem = None;
                match result {
                    Ok(discovery) if discovery.discovery_status == "ok" => {
                        self.discovery = Some(true);
                        self.libraries = discovery.library_details;
                    }
                    Ok(_) => self.record(Problem::ZoteroDiscovery),
                    Err(problem) => self.record(problem),
                }
                if client.exited() {
                    self.record(Problem::Exited);
                    self.discovery = None;
                    self.libraries.clear();
                } else {
                    self.client = Some(client);
                }
                Task::none()
            }
            Message::CheckChild => {
                if self.client.as_mut().is_some_and(Client::exited) {
                    self.client = None;
                    self.libraries.clear();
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
            Message::Ui(Ui::Tab(forward)) => {
                if forward {
                    iced::widget::operation::focus_next()
                } else {
                    iced::widget::operation::focus_previous()
                }
            }
            _ => Task::none(),
        };
        if self.closing && self.activity.is_none() && !self.saving {
            return if self.client.is_some() {
                self.stop()
            } else {
                iced::exit()
            };
        }
        action
    }

    fn view(&self) -> Element<'_, Message> {
        view::view(self).map(Message::Ui)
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
            iced::event::listen_with(key_event).map(Message::Ui),
        ];
        if self.client.is_some() {
            inputs.push(iced::time::every(Duration::from_secs(3)).map(|_| Message::CheckChild));
        }
        Subscription::batch(inputs)
    }
}

fn key_event(event: iced::Event, status: iced::event::Status, _: window::Id) -> Option<Ui> {
    use keyboard::{Event::KeyPressed, Key, key::Named};
    let iced::Event::Keyboard(KeyPressed {
        key,
        modifiers,
        repeat: false,
        ..
    }) = event
    else {
        return None;
    };
    match key.as_ref() {
        Key::Named(Named::ArrowDown) if modifiers.alt() => Some(Ui::MovePage(true)),
        Key::Named(Named::ArrowUp) if modifiers.alt() => Some(Ui::MovePage(false)),
        Key::Character("t" | "T") if modifiers.alt() => Some(Ui::CycleTheme),
        Key::Character("b" | "B") if modifiers.alt() => Some(Ui::StartStop),
        Key::Character("a" | "A") if modifiers.alt() => Some(Ui::PrepareAutomaticRoutes),
        Key::Character("o" | "O") if modifiers.alt() && modifiers.shift() => {
            Some(Ui::ScanEnvironment)
        }
        Key::Character("o" | "O") if modifiers.alt() => Some(Ui::Navigate(Page::Setup)),
        Key::Character("m" | "M") if modifiers.alt() => Some(Ui::ToggleSidebar),
        Key::Character("j" | "J") if modifiers.alt() => Some(Ui::Probe),
        Key::Character("r" | "R") if modifiers.alt() => Some(Ui::Discover),
        Key::Character("s" | "S") if modifiers.alt() => Some(Ui::Navigate(Page::Settings)),
        Key::Character("d" | "D") if modifiers.alt() => Some(Ui::Navigate(Page::Diagnostics)),
        Key::Named(Named::Tab) if status == iced::event::Status::Ignored => {
            Some(Ui::Tab(!modifiers.shift()))
        }
        _ => None,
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
        assert!(!app.saving);
    }
}
