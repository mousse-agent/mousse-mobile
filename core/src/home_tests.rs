use super::*;
use crate::app_session::home_cache;
use crate::app_session::lists::{ListedProject, ListedThread};
use ComputerStatusKind::*;

/// A case name, what the phone remembers, each computer's state, and where a new thread goes.
type PlaceCase<'a> = (
    &'a str,
    Recents,
    &'a [(&'a str, ComputerStatusKind)],
    Option<&'a str>,
);

fn thread(id: &str, project: Option<(&str, &str)>, updated: i64) -> ListedThread {
    ListedThread {
        id: id.into(),
        title: format!("Title {id}"),
        project_id: project.map(|(id, _)| id.into()),
        project: project.map(|(_, name)| name.into()),
        updated,
        ..ListedThread::default()
    }
}

fn source(
    id: &str,
    kind: ComputerStatusKind,
    threads: Vec<ListedThread>,
    projects: &[(&str, &str)],
) -> Source {
    Source {
        id: id.into(),
        name: format!("Computer {id}"),
        kind: Some(kind),
        listed: Arc::new(Listed {
            threads,
            projects: projects
                .iter()
                .map(|(id, name)| ListedProject {
                    id: (*id).into(),
                    name: (*name).into(),
                })
                .collect(),
        }),
        live: true,
        ..Source::default()
    }
}

fn bot(id: &str, needs_owner: bool, last_at: Option<i64>) -> MobileBotRow {
    MobileBotRow {
        id: id.into(),
        name: id.into(),
        colour: 0,
        appearance: String::new(),
        face_layers: Vec::new(),
        description: None,
        status: None,
        state: None,
        last_outcome: None,
        face_drawn: false,
        unread: 0,
        last_text: None,
        last_at,
        last_from_owner: false,
        needs_owner,
        usage: None,
    }
}

fn keys(rows: &[MobileHomeThread]) -> Vec<(&str, bool)> {
    rows.iter()
        .map(|row| (row.key.as_str(), row.available))
        .collect()
}

#[test]
fn threads_from_every_computer_merge_newest_first_with_pins_on_top() {
    let mut pinned = thread("p", None, 1);
    pinned.pinned = true;
    let mut archived = thread("gone", None, 99);
    archived.archived = true;
    let sources = [
        source(
            "a",
            Online,
            vec![thread("t1", None, 10), pinned, archived],
            &[],
        ),
        source(
            "b",
            Online,
            vec![thread("t1", None, 20), thread("t2", None, 5)],
            &[],
        ),
        source("c", Offline, vec![thread("t3", None, 15)], &[]),
        source("d", AccessDenied, vec![thread("t4", None, 30)], &[]),
        source("e", UpdateNeeded, vec![thread("t5", None, 1)], &[]),
    ];
    let view = merge(&sources, &Recents::default());
    assert_eq!(
        keys(&view.threads),
        vec![
            ("a:p", true),
            ("b:t1", true),
            // An offline computer's threads stay, but open nothing.
            ("c:t3", false),
            ("a:t1", true),
            ("b:t2", true),
            ("e:t5", false),
        ],
        "a computer that refused the phone shows no threads"
    );
    assert_eq!(keys(&view.archived), vec![("a:gone", true)]);
    assert_eq!(view.computers.len(), 5);
    assert_eq!(
        view.computers.iter().find(|c| c.id == "d").unwrap().threads,
        0
    );
}

