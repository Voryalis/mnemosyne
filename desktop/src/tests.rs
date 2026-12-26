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

#[test]
fn cycling_skips_unreadable_libraries_and_clears_previous_evidence() {
    let library = |name: &str, read| Library {
        alias: name.into(),
        name: name.into(),
        read,
        write: false,
    };
    let mut app = App {
        page: Page::Evidence,
        libraries: vec![library("a", true), library("b", false), library("c", true)],
        library_choice: Some("a".into()),
        digest: "previous".into(),
        activity: Some(Activity::Reading),
        ..App::default()
    };
    let _ = app.update(Message::Ui(Ui::CycleLibrary));
    assert_eq!(app.library_choice.as_deref(), Some("a"));
    assert_eq!(app.digest, "previous");
    app.activity = None;
    let _ = app.update(Message::Ui(Ui::CycleLibrary));
    assert_eq!(app.library_choice.as_deref(), Some("c"));
    assert!(app.digest.is_empty());
    let _ = app.update(Message::Ui(Ui::CycleLibrary));
    assert_eq!(app.library_choice.as_deref(), Some("a"));
}

#[test]
fn removing_a_key_requires_two_setup_actions_without_navigation() {
    let mut app = App::default();
    let remove = || Message::Ui(Ui::RemoveKey);
    let _ = app.update(remove());
    assert!(!app.confirm_key_removal);
    app.page = Page::Setup;
    let _ = app.update(remove());
    assert!(app.confirm_key_removal && !app.keyring_busy);
    let _ = app.update(Message::Ui(Ui::Navigate(Page::Research)));
    assert!(!app.confirm_key_removal);
    app.page = Page::Setup;
    let _ = app.update(remove());
    assert!(app.confirm_key_removal && !app.keyring_busy);
    let _ = app.update(remove());
    assert!(app.keyring_busy && !app.confirm_key_removal);
}

#[test]
fn tunnel_requires_opt_in_and_drops_secret_input_on_navigation() {
    let mut app = App::default();
    let _ = app.update(Message::Ui(Ui::Tunnel(tunnel::Action::Enable)));
    assert!(!app.config.chatgpt && !app.tunnel.running());
    let _ = app.update(Message::Ui(Ui::Navigate(Page::Connections)));
    let _ = app.update(Message::Ui(Ui::Tunnel(tunnel::Action::Edit(
        "fixture".into(),
    ))));
    assert_eq!(app.tunnel.input, "fixture");
    let _ = app.update(Message::Ui(Ui::Navigate(Page::Overview)));
    assert!(app.tunnel.input.is_empty());
    let _ = app.update(Message::Tunnel(tunnel::Event::Saved(true, Err("denied"))));
    assert!(!app.config.chatgpt && !app.tunnel.running());
    let _ = app.update(Message::Tunnel(tunnel::Event::Saved(true, Ok(()))));
    assert!(app.config.chatgpt && !app.tunnel.running());
}
