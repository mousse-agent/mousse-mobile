//! The phone's one home: every paired computer's threads, projects and bots merged into one view.
//! Pure, so the rules are tested as tables (`home_tests.rs`) and demo mode runs the same code.

use super::lists::{Listed, ListedThread};
use super::MobileBotRow;
use crate::{CallFailureKind, ComputerStatusKind};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

/// The home lists at most this many threads; older ones stay one search away on the computer.
pub(crate) const MAX_THREADS: usize = 2_000;
pub(crate) const MAX_ARCHIVED: usize = 500;
/// Project tile hues, as desktop's six project colours (`design/mobile-tokens.json` `projectHues`).
pub(crate) const HUES: u8 = 6;

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileHomeComputer {
    pub id: String,
    pub name: String,
    pub kind: ComputerStatusKind,
    /// Its lists arrived over the live connection in this session.
    pub live: bool,
    /// Shown from the copy saved then (Unix milliseconds) until its lists arrive.
    pub saved_at: Option<i64>,
    pub failure: Option<CallFailureKind>,
    pub reason: Option<String>,
    pub threads: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileHomeThread {
    /// `<computer>:<thread>`, unique across computers.
    pub key: String,
    pub computer: String,
    pub computer_name: String,
    pub id: String,
    pub title: String,
    pub project: Option<String>,
    /// The merged project (`MobileHomeProject.key`).
    pub project_key: Option<String>,
    /// The project tile: one or two letters and one of `HUES` colours.
    pub monogram: String,
    pub hue: u8,
    /// The core's activity word: `Working`, `Input`, `Waiting`, `Paused`, `Done`, `Failed`.
    pub activity: Option<String>,
    /// When that activity began, Unix milliseconds ("Working 5m").
    pub since: Option<i64>,
    /// `updatedAt`, Unix milliseconds (0 when unknown).
    pub updated: i64,
    pub pinned: bool,
    /// Finished while nobody looked: desktop's unseen "Done".
    pub unread: bool,
    /// False while its computer is offline: shown from the saved copy and opens nothing.
    pub available: bool,
    /// The provider instance and model chosen for it, when one was (for its provider mark).
    pub provider: Option<String>,
    pub model: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileProjectPlace {
    pub computer: String,
    pub computer_name: String,
    /// The project's id on that computer; none for a thread in no project.
    pub project_id: Option<String>,
    pub available: bool,
    /// Where a new thread goes unless the person picks another.
    pub preferred: bool,
    /// This phone last started a thread for it here (the reason it is preferred, when it is).
    #[uniffi(default)]
    pub last_used: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileHomeProject {
    /// One entry per project, however many computers have it.
    pub key: String,
    pub name: String,
    pub monogram: String,
    pub hue: u8,
    /// Its newest thread on any computer, Unix milliseconds (0: none).
    pub updated: i64,
    pub threads: u32,
    /// The computers that have it, the preferred one first.
    pub places: Vec<MobileProjectPlace>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MobileHomeBot {
    /// `<computer>:<bot>`, unique across computers.
    pub key: String,
    pub computer: String,
    pub computer_name: String,
    pub bot: MobileBotRow,
    pub available: bool,
}

#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct MobileHomeView {
    pub revision: u64,
    pub computers: Vec<MobileHomeComputer>,
    /// Pinned first, then newest, from every computer.
    pub threads: Vec<MobileHomeThread>,
    pub archived: Vec<MobileHomeThread>,
    /// Recent first.
    pub projects: Vec<MobileHomeProject>,
    /// Where a thread in no project can run, the preferred computer first.
    pub anywhere: Vec<MobileProjectPlace>,
    pub bots: Vec<MobileHomeBot>,
    /// A computer that can be reached has not sent its threads yet.
    pub loading: bool,
    pub bots_loading: bool,
    /// Why there are no bots (`No bots shared with this phone.`), when every computer says so.
    pub bots_reason: Option<String>,
}

/// One computer as the home knows it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Source {
    pub id: String,
    pub name: String,
    pub kind: Option<ComputerStatusKind>,
    pub listed: Arc<Listed>,
    pub live: bool,
    pub saved_at: Option<i64>,
    pub failure: Option<CallFailureKind>,
    pub reason: Option<String>,
    pub bots: Vec<MobileBotRow>,
    pub bots_live: bool,
    pub bots_reason: Option<String>,
}

impl Source {
    fn kind(&self) -> ComputerStatusKind {
        self.kind.unwrap_or(ComputerStatusKind::Offline)
    }

    fn available(&self) -> bool {
        matches!(
            self.kind(),
            ComputerStatusKind::Online | ComputerStatusKind::Connecting
        )
    }

    /// A computer that refused this phone shows nothing; Settings says why.
    fn shown(&self) -> bool {
        self.kind() != ComputerStatusKind::AccessDenied
    }
}

/// Where this phone last started threads: per project, and overall. Newest first, bounded.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Recents {
    #[serde(default)]
    pub last: Option<String>,
    #[serde(default)]
    pub projects: Vec<(String, String)>,
}

pub(crate) const MAX_RECENTS: usize = 100;

impl Recents {
    pub fn used(&mut self, computer: &str, project: Option<&str>) {
        self.last = Some(computer.to_owned());
        if let Some(key) = project {
            self.projects.retain(|(known, _)| known != key);
            self.projects
                .insert(0, (key.to_owned(), computer.to_owned()));
            self.projects.truncate(MAX_RECENTS);
        }
    }

    pub fn forget(&mut self, computer: &str) {
        if self.last.as_deref() == Some(computer) {
            self.last = None;
        }
        self.projects.retain(|(_, used)| used != computer);
    }

    fn for_project(&self, key: &str) -> Option<&str> {
        self.projects
            .iter()
            .find(|(known, _)| known == key)
            .map(|(_, computer)| computer.as_str())
    }
}

/// Projects match across computers by name, ignoring case: the phone is not sent the Git remotes
/// desktop matches by (docs/phone-home.md).
pub(crate) fn project_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Desktop's project monogram: the first letters of the first two words, else the first two letters.
pub(crate) fn monogram(name: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| c == '-' || c == '_' || c == '.' || c.is_whitespace())
        .filter(|word| !word.is_empty())
        .collect();
    let letters: String = match words.as_slice() {
        [] => String::new(),
        [one] => one
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(2)
            .collect(),
        [first, second, ..] => first
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(1)
            .chain(second.chars().filter(|c| c.is_alphanumeric()).take(1))
            .collect(),
    };
    letters.to_uppercase()
}