#[test]
fn a_computer_that_cant_be_reached_shows_no_status_on_its_rows() {
    let mut busy = thread("t", None, 5);
    busy.activity = Some("Working");
    busy.since = Some(1);
    busy.unread = true;
    for (kind, live) in [
        (Online, true),
        (Connecting, true),
        (Offline, false),
        (UpdateNeeded, false),
    ] {
        let mut computer = source("a", kind, vec![busy.clone()], &[]);
        let mut row = bot("scout", true, Some(3));
        row.state = Some("working".into());
        row.unread = 4;
        row.face_layers = vec!["mouse-working-body-blue.webp".into()];
        computer.bots = vec![row];
        let view = merge(&[computer], &Recents::default());
        let thread = &view.threads[0];
        assert_eq!(
            (
                thread.activity.is_some(),
                thread.since.is_some(),
                thread.unread
            ),
            (live, live, live),
            "{kind:?}"
        );
        let bot = &view.bots[0].bot;
        assert_eq!(
            (bot.state.is_some(), bot.needs_owner, bot.unread > 0),
            (live, live, live),
            "{kind:?}"
        );
        assert_eq!(bot.face_layers[0].contains("-idle-"), !live, "{kind:?}");
    }
}

#[test]
fn a_project_on_several_computers_is_one_entry_and_new_threads_go_where_they_should() {
    let mousse = |id| Some((id, "mousse-mobile"));
    let cases: &[PlaceCase] = &[
        // Nothing remembered: the computer with the project's newest thread.
        (
            "newest",
            Recents::default(),
            &[("a", Online), ("b", Online)],
            Some("b"),
        ),
        // The computer last used for it wins over the newest.
        (
            "remembered",
            Recents {
                last: None,
                projects: vec![("mousse-mobile".into(), "a".into())],
            },
            &[("a", Online), ("b", Online)],
            Some("a"),
        ),
        // Remembered but offline: the next best that can be reached.
        (
            "remembered offline",
            Recents {
                last: None,
                projects: vec![("mousse-mobile".into(), "a".into())],
            },
            &[("a", Offline), ("b", Online)],
            Some("b"),
        ),
        // Still connecting counts as reachable.
        (
            "connecting",
            Recents::default(),
            &[("a", Online), ("b", Connecting)],
            Some("b"),
        ),
        // Nowhere to run it now.
        (
            "all offline",
            Recents::default(),
            &[("a", Offline), ("b", Offline)],
            None,
        ),
    ];
    for (name, recents, kinds, preferred) in cases {
        let sources: Vec<Source> = kinds
            .iter()
            .map(|(id, kind)| {
                let (project_id, updated) = if *id == "a" { ("pa", 10) } else { ("pb", 20) };
                // Desktop names the same repository differently in case on another computer.
                let name = if *id == "a" {
                    "mousse-mobile"
                } else {
                    "Mousse-Mobile"
                };
                source(
                    id,
                    *kind,
                    vec![thread(
                        "t",
                        mousse(project_id).map(|(p, _)| (p, name)),
                        updated,
                    )],
                    &[(project_id, name)],
                )
            })
            .collect();
        let view = merge(&sources, recents);
        assert_eq!(view.projects.len(), 1, "{name}");
        let project = &view.projects[0];
        assert_eq!(project.threads, 2, "{name}");
        assert_eq!(project.places.len(), 2, "{name}");
        let chosen: Vec<_> = project
            .places
            .iter()
            .filter(|p| p.preferred)
            .map(|p| p.computer.as_str())
            .collect();
        assert_eq!(
            chosen,
            preferred.iter().copied().collect::<Vec<_>>(),
            "{name}"
        );
        if preferred.is_some() {
            assert!(
                project.places[0].preferred,
                "{name}: the preferred place comes first"
            );
        }
        // "Last used" only where this phone last started one, never for a fallback choice.
        let last_used: Vec<_> = project
            .places
            .iter()
            .filter(|p| p.last_used)
            .map(|p| p.computer.as_str())
            .collect();
        let want: Vec<&str> = if *name == "remembered" {
            vec!["a"]
        } else {
            vec![]
        };
        assert_eq!(last_used, want, "{name}");
        let project_ids: Vec<_> = project
            .places
            .iter()
            .map(|p| (p.computer.as_str(), p.project_id.as_deref()))
            .collect();
        assert!(
            project_ids.contains(&("a", Some("pa"))) && project_ids.contains(&("b", Some("pb"))),
            "{name}"
        );
    }
}

