use super::*;

fn names(found: &[MobileEmoji]) -> Vec<&str> {
    found.iter().map(|item| item.name.as_str()).collect()
}

fn at(version: Option<f64>) -> Vec<MobileEmoji> {
    emoji_groups(version)
        .into_iter()
        .flat_map(|group| group.items)
        .collect()
}

fn all() -> Vec<MobileEmoji> {
    at(None)
}

fn has(found: &[MobileEmoji], emoji: &str) -> bool {
    found.iter().any(|item| item.emoji == emoji)
}

#[test]
fn every_row_of_the_list_reads_into_its_group() {
    let rows = DATA
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with("# ") && !line.starts_with('@'))
        .count();
    let groups = emoji_groups(None);
    assert_eq!(
        groups
            .iter()
            .map(|group| group.id.as_str())
            .collect::<Vec<_>>(),
        [
            "smileys",
            "people",
            "animals",
            "food",
            "travel",
            "activities",
            "objects",
            "symbols",
            "flags"
        ]
    );
    assert_eq!(
        groups.iter().map(|group| group.items.len()).sum::<usize>(),
        rows,
        "a row that doesn't read would be lost silently"
    );
    assert!(rows > 1800, "the full list, not a sample: {rows}");
    // The keycap #️⃣ starts with '#', as comments do; it must still be read.
    assert!(has(&groups[7].items, "#\u{fe0f}\u{20e3}"));
    // Control: a row with a bad version or no group is left out, so the count above can fail.
    assert!(
        parse("# comment\nx\t1.0\tno group\n@g\tG\ny\tone\tbad version\nz\t1.0\tok\n")
            .entries
            .iter()
            .map(|entry| entry.name)
            .eq(["ok"])
    );
}

#[test]
fn leaves_out_skin_tones_hair_and_bare_components() {
    let part = |c: char| matches!(c as u32, 0x1F3FB..=0x1F3FF | 0x1F9B0..=0x1F9B3);
    // Control: the test sees a skin tone and a hair part when they are there.
    assert!("👍🏽".chars().any(part) && "👩‍🦰".chars().any(part));
    let all = all();
    let variants: Vec<_> = all
        .iter()
        .filter(|item| item.emoji.chars().any(part))
        .collect();
    assert!(variants.is_empty(), "{variants:?}");
    assert!(has(&all, "👍") && has(&all, "👩") && has(&all, "👱"));
}

#[test]
fn groups_hold_only_what_the_given_emoji_version_draws() {
    // lime is Emoji 15.1, shaking face 15.0, health worker 12.1, red heart 0.6.
    let rows: [(Option<f64>, &str, bool); 8] = [
        (None, "🍋\u{200d}🟩", true),
        (Some(15.1), "🍋\u{200d}🟩", true),
        (Some(15.0), "🍋\u{200d}🟩", false),
        (Some(15.0), "🫨", true),
        (Some(12.1), "🧑\u{200d}⚕\u{fe0f}", true),
        (Some(12.0), "🧑\u{200d}⚕\u{fe0f}", false),
        // Rounding noise below 12.1 still counts as 12.1.
        (Some(12.099_999_999), "🧑\u{200d}⚕\u{fe0f}", true),
        (Some(0.6), "❤\u{fe0f}", true),
    ];
    for (version, emoji, shown) in rows {
        assert_eq!(has(&at(version), emoji), shown, "{emoji} at {version:?}");
    }
    assert_eq!(at(None).len(), at(Some(99.0)).len());
    assert!(emoji_groups(Some(0.0)).is_empty());
    assert!(emoji_groups(Some(f64::NAN)).is_empty());
}

#[test]
fn search_puts_whole_words_first_then_word_starts_then_the_rest() {
    // In Unicode's order "heart on fire" and "firefighter" come before "fire", so an unsorted answer fails.
    let found = emoji_search("fire".into(), 20, None);
    assert_eq!(
        names(&found),
        [
            "fire",
            "fire engine",
            "fire extinguisher",
            "heart on fire",
            "firefighter",
            "fireworks",
            "firecracker",
            "man firefighter",
            "woman firefighter",
        ]
    );
    // Inside a word comes last: every name with a word starting "art" (artist) before those with it inside (heart).
    let art = emoji_search("art".into(), 200, None);
    let first_inside = art
        .iter()
        .position(|item| !words(&item.name).iter().any(|word| word.starts_with("art")))
        .expect("some names only contain art");
    assert!(art[..first_inside]
        .iter()
        .all(|item| words(&item.name).iter().any(|word| word.starts_with("art"))));
    assert!(art[first_inside..]
        .iter()
        .all(|item| !words(&item.name).iter().any(|word| word.starts_with("art"))));
    assert!(has(&art, "🫀"), "anatomical heart matches inside a word");
}