/// Each project's tile hue (0 to 5, for `hue1` to `hue6`), keyed by project key, as desktop colours projects
/// (`projectHues`): a project's own hue comes from its id; when an earlier project already has it, the project takes
/// the next free one, so up to six projects all differ; past six, each hue is used once more before any a third time.
/// Desktop has no creation time for another computer's projects and places them by id, as here.
pub(crate) fn project_hues<'a>(
    projects: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> HashMap<String, u8> {
    let mut ordered: Vec<(&str, &str)> = projects.into_iter().collect();
    ordered.sort_by(|a, b| a.1.cmp(b.1).then_with(|| a.0.cmp(b.0)));
    let mut hues = HashMap::new();
    let mut taken = [false; HUES as usize];
    for (key, id) in ordered {
        if hues.contains_key(key) {
            continue;
        }
        if taken.iter().all(|used| *used) {
            taken = [false; HUES as usize];
        }
        let mut hue = preferred_hue(id);
        while taken[usize::from(hue)] {
            hue = (hue + 1) % HUES;
        }
        taken[usize::from(hue)] = true;
        hues.insert(key.to_owned(), hue);
    }
    hues
}

/// Desktop's `preferredHue`: a times-31 hash of the id's UTF-16 units as a signed 32-bit number, the same on both phones.
pub(crate) fn preferred_hue(id: &str) -> u8 {
    let hash = id.encode_utf16().fold(0i32, |hash, unit| {
        hash.wrapping_mul(31).wrapping_add(i32::from(unit))
    });
    (i64::from(hash).abs() % i64::from(HUES)) as u8
}

/// A row of a computer that can't be reached now shows no status: what it says may no longer be true.
fn thread_row(source: &Source, row: &ListedThread) -> MobileHomeThread {
    let key = row.project.as_deref().map(project_key);
    let live = source.available();
    MobileHomeThread {
        key: format!("{}:{}", source.id, row.id),
        computer: source.id.clone(),
        computer_name: source.name.clone(),
        id: row.id.clone(),
        title: row.title.clone(),
        project: row.project.clone(),
        monogram: row.project.as_deref().map(monogram).unwrap_or_default(),
        hue: 0,
        project_key: key,
        activity: row.activity.filter(|_| live).map(str::to_owned),
        since: row.since.filter(|_| live),
        updated: row.updated,
        pinned: row.pinned,
        unread: row.unread && live,
        available: live,
        provider: row.provider.clone(),
        model: row.model.clone(),
    }
}