#[test]
fn projects_are_recent_first_and_a_thread_in_no_project_goes_where_the_phone_last_started_one() {
    let sources = [
        source(
            "a",
            Online,
            vec![thread("t", Some(("p1", "website")), 50)],
            &[("p1", "website"), ("p2", "zeta")],
        ),
        source(
            "b",
            Online,
            vec![thread("t", Some(("q1", "api")), 90)],
            &[("q1", "api"), ("q2", "alpha")],
        ),
    ];
    let view = merge(&sources, &Recents::default());
    let names: Vec<_> = view.projects.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, vec!["api", "website", "alpha", "zeta"]);
    // Four projects, four colours, and each thread wears its project's.
    let hues: std::collections::HashSet<_> = view.projects.iter().map(|p| p.hue).collect();
    assert_eq!(hues.len(), 4);
    for row in &view.threads {
        let project = view
            .projects
            .iter()
            .find(|p| Some(&p.key) == row.project_key.as_ref())
            .unwrap();
        assert_eq!(row.hue, project.hue, "{}", row.key);
    }
    let anywhere: Vec<_> = view
        .anywhere
        .iter()
        .map(|p| (p.computer.as_str(), p.preferred, p.project_id.is_none()))
        .collect();
    assert_eq!(anywhere, vec![("b", true, true), ("a", false, true)]);
    let view = merge(
        &sources,
        &Recents {
            last: Some("a".into()),
            projects: Vec::new(),
        },
    );
    assert_eq!(view.anywhere[0].computer, "a");
    assert!(view.anywhere[0].preferred);
}

#[test]
fn bots_from_every_computer_merge_those_waiting_first_then_latest() {
    let mut a = source("a", Online, Vec::new(), &[]);
    a.bots = vec![bot("scout", false, Some(5)), bot("pip", true, Some(1))];
    a.bots_live = true;
    let mut b = source("b", Offline, Vec::new(), &[]);
    b.bots = vec![bot("juno", false, Some(9)), bot("quiet", false, None)];
    let view = merge(&[a, b], &Recents::default());
    let rows: Vec<_> = view
        .bots
        .iter()
        .map(|row| (row.key.as_str(), row.available))
        .collect();
    assert_eq!(
        rows,
        vec![
            ("a:pip", true),
            ("b:juno", false),
            ("a:scout", true),
            ("b:quiet", false)
        ]
    );
    assert!(!view.bots_loading, "an offline computer is not loading");
}

#[test]
fn loading_lasts_until_each_reachable_computer_sent_its_lists() {
    let mut connecting = source("a", Connecting, Vec::new(), &[]);
    connecting.live = false;
    let offline = source("b", Offline, Vec::new(), &[]);
    assert!(merge(&[connecting.clone(), offline.clone()], &Recents::default()).loading);
    connecting.live = true;
    assert!(!merge(&[connecting, offline], &Recents::default()).loading);
}

#[test]
fn project_tiles_are_stable_letters_and_hues() {
    let tiles: Vec<_> = [
        "mousse-client",
        "mousse",
        "website",
        "my app",
        "",
        "über_tool",
    ]
    .iter()
    .map(|name| monogram(name))
    .collect();
    assert_eq!(tiles, vec!["MC", "MO", "WE", "MA", "", "ÜT"]);
    // Desktop's own numbers (`projectHues` run in node), less one: the phone counts hues from 0.
    assert_eq!(preferred_hue("studio:p-mobile"), 3);
    assert_eq!(preferred_hue("über-ünïcode-✓"), 2);
    assert_eq!(preferred_hue("a-very-long-project-id-0123456789abcdef"), 2);
    let ids = [
        ("dash", "studio:p-dash"),
        ("mobile", "studio:p-mobile"),
        ("mousse", "studio:p-mousse"),
        ("net", "studio:p-net"),
        ("blog", "laptop:l-blog"),
        ("trips", "laptop:l-trips"),
        ("backup", "nas:n-backup"),
        ("media", "nas:n-media"),
    ];
    let hues = project_hues(ids);
    let want = [
        ("blog", 3),
        ("trips", 1),
        ("backup", 2),
        ("media", 4),
        ("dash", 5),
        ("mobile", 0),
        ("mousse", 3),
        ("net", 0),
    ];
    for (key, hue) in want {
        assert_eq!(hues[key], hue, "{key}");
    }
    // The first six all differ, whatever their hashes say.
    let first: std::collections::HashSet<_> =
        ["blog", "trips", "backup", "media", "dash", "mobile"]
            .map(|key| hues[key])
            .into();
    assert_eq!(first.len(), usize::from(HUES));
}

