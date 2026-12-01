//! The emoji a phone composer offers: Unicode's fully-qualified emoji (Emoji 15.1, `emoji-test.txt`) in Unicode's
//! groups and order, without skin-tone or hair variants (as desktop), embedded once for both phones. The list is
//! written by `scripts/generate-emoji.py`; its Unicode License v3 notice is `assets/licenses/UNICODE-LICENSE.txt`,
//! which both apps ship.
//!
//! Each phone draws emoji with its system font, so it asks only for the ones that font has: iOS by the Emoji version
//! its OS supports ([`emoji_version_for_ios`]), Android by checking each glyph once.
use std::sync::OnceLock;

const DATA: &str = include_str!("emoji/emoji.txt");
/// A search answers one row of a picker at most.
const MAX_RESULTS: usize = 200;
/// Longer than any emoji name; what follows is ignored.
const MAX_QUERY: usize = 64;
/// How many recent emoji a phone keeps.
const MAX_RECENT: usize = 32;
/// Longer than any emoji in the list (the longest flags and families are 28 bytes).
const MAX_EMOJI_BYTES: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileEmoji {
    pub emoji: String,
    /// Unicode's name, such as `grinning face` or `flag: Japan`: what a screen reader says for it.
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileEmojiGroup {
    /// `smileys`, `people`, `animals`, `food`, `travel`, `activities`, `objects`, `symbols` or `flags`.
    pub id: String,
    pub title: String,
    pub items: Vec<MobileEmoji>,
}

struct Entry {
    emoji: &'static str,
    name: &'static str,
    /// The Emoji version that added it, in tenths (`12.1` is 121).
    version: u16,
    group: usize,
    /// The name's words, lower-cased and without accents, for search.
    words: Vec<String>,
}

struct Catalog {
    groups: Vec<(&'static str, &'static str)>,
    entries: Vec<Entry>,
    /// The newest Emoji version in the list, in tenths.
    newest: u16,
}

fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| parse(DATA))
}

/// Reads the generated list: `# ` comments, `@<id>\t<title>` group lines, and `<emoji>\t<version>\t<name>` rows.
/// A row that doesn't read is left out; the tests check that none is.
fn parse(data: &'static str) -> Catalog {
    let mut catalog = Catalog {
        groups: Vec::new(),
        entries: Vec::new(),
        newest: 0,
    };
    for line in data.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() || line.starts_with("# ") {
            continue;
        }
        if let Some(group) = line.strip_prefix('@') {
            if let Some((id, title)) = group.split_once('\t') {
                catalog.groups.push((id, title));
            }
            continue;
        }
        let mut fields = line.splitn(3, '\t');
        let (Some(emoji), Some(version), Some(name)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let (Some(version), Some(group)) = (tenths(version), catalog.groups.len().checked_sub(1))
        else {
            continue;
        };
        catalog.newest = catalog.newest.max(version);
        catalog.entries.push(Entry {
            emoji,
            name,
            version,
            group,
            words: words(name),
        });
    }
    catalog
}

/// `"12.1"` as 121. Emoji versions have one digit after the point.
fn tenths(version: &str) -> Option<u16> {
    let (major, minor) = version.split_once('.')?;
    let minor: u16 = minor.parse().ok().filter(|minor| *minor < 10)?;
    major
        .parse::<u16>()
        .ok()?
        .checked_mul(10)?
        .checked_add(minor)
}

/// A caller's highest Emoji version in tenths; none means every emoji in the list.
fn limit_of(max_version: Option<f64>) -> u16 {
    match max_version {
        None => u16::MAX,
        Some(version) if version.is_finite() && version > 0.0 => {
            (version * 10.0).round().min(u16::MAX as f64) as u16
        }
        Some(_) => 0,
    }
}

fn fold(c: char) -> char {
    match c {
        'à'..='å' => 'a',
        'ç' => 'c',
        'è'..='ë' => 'e',
        'ì'..='ï' => 'i',
        'ñ' => 'n',
        'ò'..='ö' | 'ø' => 'o',
        'ù'..='ü' => 'u',
        'ý' | 'ÿ' => 'y',
        _ => c,
    }
}

/// Lower-cased words without accents; anything that isn't a letter or digit separates them (`flag: Côte d’Ivoire`
/// is `flag`, `cote`, `d`, `ivoire`).
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| {
            word.chars()
                .flat_map(char::to_lowercase)
                .map(fold)
                .collect()
        })
        .collect()
}

