use crate::{Activity, App, Client, Message, Page, Problem, ReadResult, keyboard_focus, research};
use iced::Task;
use tokio::sync::oneshot;

impl Page {
    pub(super) fn uses_library(self) -> bool {
        matches!(
            self,
            Self::Libraries
                | Self::Research
                | Self::Duplicates
                | Self::Audit
                | Self::Evidence
                | Self::Backup
        )
    }
}

impl App {
    pub(super) fn select_library(&mut self, alias: String) -> bool {
        if self.activity.is_some() || !self.can_read(&alias) {
            return false;
        }
        if self.library_choice.as_ref() != Some(&alias) {
            self.clear_reads();
            self.library_choice = Some(alias);
        }
        true
    }

    pub(super) fn can_read(&self, alias: &str) -> bool {
        self.libraries.iter().any(|e| e.read && e.alias == alias)
    }

    pub(super) fn cycle_library(&mut self) -> Task<Message> {
        if !self.page.uses_library() || (self.current_text().is_some() && !self.show_reader_tools) {
            return Task::none();
        }
        let mut readable = self.libraries.iter().filter(|library| library.read);
        let first = readable.clone().next();
        let next = readable
            .find(|library| Some(&library.alias) == self.library_choice.as_ref())
            .and_then(|_| readable.next())
            .or(first);
        if let Some(library) = next {
            self.select_library(library.alias.clone());
        }
        Task::none()
    }

    pub(super) fn focus_search(&mut self) -> Task<Message> {
        self.show_reader_tools = true;
        self.open_page(Page::Research)
            .chain(keyboard_focus::reset_scroll())
            .chain(iced::widget::operation::focus(keyboard_focus::SEARCH_FIELD))
    }

    pub(super) fn back_to_results(&mut self) -> Task<Message> {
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

    pub(super) fn copy_bibtex(&self) -> Task<Message> {
        match self.read_result.as_ref() {
            Some(ReadResult {
                screen,
                reply: research::Reply::BibTeX(entry),
                ..
            }) if *screen == self.page && !entry.trim().is_empty() => {
                iced::clipboard::write(entry.clone())
            }
            _ => Task::none(),
        }
    }

    pub(super) fn invalidate_manifest(&mut self) -> Task<Message> {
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

    pub(super) fn current_text(&self) -> Option<&ReadResult> {
        self.read_result
            .as_ref()
            .filter(|r| r.screen == self.page && r.query.is_text())
    }

    pub(super) fn listed_file(&self, key: &str) -> bool {
        matches!(&self.read_result,
            Some(ReadResult {screen: Page::Evidence, reply: research::Reply::Standalone(page), ..})
                if self.page == Page::Evidence && page.items.iter().any(|file| file.key == key && file.verifiable()))
    }

    fn clear_evidence(&mut self) {
        self.evidence_key = None;
        self.digest.clear();
    }

    pub(super) fn clear_reads(&mut self) {
        self.manifest.clear();
        self.root.clear();
        self.clear_evidence();
        self.show_reader_tools = false;
        self.library_choice = None;
        self.read_result = None;
        self.read_back.clear();
        self.read_problem = None;
    }

    pub(super) fn worker_ready(&self) -> bool {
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

    pub(super) fn read(&mut self, query: research::Query) -> Task<Message> {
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
        if self.activity.is_some() || self.closing || !self.can_read(&library) {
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

    pub(super) fn finish_read(
        &mut self,
        screen: Page,
        query: research::Query,
        client: Option<Client>,
        result: Result<research::Reply, Problem>,
    ) -> Task<Message> {
        self.cancel = None;
        self.activity = None;
        self.client = client;
        if self.client.is_none() {
            self.clear_session();
        }
        match result {
            Ok(reply) if self.client.is_some() => self.show_reply(screen, query, reply),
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

    fn show_reply(
        &mut self,
        screen: Page,
        query: research::Query,
        reply: research::Reply,
    ) -> Task<Message> {
        self.clear_evidence();
        let new_search = matches!(query, research::Query::Search { start: 0, .. });
        let previous = self.read_result.take().filter(|item| item.screen == screen);
        if query.is_text() && !previous.as_ref().is_some_and(|prior| prior.query.is_text()) {
            self.show_reader_tools = false;
        }
        let offsets = self.update_history(previous, &query);
        self.read_result = Some(ReadResult {
            screen,
            query,
            reply,
            offsets,
        });
        if screen != self.page {
            Task::none()
        } else if new_search || (self.current_text().is_some() && !self.show_reader_tools) {
            keyboard_focus::reset_scroll()
        } else {
            keyboard_focus::reveal_result()
        }
    }

    fn update_history(
        &mut self,
        previous: Option<ReadResult>,
        query: &research::Query,
    ) -> Vec<research::Position> {
        if let Some(previous) = previous {
            if query.drills_from(&previous.query) {
                self.read_back.push(previous);
                return Vec::new();
            }
            let position = previous.query.position();
            if query.at(position).as_ref() == Some(&previous.query) {
                let mut offsets = previous.offsets;
                research::update_offsets(&mut offsets, position, query.position());
                return offsets;
            }
        }
        self.read_back.clear();
        Vec::new()
    }
}