fn newest_first(a: &MobileHomeThread, b: &MobileHomeThread) -> std::cmp::Ordering {
    b.pinned
        .cmp(&a.pinned)
        .then_with(|| b.updated.cmp(&a.updated))
        .then_with(|| a.computer_name.cmp(&b.computer_name))
        .then_with(|| a.key.cmp(&b.key))
}

/// Puts the preferred place first: the computer this phone last used for it, else the one with
/// its newest thread, else the first by name; only computers that can be reached are preferred.
fn prefer(places: &mut [MobileProjectPlace], last: Option<&str>, newest: &HashMap<String, i64>) {
    places.sort_by(|a, b| {
        b.available
            .cmp(&a.available)
            .then_with(|| a.computer_name.cmp(&b.computer_name))
            .then_with(|| a.computer.cmp(&b.computer))
    });
    let remembered = places
        .iter()
        .position(|place| place.available && Some(place.computer.as_str()) == last);
    if let Some(index) = remembered {
        places[index].last_used = true;
    }
    let index = remembered.or_else(|| {
        places
            .iter()
            .enumerate()
            .filter(|(_, place)| place.available)
            .max_by(|(ai, a), (bi, b)| {
                let at =
                    |place: &MobileProjectPlace| newest.get(&place.computer).copied().unwrap_or(0);
                at(a).cmp(&at(b)).then_with(|| bi.cmp(ai))
            })
            .map(|(index, _)| index)
    });
    if let Some(index) = index {
        places[index].preferred = true;
        places[..=index].rotate_right(1);
    }
}