fn item(entry: &Entry) -> MobileEmoji {
    MobileEmoji {
        emoji: entry.emoji.to_owned(),
        name: entry.name.to_owned(),
    }
}

/// Every group in Unicode's order with the emoji up to `max_version` (an Emoji version such as `15.0`; none for all),
/// leaving out groups that end up empty.
#[uniffi::export]
pub fn emoji_groups(max_version: Option<f64>) -> Vec<MobileEmojiGroup> {
    let catalog = catalog();
    let limit = limit_of(max_version);
    let mut groups: Vec<MobileEmojiGroup> = catalog
        .groups
        .iter()
        .map(|(id, title)| MobileEmojiGroup {
            id: (*id).to_owned(),
            title: (*title).to_owned(),
            items: Vec::new(),
        })
        .collect();
    for entry in catalog
        .entries
        .iter()
        .filter(|entry| entry.version <= limit)
    {
        groups[entry.group].items.push(item(entry));
    }
    groups.retain(|group| !group.items.is_empty());
    groups
}

/// How well one typed word matches a name: the same word, the start of one, inside one.
fn tier(query: &str, words: &[String]) -> Option<u8> {
    words
        .iter()
        .filter_map(|word| {
            if word == query {
                Some(0)
            } else if word.starts_with(query) {
                Some(1)
            } else if word.contains(query) {
                Some(2)
            } else {
                None
            }
        })
        .min()
}

/// The emoji up to `max_version` whose name matches every typed word, at most `limit` (and never more than 200):
/// names with a typed word as a whole word first, then as the start of a word, then inside one. Among equals, shorter
/// names come first (`cat` before `cat face`), then Unicode's order.
#[uniffi::export]
pub fn emoji_search(query: String, limit: u32, max_version: Option<f64>) -> Vec<MobileEmoji> {
    let query: String = query.chars().take(MAX_QUERY).collect();
    let typed = words(&query);
    let limit = (limit as usize).min(MAX_RESULTS);
    if typed.is_empty() || limit == 0 {
        return Vec::new();
    }
    let version = limit_of(max_version);
    let mut found: Vec<(u8, usize, usize)> = catalog()
        .entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.version <= version)
        .filter_map(|(index, entry)| {
            let worst = typed
                .iter()
                .map(|word| tier(word, &entry.words))
                .try_fold(0, |worst, tier| tier.map(|tier| worst.max(tier)))?;
            Some((worst, entry.words.len(), index))
        })
        .collect();
    found.sort_unstable();
    let entries = &catalog().entries;
    found
        .into_iter()
        .take(limit)
        .map(|(_, _, index)| item(&entries[index]))
        .collect()
}

/// The recent emoji after a pick: the pick first, then the earlier ones without it, at most 32. Both phones keep the
/// list on the phone and pass it back here, so anything odd in what was stored (blanks, repeats, more than 32, long
/// strings) is dropped on the next pick.
#[uniffi::export]
pub fn emoji_recent_after(recent: Vec<String>, picked: String) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(MAX_RECENT);
    for emoji in std::iter::once(picked).chain(recent) {
        if out.len() == MAX_RECENT {
            break;
        }
        let emoji = emoji.trim();
        if !emoji.is_empty()
            && emoji.len() <= MAX_EMOJI_BYTES
            && !out.iter().any(|kept| kept == emoji)
        {
            out.push(emoji.to_owned());
        }
    }
    out
}

/// The newest Emoji version iOS `major.minor` draws, as Apple shipped them (each year's emoji in a spring `x.4`
/// release since iOS 15.4), capped at the newest in this list.
#[uniffi::export]
pub fn emoji_version_for_ios(major: u32, minor: u32) -> f64 {
    // From newest: the first iOS release that drew each Emoji version.
    const RELEASES: [((u32, u32), u16); 9] = [
        ((17, 4), 151),
        ((16, 4), 150),
        ((15, 4), 140),
        ((14, 5), 131),
        ((14, 2), 130),
        ((13, 2), 120),
        ((12, 1), 110),
        ((11, 1), 50),
        ((10, 2), 40),
    ];
    let tenths = RELEASES
        .iter()
        .find(|(release, _)| (major, minor) >= *release)
        .map_or(30, |(_, version)| *version);
    f64::from(tenths.min(catalog().newest)) / 10.0
}

#[cfg(test)]
#[path = "emoji_tests.rs"]
mod tests;
