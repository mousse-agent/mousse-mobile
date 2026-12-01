use super::super::bot_media::{bot_file_ref, bot_media, is_bot_file_ref, only_galleries, OUTSIDE};
use super::*;
use serde_json::json;

const BOT: &str = "bot-5f6a410ce4c1";
const FOLDER: &str = r"C:\Users\me\.mousse\profiles\p1\bots\files\bot-5f6a410ce4c1";

fn names(items: &[MobileMedia]) -> Vec<(&str, MobileMediaKind)> {
    items
        .iter()
        .map(|item| (item.name.as_str(), item.kind))
        .collect()
}

#[test]
fn a_local_picture_in_the_bots_folder_is_read_by_its_place() {
    let text = format!(
        "Before and after:\n\n![Chat screen]({FOLDER}\\gallery\\0.1.2\\android-before-after-chat.png)\n![](<{FOLDER}\\gallery\\with space.png>)"
    );
    let media = bot_media(&json!({"author":"bot"}), &text, BOT);
    assert_eq!(media.len(), 2);
    assert_eq!(media[0].kind, MobileMediaKind::Picture);
    assert_eq!(media[0].name, "Chat screen");
    assert_eq!(
        media[0].path.as_deref(),
        Some("gallery/0.1.2/android-before-after-chat.png")
    );
    assert_eq!(media[0].note, None);
    assert_eq!(media[1].name, "with space.png");
    assert_eq!(media[1].path.as_deref(), Some("gallery/with space.png"));
    // Must-fail control: without the folder the same picture is a note, never a read.
    let outside = bot_media(
        &json!({"author":"bot"}),
        r"![x](C:\Users\me\Desktop\shot.png)",
        BOT,
    );
    assert_eq!(outside[0].path, None);
    assert_eq!(outside[0].note.as_deref(), Some(OUTSIDE));
}

#[test]
fn a_file_url_and_a_posix_path_name_the_same_places() {
    let mac = "/Users/me/.mousse/profiles/p1/bots/files/bot-5f6a410ce4c1/shots/a.png";
    assert_eq!(bot_file_ref(mac, BOT).as_deref(), Some("shots/a.png"));
    let text =
        "![a](file:///C:/Users/me/.mousse/profiles/p1/bots/files/bot-5f6a410ce4c1/shots/b%20c.png)";
    let media = bot_media(&json!({"author":"bot"}), text, BOT);
    assert_eq!(media[0].path.as_deref(), Some("shots/b c.png"));
}

#[test]
fn another_bots_folder_and_escapes_are_refused() {
    let other = r"C:\p\bots\files\bot-000000000000\a.png";
    assert_eq!(bot_file_ref(other, BOT), None);
    assert_eq!(
        bot_file_ref(&format!(r"{FOLDER}\..\bot-000000000000\a.png"), BOT),
        None
    );
    assert_eq!(bot_file_ref(&format!(r"{FOLDER}\a.png:secret"), BOT), None);
    // A qualified id names the same folder.
    assert_eq!(
        bot_file_ref(&format!(r"{FOLDER}\a.png"), &format!("node1:{BOT}")).as_deref(),
        Some("a.png")
    );
    for bad in [
        "",
        "/a.png",
        "~/a.png",
        "a/../b.png",
        "a\\b.png",
        "a/./b.png",
        "a./b.png",
        "a.png ",
    ] {
        assert!(!is_bot_file_ref(bad), "{bad}");
    }
    assert!(is_bot_file_ref("attachments/2026-11-30/shot.png"));
}

#[test]
fn web_pictures_are_links_and_fenced_code_is_skipped() {
    let text = "![logo](https://example.com/logo.png)\n```\n![no](C:\\x\\bots\\files\\bot-5f6a410ce4c1\\no.png)\n```\n![](http://cdn.example.org/a.png \"title\")";
    let media = bot_media(&json!({"author":"bot"}), text, BOT);
    assert_eq!(
        names(&media),
        vec![
            ("logo", MobileMediaKind::Link),
            ("cdn.example.org", MobileMediaKind::Link)
        ]
    );
    assert_eq!(
        media[0].url.as_deref(),
        Some("https://example.com/logo.png")
    );
}

