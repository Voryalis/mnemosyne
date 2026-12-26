mod process;

use crate::{App, Config, Message, keyring};
use iced::{Task, futures::SinkExt, stream};
use tokio::sync::oneshot;

#[derive(Clone)]
pub enum Action {
    Edit(String),
    Enable,
    Disable,
    Forget,
    Retry,
}

pub enum Event {
    Saved(bool, Result<(), &'static str>),
    Forgotten(Result<(), keyring::Error>),
    Progress(Status),
    Finished(Status),
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    #[default]
    Idle,
    Starting,
    Stopping,
    LocalReady,
    NetworkWarning,
    Unready,
    Occupied,
    MissingKey,
    MissingProfile,
    MissingClient,
    Exited,
}

impl Status {
    pub fn label(self, enabled: bool) -> &'static str {
        match self {
            Self::Idle if enabled => "Waiting for Zotero",
            Self::Idle => "Off",
            Self::Starting => "Starting…",
            Self::Stopping => "Stopping…",
            Self::LocalReady => "Ready locally",
            Self::NetworkWarning => "Recent OpenAI connection warning",
            Self::Unready => "Local check failed",
            Self::Occupied => "Port 8081 already in use",
            Self::MissingKey => "Runtime key unavailable",
            Self::MissingProfile => "Check the mnemosyne profile",
            Self::MissingClient => "Check the tunnel-client installation",
            Self::Exited => "Tunnel exited",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Self::NetworkWarning => {
                "The tunnel reported a control-plane warning. Check your network and proxy. The client handles retries."
            }
            Self::Occupied => {
                "Another process may already be running the tunnel. Mnemosyne left it alone. Retry after it stops."
            }
            Self::MissingClient => {
                "Check ~/.local/opt/tunnel-client/tunnel-client, ~/.local/bin, /usr/local/bin or /usr/bin. The executable must not be writable by other users."
            }
            Self::MissingProfile => {
                "Check ~/.config/tunnel-client/mnemosyne.yaml and its permissions. Only the owner should have write access."
            }
            Self::MissingKey => {
                "Unlock Linux Secret Service and retry, or save your tunnel runtime key here."
            }
            Self::Exited => {
                "Check the runtime key and the Java command in the mnemosyne profile, then retry."
            }
            Self::Unready => "Check that the profile serves its local status on 127.0.0.1:8081.",
            Self::LocalReady => {
                "To verify access, ask ChatGPT to list your Zotero libraries with Mnemosyne."
            }
            _ => {
                "The tunnel starts after Zotero finds a readable library and stops with the desktop session."
            }
        }
    }
}

#[derive(Default)]
pub struct Tunnel {
    pub input: String,
    pub status: Status,
    pub notice: Option<&'static str>,
    pub saving: bool,
    pub confirm_forget: bool,
    cancel: Option<oneshot::Sender<()>>,
}

impl Tunnel {
    pub fn running(&self) -> bool {
        self.cancel.is_some() || self.status == Status::Stopping
    }

    pub fn stop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            self.status = Status::Stopping;
            let _ = cancel.send(());
        } else if self.status != Status::Stopping {
            self.status = Status::Idle;
        }
    }

    pub fn clear_input(&mut self) {
        self.input = String::new();
        self.confirm_forget = false;
    }
}

impl App {
    pub(super) fn start_tunnel(&mut self) -> Task<Message> {
        if self.closing
            || !self.config.chatgpt
            || self.tunnel.running()
            || self.tunnel.saving
            || self.discovery != Some(true)
            || !self.libraries.iter().any(|library| library.read)
        {
            return Task::none();
        }
        let Some(client) = &self.client else {
            return Task::none();
        };
        let access = client.access.clone();
        let (sender, receiver) = oneshot::channel();
        self.tunnel.cancel = Some(sender);
        self.tunnel.status = Status::Starting;
        self.tunnel.notice = None;
        Task::run(
            stream::channel(4, move |mut output| async move {
                let status = process::run(access, receiver, &mut output).await;
                let _ = output.send(Event::Finished(status)).await;
            }),
            Message::Tunnel,
        )
    }

    pub(super) fn tunnel_action(&mut self, action: Action) -> Task<Message> {
        if self.closing || self.tunnel.saving {
            return Task::none();
        }
        self.tunnel.notice = None;
        match action {
            Action::Edit(input) => {
                self.tunnel.confirm_forget = false;
                if input.len() <= 4096 {
                    self.tunnel.input = input;
                }
            }
            Action::Retry if self.config.chatgpt => {
                if self.needs_setup() {
                    return self.open_page(crate::Page::Setup);
                }
                if !self.libraries.iter().any(|library| library.read) {
                    return self.connect();
                }
                return self.start_tunnel();
            }
            Action::Forget if !self.config.chatgpt => {
                if !self.tunnel.confirm_forget {
                    self.tunnel.confirm_forget = true;
                    return Task::none();
                }
                self.tunnel.clear_input();
                self.tunnel.saving = true;
                return Task::perform(keyring::forget_runtime_key(), |result| {
                    Message::Tunnel(Event::Forgotten(result))
                });
            }
            Action::Enable if !self.tunnel.running() => return self.save_tunnel(true),
            Action::Disable => return self.save_tunnel(false),
            _ => {}
        }
        Task::none()
    }

    fn save_tunnel(&mut self, enable: bool) -> Task<Message> {
        let Some(path) = self.config_path.clone() else {
            self.tunnel.notice = Some("A private settings folder is required.");
            return Task::none();
        };
        let key = std::mem::take(&mut self.tunnel.input);
        self.tunnel.confirm_forget = false;
        if !enable {
            self.tunnel.stop();
        } else if !key.bytes().all(|b| b.is_ascii_graphic()) {
            self.tunnel.notice = Some("Enter the runtime key without spaces.");
            return Task::none();
        }
        self.tunnel.saving = true;
        Task::perform(
            async move {
                if enable && !key.is_empty() {
                    keyring::store_runtime_key(key)
                        .await
                        .map_err(|e| e.description())?;
                }
                tokio::task::spawn_blocking(move || Config::save_chatgpt(&path, enable))
                    .await
                    .is_ok_and(|result| result.is_ok())
                    .then_some(())
                    .ok_or("Could not save automatic tunnel startup. Check settings permissions.")
            },
            move |result| Message::Tunnel(Event::Saved(enable, result)),
        )
    }

    pub(super) fn tunnel_event(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Saved(enable, result) => {
                self.tunnel.saving = false;
                if let Err(message) = result {
                    self.tunnel.notice = Some(message);
                } else {
                    self.config.chatgpt = enable;
                    self.draft.chatgpt = enable;
                    if enable {
                        return self.start_tunnel();
                    }
                }
            }
            Event::Forgotten(result) => {
                self.tunnel.saving = false;
                self.tunnel.notice = Some(match result {
                    Ok(()) => "Tunnel key removed from Secret Service.",
                    Err(error) => error.description(),
                });
            }
            Event::Progress(status) if self.tunnel.cancel.is_some() => self.tunnel.status = status,
            Event::Progress(_) => {}
            Event::Finished(status) => {
                self.tunnel.status = if self.tunnel.cancel.take().is_some() {
                    status
                } else {
                    Status::Idle
                };
            }
        }
        Task::none()
    }
}