fn scratch() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "home-cache-{}",
        super::super::rpc::request_id().unwrap()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_saved_copy_keeps_rows_without_statuses_and_stays_bounded() {
    let dir = scratch();
    let mut working = thread("busy", Some(("p", "proj")), 10);
    working.activity = Some("Working");
    working.since = Some(5);
    working.unread = true;
    let mut face = bot("scout", true, Some(3));
    face.state = Some("working".into());
    face.face_layers = vec![
        "mouse-working-body-blue.webp".into(),
        "mouse-working-eyes-dot.webp".into(),
    ];
    let listed = Listed {
        threads: vec![working],
        projects: vec![ListedProject {
            id: "p".into(),
            name: "proj".into(),
        }],
    };
    home_cache::save(&dir, "computer", &listed, &[face], 1234).unwrap();
    let (saved, bots, at) = home_cache::load(&dir, "computer").unwrap();
    assert_eq!(at, 1234);
    assert_eq!(saved.projects, listed.projects);
    let row = &saved.threads[0];
    assert_eq!(
        (row.id.as_str(), row.activity, row.since, row.unread),
        ("busy", None, None, false)
    );
    assert_eq!(bots[0].state, None);
    assert!(!bots[0].needs_owner);
    assert_eq!(
        bots[0].face_layers,
        vec!["mouse-idle-body-blue.webp", "mouse-idle-eyes-dot.webp"]
    );
    assert!(home_cache::load(&dir, "another").is_none());

    // Thousands of long rows, as long as a row may be: newest kept, file within its size.
    let long = |c: &str| c.repeat(600);
    let many = Listed {
        threads: (0..5_000)
            .map(|i| ListedThread {
                title: long("x"),
                project_id: Some(long("p")),
                project: Some(long("n")),
                archived: i % 3 == 2,
                ..thread(&format!("t{i}-{}", long("i")), None, 5_000 - i)
            })
            .collect(),
        projects: Vec::new(),
    };
    home_cache::save(&dir, "big", &many, &[], 1).unwrap();
    let size = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().metadata().unwrap().len())
        .max()
        .unwrap();
    assert!(size <= home_cache::MAX_BYTES as u64, "{size}");
    let (kept, _, _) = home_cache::load(&dir, "big").unwrap();
    assert!(kept.threads.len() <= home_cache::MAX_THREADS && !kept.threads.is_empty());
    assert!(
        kept.threads[0].id.starts_with("t0-"),
        "the newest rows are the ones kept"
    );

    // Forget removes one computer's copy and what the phone remembered of it.
    let mut recents = Recents::default();
    recents.used("computer", Some("proj"));
    recents.used("big", Some("other"));
    home_cache::save_recents(&dir, &recents).unwrap();
    home_cache::forget(&dir, "computer").unwrap();
    assert!(home_cache::load(&dir, "computer").is_none());
    assert!(home_cache::load(&dir, "big").is_some());
    let left = home_cache::load_recents(&dir);
    assert_eq!(
        left.projects,
        vec![("other".to_string(), "big".to_string())]
    );
    assert_eq!(left.last.as_deref(), Some("big"));
    std::fs::remove_dir_all(dir).unwrap();
}