#[test]
fn attachments_show_as_pictures_or_files_owner_first() {
    let message = json!({
        "author": "owner",
        "attachments": [
            {"name": "shot.png", "mime": "image/png", "image": true, "path": "attachments/shot.png"},
            {"name": "report.pdf", "mime": "application/pdf", "path": "attachments/report.pdf"},
            {"name": "elsewhere.zip", "mime": "application/zip"}
        ]
    });
    let text =
        format!("Look ![again]({FOLDER}\\attachments\\shot.png) and ![](https://x.test/y.png)");
    let media = bot_media(&message, &text, BOT);
    assert_eq!(
        names(&media),
        vec![
            ("shot.png", MobileMediaKind::Picture),
            ("report.pdf", MobileMediaKind::File),
            ("elsewhere.zip", MobileMediaKind::File),
            ("x.test", MobileMediaKind::Link),
        ]
    );
    assert_eq!(media[1].path.as_deref(), Some("attachments/report.pdf"));
    assert_eq!(media[1].mime.as_deref(), Some("application/pdf"));
    assert_eq!(media[2].note.as_deref(), Some(ON_COMPUTER));
    // A bot's words come before the files it sent.
    let bot = bot_media(
        &json!({"author":"bot","attachments":[{"name":"b.png","image":true,"path":"b.png"}]}),
        &format!("![a]({FOLDER}\\a.png)"),
        BOT,
    );
    assert_eq!(
        bot.iter().map(|m| m.path.as_deref()).collect::<Vec<_>>(),
        vec![Some("a.png"), Some("b.png")]
    );
}

#[test]
fn gallery_pictures_show_once_and_only_galleries_need_no_placeholder() {
    let message = json!({
        "author": "bot",
        "attachments": [{"name":"a.png","image":true,"path":"g/a.png"}],
        "cards": [{"type":"gallery","files":[{"name":"a.png","path":"g/a.png","index":0},{"name":"b.png","path":"g/b.png"}]}]
    });
    let media = bot_media(&message, "", BOT);
    assert_eq!(
        media.iter().map(|m| m.path.as_deref()).collect::<Vec<_>>(),
        vec![Some("g/a.png"), Some("g/b.png")]
    );
    assert!(only_galleries(&message));
    assert!(!only_galleries(
        &json!({"cards":[{"type":"gallery"},{"type":"link"}]})
    ));
}

#[test]
fn thread_messages_list_pictures_files_and_links() {
    let user = json!({
        "role": "user",
        "images": [{"name": "photo.jpg", "mimeType": "image/jpeg"}],
        "attachments": [{"name": "notes.txt", "size": 2048}]
    });
    let media = media(
        &user,
        "Hi\n[Attached files: report.pdf (12.5 KB), data.csv]",
    );
    assert_eq!(
        names(&media),
        vec![
            ("photo.jpg", MobileMediaKind::Picture),
            ("notes.txt", MobileMediaKind::File),
            ("report.pdf", MobileMediaKind::File),
            ("data.csv", MobileMediaKind::File),
        ]
    );
    assert_eq!(media[0].index, Some(0));
    assert_eq!(media[1].size, Some(2048));
    assert_eq!(media[2].size, Some(12800));
    assert_eq!(media[3].size, None);

    let reply = json!({"role":"assistant"});
    let media = super::media(
        &reply,
        "![shot](C:\\work\\shot.png) ![web](https://example.com/a.png) ![rel](shots/a.png)",
    );
    assert_eq!(
        names(&media),
        vec![
            ("shot", MobileMediaKind::Picture),
            ("web", MobileMediaKind::Link),
            ("rel", MobileMediaKind::Picture),
        ]
    );
    assert_eq!(media[0].source.as_deref(), Some("C:\\work\\shot.png"));
    assert_eq!(media[2].note.as_deref(), Some(ON_COMPUTER));
}

#[test]
fn data_pictures_decode_and_other_data_is_skipped() {
    let png = "data:image/png;base64,iVBORw0KGgo=";
    assert_eq!(source_of(png), Source::Data(png.into()));
    assert_eq!(
        decode_picture(png, IMAGE_LIMIT).unwrap(),
        b"\x89PNG\r\n\x1a\n"
    );
    assert!(is_picture(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(
        source_of("data:image/svg+xml;base64,PHN2Zz4="),
        Source::Other
    );
    assert_eq!(source_of("data:text/html,hi"), Source::Other);
    assert_eq!(source_of(r"\\server\share\a.png"), Source::Other);
    assert_eq!(source_of(r"C:\a.svg"), Source::Other);
    assert_eq!(source_of("file://evil.example/a.png"), Source::Other);
}