#[test]
fn search_needs_every_typed_word_in_any_order_and_any_case() {
    let red_heart = emoji_search("Red HEART".into(), 5, None);
    assert_eq!(
        red_heart.first().map(|item| item.emoji.as_str()),
        Some("❤\u{fe0f}")
    );
    assert_eq!(emoji_search("heart red".into(), 5, None), red_heart);
    // Control: one word that matches nothing empties the answer.
    assert!(emoji_search("red zzqx".into(), 5, None).is_empty());
    // While typing the last word, its start is enough.
    assert_eq!(
        emoji_search("red hea".into(), 1, None).first(),
        red_heart.first()
    );
}

#[test]
fn search_ignores_accents_on_both_sides() {
    let pinata = emoji_search("pinata".into(), 3, None);
    assert_eq!(names(&pinata), ["piñata"]);
    assert_eq!(emoji_search("PIÑATA".into(), 3, None), pinata);
    // Control: the name really has the accent, so folding is what found it.
    assert!(!pinata[0].name.is_ascii());
    assert!(names(&emoji_search("cote ivoire".into(), 3, None)).contains(&"flag: Côte d’Ivoire"));
}

#[test]
fn search_answers_are_bounded() {
    let matches = all()
        .iter()
        .filter(|item| words(&item.name).iter().any(|word| word.contains('a')))
        .count();
    // Control: the query matches more than the cap, so the cap is what stops it.
    assert!(matches > MAX_RESULTS, "{matches}");
    assert_eq!(emoji_search("a".into(), u32::MAX, None).len(), MAX_RESULTS);
    assert_eq!(emoji_search("a".into(), 7, None).len(), 7);
    assert!(emoji_search("a".into(), 0, None).is_empty());
    for blank in ["", "   ", "’ : !"] {
        assert!(emoji_search(blank.into(), 10, None).is_empty(), "{blank:?}");
    }
    // A query is cut at 64 characters and the rest ignored. Control: the word after the cut matches nothing, so this
    // finds "fire" only because the cut drops it.
    let cut = format!("{}zzqx", "fire ".repeat(13));
    assert_eq!(emoji_search(cut, 1, None)[0].name, "fire");
    let padded = format!("fire{}", " ".repeat(10_000));
    assert_eq!(emoji_search(padded, 1, None)[0].name, "fire");
}

#[test]
fn search_leaves_out_emoji_newer_than_the_given_version() {
    assert!(has(
        &emoji_search("lime".into(), 5, Some(15.1)),
        "🍋\u{200d}🟩"
    ));
    assert!(!has(
        &emoji_search("lime".into(), 5, Some(15.0)),
        "🍋\u{200d}🟩"
    ));
}

#[test]
fn ios_draws_each_years_emoji_from_its_spring_release() {
    // iOS version, the newest Emoji version it draws. Each threshold has the release just before it as a control.
    let rows = [
        ((15, 0), 13.1),
        ((15, 3), 13.1),
        ((15, 4), 14.0),
        ((16, 3), 14.0),
        ((16, 4), 15.0),
        ((17, 3), 15.0),
        ((17, 4), 15.1),
        // Newer systems draw newer emoji, but this list ends at 15.1.
        ((18, 4), 15.1),
        ((26, 0), 15.1),
        ((14, 4), 13.0),
        ((14, 5), 13.1),
    ];
    for ((major, minor), version) in rows {
        assert_eq!(
            emoji_version_for_ios(major, minor),
            version,
            "iOS {major}.{minor}"
        );
    }
}

#[test]
fn a_pick_goes_first_in_recent_once_and_the_list_stays_at_32() {
    let strings = |items: &[&str]| {
        items
            .iter()
            .map(|item| (*item).to_owned())
            .collect::<Vec<_>>()
    };
    // Earlier list, the pick, what is kept.
    let rows: [(&[&str], &str, &[&str]); 4] = [
        (&[], "👍", &["👍"]),
        (&["😀", "👍", "🎉"], "👍", &["👍", "😀", "🎉"]),
        // Odd things that were stored are dropped: blanks, repeats, spaces around, a very long string.
        (
            &["", "😀", "😀", " 🎉 ", &"x".repeat(65)],
            "🔥",
            &["🔥", "😀", "🎉"],
        ),
        // A blank pick changes nothing but the clean-up.
        (&["😀"], " ", &["😀"]),
    ];
    for (recent, picked, kept) in rows {
        assert_eq!(
            emoji_recent_after(strings(recent), picked.into()),
            strings(kept),
            "{recent:?} + {picked}"
        );
    }
    let full: Vec<String> = (0..40).map(|n| format!("e{n}")).collect();
    let after = emoji_recent_after(full.clone(), "new".into());
    assert_eq!(after.len(), MAX_RECENT);
    assert_eq!(after[0], "new");
    // Control: the oldest are the ones that go.
    assert_eq!(after[MAX_RECENT - 1], full[MAX_RECENT - 2]);
}