pub(crate) fn merge(sources: &[Source], recents: &Recents) -> MobileHomeView {
    let mut sources: Vec<&Source> = sources.iter().collect();
    sources.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    let mut view = MobileHomeView::default();
    struct Project {
        name: String,
        updated: i64,
        threads: u32,
        /// Per computer: its project id there and that project's newest thread.
        places: Vec<(usize, String, i64)>,
    }
    let mut projects: Vec<Project> = Vec::new();
    let mut by_key: HashMap<String, usize> = HashMap::new();
    let mut newest_anywhere: HashMap<String, i64> = HashMap::new();
    let mut bots_reasons = Vec::new();
    for (index, source) in sources.iter().enumerate() {
        let shown = source.shown();
        let threads = if shown {
            source
                .listed
                .threads
                .iter()
                .filter(|row| !row.archived)
                .count()
        } else {
            0
        };
        view.computers.push(MobileHomeComputer {
            id: source.id.clone(),
            name: source.name.clone(),
            kind: source.kind(),
            live: source.live,
            saved_at: (!source.live).then_some(source.saved_at).flatten(),
            failure: source.failure,
            reason: source.reason.clone(),
            threads: threads as u32,
        });
        if !shown {
            continue;
        }
        if source.available() && !source.live && source.failure.is_none() {
            view.loading = true;
        }
        if source.available() && !source.bots_live && source.failure.is_none() {
            view.bots_loading = true;
        }
        if let Some(reason) = &source.bots_reason {
            bots_reasons.push(reason.clone());
        }
        let mut newest_here: HashMap<&str, i64> = HashMap::new();
        for row in &source.listed.threads {
            let home = thread_row(source, row);
            if row.archived {
                view.archived.push(home);
                continue;
            }
            if let Some(id) = &row.project_id {
                let at = newest_here.entry(id).or_default();
                *at = (*at).max(row.updated);
            }
            let at = newest_anywhere.entry(source.id.clone()).or_default();
            *at = (*at).max(row.updated);
            view.threads.push(home);
        }
        for project in &source.listed.projects {
            let key = project_key(&project.name);
            if key.is_empty() {
                continue;
            }
            let updated = newest_here.get(project.id.as_str()).copied().unwrap_or(0);
            let threads = source
                .listed
                .threads
                .iter()
                .filter(|row| !row.archived && row.project_id.as_deref() == Some(&project.id))
                .count() as u32;
            let slot = *by_key.entry(key).or_insert_with(|| {
                projects.push(Project {
                    name: project.name.clone(),
                    updated: 0,
                    threads: 0,
                    places: Vec::new(),
                });
                projects.len() - 1
            });
            let merged = &mut projects[slot];
            merged.updated = merged.updated.max(updated);
            merged.threads += threads;
            match merged.places.iter_mut().find(|(at, _, _)| *at == index) {
                // Two projects of one name on one computer: the busier one takes new threads.
                Some(place) if place.2 < updated => *place = (index, project.id.clone(), updated),
                Some(_) => {}
                None => merged.places.push((index, project.id.clone(), updated)),
            }
        }
    }
    view.threads.sort_by(newest_first);
    view.threads.truncate(MAX_THREADS);
    view.archived.sort_by(newest_first);
    view.archived.truncate(MAX_ARCHIVED);

    let place = |index: usize, project_id: Option<String>| {
        let source = sources[index];
        MobileProjectPlace {
            computer: source.id.clone(),
            computer_name: source.name.clone(),
            project_id,
            available: source.available(),
            preferred: false,
            last_used: false,
        }
    };
    let mut merged: Vec<MobileHomeProject> = projects
        .into_iter()
        .map(|project| {
            let key = project_key(&project.name);
            let newest: HashMap<String, i64> = project
                .places
                .iter()
                .map(|(index, _, at)| (sources[*index].id.clone(), *at))
                .collect();
            let mut places: Vec<_> = project
                .places
                .into_iter()
                .map(|(index, id, _)| place(index, Some(id)))
                .collect();
            prefer(&mut places, recents.for_project(&key), &newest);
            MobileHomeProject {
                monogram: monogram(&project.name),
                hue: 0,
                key,
                name: project.name,
                updated: project.updated,
                threads: project.threads,
                places,
            }
        })
        .collect();
    // A project's id is its first place's, qualified with the computer, as desktop qualifies another computer's ids.
    let ids: Vec<(String, String)> = merged
        .iter()
        .filter_map(|project| {
            let first = project
                .places
                .iter()
                .filter_map(|place| {
                    Some(format!(
                        "{}:{}",
                        place.computer,
                        place.project_id.as_deref()?
                    ))
                })
                .min()?;
            Some((project.key.clone(), first))
        })
        .collect();
    let hues = project_hues(ids.iter().map(|(key, id)| (key.as_str(), id.as_str())));
    let hue_of = |key: Option<&str>| {
        key.map_or(0, |key| {
            hues.get(key).copied().unwrap_or_else(|| preferred_hue(key))
        })
    };
    for project in &mut merged {
        project.hue = hue_of(Some(&project.key));
    }
    for thread in view.threads.iter_mut().chain(view.archived.iter_mut()) {
        thread.hue = hue_of(thread.project_key.as_deref());
    }
    merged.sort_by(|a, b| {
        b.updated
            .cmp(&a.updated)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    view.projects = merged;

    let mut anywhere: Vec<_> = sources
        .iter()
        .enumerate()
        .filter(|(_, source)| source.shown())
        .map(|(index, _)| place(index, None))
        .collect();
    prefer(&mut anywhere, recents.last.as_deref(), &newest_anywhere);
    view.anywhere = anywhere;

    for source in &sources {
        if !source.shown() {
            continue;
        }
        for bot in &source.bots {
            view.bots.push(MobileHomeBot {
                key: format!("{}:{}", source.id, bot.id),
                computer: source.id.clone(),
                computer_name: source.name.clone(),
                bot: if source.available() {
                    bot.clone()
                } else {
                    super::home_cache::at_rest(bot)
                },
                available: source.available(),
            });
        }
    }
    view.bots.sort_by(|a, b| {
        b.bot
            .needs_owner
            .cmp(&a.bot.needs_owner)
            .then_with(|| b.bot.last_at.cmp(&a.bot.last_at))
            .then_with(|| a.bot.name.to_lowercase().cmp(&b.bot.name.to_lowercase()))
            .then_with(|| a.key.cmp(&b.key))
    });
    if view.bots.is_empty() && !bots_reasons.is_empty() {
        view.bots_reason = bots_reasons.into_iter().next();
    }
    view
}

#[cfg(test)]
#[path = "home_tests.rs"]
mod tests;
