//! A bot's browser, watched live and view only (docs/phone-bot-panel.md): one `mousse.botview` stream per view
//! (`RemoteBotBrowsers.ts` on desktop). The phone sends a watch, renews it every 5 s, and gets the browser's state
//! and JPEG pictures in parts. Only the newest picture is kept. Taking over and input are never sent from here:
//! desktop doesn't keep them once per request id, so a resend could click twice.

use super::{
    rpc::{self, RpcError},
    thread::limited,
    Channel, Frame,
};
use crate::{pairing::runtime, CallFailureKind, MobileSessions, PairingError};
use serde_json::{json, Value};
use std::{sync::Arc, time::Duration};
use tokio::{sync::watch, time};

/// Desktop sends at most 1280 px wide; a picture over this is not a picture it sent.
const MAX_PICTURE: usize = 8 * 1024 * 1024;
const MAX_PIECES: u64 = 256;
/// Desktop renews every 5 s and drops a watch not renewed for three times that.
const RENEW: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Enum)]
pub enum MobileBrowserState {
    /// Not heard from yet.
    #[default]
    Starting,
    /// Open, and pictures come.
    Live,
    /// Not open now; its last picture, if any, stays.
    Closed,
    /// Open, but pictures can't reach the phone now (`stalled` says why).
    Stalled,
    /// Open in a real window on the computer: nothing is pictured.
    Windowed,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileBrowserFrame {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Taken at full quality once the page was still.
    pub sharp: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct MobileBrowserView {
    pub revision: u64,
    pub state: MobileBrowserState,
    pub title: Option<String>,
    pub url: Option<String>,
    pub loading: bool,
    pub tabs: u32,
    /// The page needs the person: a sign-in, consent or a human check. Do it on the computer.
    pub needs_you: Option<String>,
    /// What its page ran into ("Can't reach example.com").
    pub problem: Option<String>,
    pub stalled: Option<String>,
    /// The person took it over on the computer.
    pub person_holds: bool,
    pub frame: Option<MobileBrowserFrame>,
    pub failure: Option<CallFailureKind>,
    pub reason: Option<String>,
}

#[derive(uniffi::Object)]
pub struct MobileBotBrowser {
    updates: watch::Receiver<MobileBrowserView>,
    stop: watch::Sender<bool>,
}

#[uniffi::export]
impl MobileBotBrowser {
    /// Watch `bot`'s browser at most `width` px wide and `fps` pictures a second (desktop caps both).
    #[uniffi::constructor]
    pub fn new(
        sessions: Arc<MobileSessions>,
        computer: String,
        bot: String,
        width: u32,
        fps: u32,
    ) -> Result<Arc<Self>, PairingError> {
        let (send, updates) = watch::channel(MobileBrowserView::default());
        let (stop, cancelled) = watch::channel(false);
        let watch = Watch {
            bot,
            id: rpc::request_id()
                .map_err(|_| PairingError::Internal)?
                .replace("rpc_", "phone_"),
            width: width.clamp(160, 1280),
            fps: fps.clamp(1, 5),
        };
        runtime()?.spawn(run(sessions, computer, watch, send, cancelled));
        Ok(Arc::new(Self { updates, stop }))
    }

    pub fn current(&self) -> MobileBrowserView {
        self.updates.borrow().clone()
    }

    pub async fn next(&self, after: u64) -> MobileBrowserView {
        let mut updates = self.updates.clone();
        let _ = updates.wait_for(|state| state.revision > after).await;
        let state = updates.borrow().clone();
        state
    }

    pub fn stop(&self) {
        self.stop.send_replace(true);
    }
}

impl Drop for MobileBotBrowser {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Watch {
    bot: String,
    id: String,
    width: u32,
    fps: u32,
}

impl Watch {
    fn message(&self) -> Value {
        json!({"t":"watch","botId":self.bot,"watchId":self.id,"width":self.width,"fps":self.fps})
    }
}

/// The view as its messages build it; a picture arrives in `pieces` parts.
#[derive(Default)]
pub(super) struct Projection {
    view: MobileBrowserView,
    open: bool,
    windowed: bool,
    picture: Option<Pending>,
}

struct Pending {
    meta: Value,
    bytes: Vec<u8>,
    left: u64,
}

impl Projection {
    /// Applies one message; true when the view changed.
    pub(super) fn apply(&mut self, frame: Frame) -> Result<bool, RpcError> {
        let header = &frame.header;
        match header["t"].as_str() {
            Some("view") if frame.parts.is_empty() => {
                self.state(&header["browser"]);
                Ok(true)
            }
            Some("update") => {
                if self.picture.is_some() {
                    return Err(RpcError::protocol());
                }
                let event = &header["event"];
                self.state(event);
                if event.get("frame").is_some_and(Value::is_object) {
                    let pieces = header["pieces"]
                        .as_u64()
                        .filter(|n| (1..=MAX_PIECES).contains(n))
                        .ok_or_else(RpcError::protocol)?;
                    let [first] =
                        <[Vec<u8>; 1]>::try_from(frame.parts).map_err(|_| RpcError::protocol())?;
                    self.picture = Some(Pending {
                        meta: event["frame"].clone(),
                        bytes: first,
                        left: pieces - 1,
                    });
                    return self.finish_picture();
                } else if !frame.parts.is_empty() {
                    return Err(RpcError::protocol());
                }
                Ok(true)
            }
            Some("part") => {
                let picture = self.picture.as_mut().ok_or_else(RpcError::protocol)?;
                let [part] =
                    <[Vec<u8>; 1]>::try_from(frame.parts).map_err(|_| RpcError::protocol())?;
                if picture.bytes.len() + part.len() > MAX_PICTURE {
                    return Err(RpcError::protocol());
                }
                picture.bytes.extend(part);
                picture.left -= 1;
                self.finish_picture()
            }
            Some("error") => Err(rpc::refusal(&header["error"])),
            Some("end") => {
                let code = header["reason"].as_str().unwrap_or("stream_unknown");
                Err(rpc::refusal(&if code == "stream_unknown" {
                    json!({"code":code,"reason":"bot_unavailable"})
                } else {
                    json!({"code":code})
                }))
            }
            _ => Err(RpcError::protocol()),
        }
    }

    fn finish_picture(&mut self) -> Result<bool, RpcError> {
        if self.picture.as_ref().is_some_and(|p| p.left > 0) {
            return Ok(false);
        }
        let Some(Pending { meta, bytes, .. }) = self.picture.take() else {
            return Ok(false);
        };
        let size = |key: &str| {
            meta[key]
                .as_u64()
                .filter(|n| (1..=20_000).contains(n))
                .map(|n| n as u32)
        };
        // A JPEG starts FF D8 FF; anything else is not drawn.
        if meta["mimeType"] != "image/jpeg" || !bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            return Err(RpcError::protocol());
        }
        let (Some(width), Some(height)) = (size("width"), size("height")) else {
            return Err(RpcError::protocol());
        };
        self.view.frame = Some(MobileBrowserFrame {
            jpeg: bytes,
            width,
            height,
            sharp: meta["sharp"] == true,
        });
        if self.open && !self.windowed {
            self.view.state = MobileBrowserState::Live;
        }
        Ok(true)
    }

    /// The state fields of a `view` or an `update`; an update names only what changed.
    fn state(&mut self, value: &Value) {
        if let Some(open) = value["open"].as_bool() {
            self.open = open;
        } else if value.get("frame").is_some() || value.get("live").is_some() {
            self.open = true;
        }
        if let Some(windowed) = value["windowed"].as_bool() {
            self.windowed = windowed;
        }
        if let Some(tab) = value.get("tab").filter(|tab| tab.is_object()) {
            self.view.title = text(&tab["title"], 256);
            self.view.url = text(&tab["url"], 2048);
        }
        if let Some(tabs) = value["tabs"].as_array() {
            self.view.tabs = tabs.len().min(999) as u32;
        }
        if let Some(loading) = value["loading"].as_bool() {
            self.view.loading = loading;
        }
        if let Some(control) = value["control"].as_str() {
            self.view.person_holds = control == "owner";
        }
        match value.get("problem") {
            Some(Value::Null) => {
                self.view.problem = None;
                self.view.needs_you = None;
            }
            Some(problem) if problem.is_object() => {
                let host = problem["host"].as_str().map(|h| limited(h, 128));
                let site = host.as_deref().unwrap_or("This page");
                if problem["kind"] == "needs-you" {
                    let what = match problem["reason"].as_str() {
                        Some("sign-in") => "wants a sign-in",
                        Some("consent") => "asks for consent",
                        Some("human-check") => "wants a human check",
                        _ => "needs you",
                    };
                    self.view.needs_you = Some(format!(
                        "{site} {what}. Do it in the browser on your computer."
                    ));
                    self.view.problem = None;
                } else {
                    self.view.needs_you = None;
                    self.view.problem = Some(match problem["kind"].as_str() {
                        Some("unreachable") => format!("Can't reach {site}."),
                        Some("blocked") => format!("{site} blocked the browser."),
                        Some("cannot-start") => text(&problem["cause"], 256)
                            .unwrap_or_else(|| "The browser can't start.".into()),
                        _ => "The browser wouldn't open this page.".into(),
                    });
                }
            }
            _ => {}
        }
        if let Some(stalled) = value["stalled"].as_str() {
            self.view.stalled = Some(limited(stalled, 256));
        }
        if value["live"] == true {
            self.view.stalled = None;
        }
        self.view.state = if self.windowed {
            MobileBrowserState::Windowed
        } else if !self.open {
            MobileBrowserState::Closed
        } else if self.view.stalled.is_some() {
            MobileBrowserState::Stalled
        } else if self.view.frame.is_some() {
            MobileBrowserState::Live
        } else {
            MobileBrowserState::Starting
        };
    }
}

fn text(value: &Value, max: usize) -> Option<String> {
    value
        .as_str()
        .filter(|text| !text.is_empty())
        .map(|text| limited(text, max))
}

fn publish(send: &watch::Sender<MobileBrowserView>, mut view: MobileBrowserView) {
    view.revision = send.borrow().revision + 1;
    send.send_replace(view);
}

async fn run(
    sessions: Arc<MobileSessions>,
    computer: String,
    watch: Watch,
    send: watch::Sender<MobileBrowserView>,
    mut stop: watch::Receiver<bool>,
) {
    let watch = Arc::new(watch);
    let mut statuses = sessions.status_receiver();
    loop {
        statuses.borrow_and_update();
        let opened = tokio::select! {
            _ = stop.changed() => return,
            result = sessions.call_app(&computer, false, |app| {
                let watch = watch.clone();
                async move {
                    Ok(async {
                        let info = app.info().await?;
                        // The live view came with the browser rows (`bots.browser.get`); an older computer has neither.
                        if info["bots"].get("bots.browser.get").is_none() {
                            return Err(rpc::call_failure(CallFailureKind::UpdateNeeded));
                        }
                        let channel = Channel::open(&app.transport, "mousse.botview").await?;
                        channel.send(watch.message()).await?;
                        Ok(channel)
                    }.await)
                }
            }) => result.map_err(|error| rpc::call_failure(error.kind)).and_then(|result| result),
        };
        let error = match opened {
            Ok(channel) => tokio::select! {
                _ = stop.changed() => return,
                result = follow(channel, &watch, &send) => result.unwrap_err(),
            },
            Err(error) => error,
        };
        let refused = matches!(&error, RpcError::Refused { .. });
        let mut view = send.borrow().clone();
        view.failure = Some(error.kind());
        view.reason = error.reason().map(str::to_owned);
        publish(&send, view);
        tokio::select! {
            _ = stop.changed() => return,
            _ = statuses.changed() => {},
            _ = time::sleep(Duration::from_secs(if refused { 10 } else { 2 })) => {},
        }
    }
}

async fn follow(
    mut channel: Channel,
    watch: &Watch,
    send: &watch::Sender<MobileBrowserView>,
) -> Result<std::convert::Infallible, RpcError> {
    let mut state = Projection::default();
    let mut renew = time::interval_at(time::Instant::now() + RENEW, RENEW);
    renew.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
    let first = time::sleep(Duration::from_secs(20));
    tokio::pin!(first);
    let mut answered = false;
    loop {
        let frame = tokio::select! {
            _ = &mut first, if !answered => return Err(rpc::call_failure(CallFailureKind::DidNotAnswer)),
            _ = renew.tick() => None,
            frame = channel.read() => Some(frame?),
        };
        let Some(frame) = frame else {
            channel.send(watch.message()).await?;
            continue;
        };
        answered = true;
        if state.apply(frame)? {
            let mut view = state.view.clone();
            view.failure = None;
            view.reason = None;
            publish(send, view);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(header: Value, parts: Vec<Vec<u8>>) -> Frame {
        Frame { header, parts }
    }

    fn jpeg(len: usize) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xD8, 0xFF];
        bytes.resize(len, 7);
        bytes
    }

    #[test]
    fn builds_a_picture_from_its_parts() {
        let mut view = Projection::default();
        assert!(view
            .apply(frame(json!({"t":"view","browser":{"open":true,"control":"bot","tab":{"url":"https://example.com","title":"Example"},"tabs":[{},{}]}}), vec![]))
            .unwrap());
        assert_eq!(view.view.state, MobileBrowserState::Starting);
        assert_eq!(view.view.title.as_deref(), Some("Example"));
        assert_eq!(view.view.tabs, 2);
        let picture = jpeg(100_000);
        let meta = json!({"t":"update","event":{"watchId":"w","frame":{"mimeType":"image/jpeg","width":480,"height":300,"at":1}},"pieces":3});
        assert!(!view
            .apply(frame(meta, vec![picture[..40_000].to_vec()]))
            .unwrap());
        assert!(!view
            .apply(frame(
                json!({"t":"part"}),
                vec![picture[40_000..80_000].to_vec()]
            ))
            .unwrap());
        assert!(view.view.frame.is_none(), "not drawn before the last part");
        assert!(view
            .apply(frame(json!({"t":"part"}), vec![picture[80_000..].to_vec()]))
            .unwrap());
        let shown = view.view.frame.clone().unwrap();
        assert_eq!((shown.width, shown.height, shown.jpeg), (480, 300, picture));
        assert_eq!(view.view.state, MobileBrowserState::Live);
    }

    #[test]
    fn refuses_what_desktop_never_sends() {
        let update = |pieces: Value, mime: &str, bytes: Vec<u8>| {
            let mut view = Projection::default();
            view.apply(frame(
                json!({"t":"update","event":{"frame":{"mimeType":mime,"width":10,"height":10}},"pieces":pieces}),
                vec![bytes],
            ))
        };
        // Control: the same update with a JPEG is drawn.
        assert!(update(json!(1), "image/jpeg", jpeg(10)).unwrap());
        assert!(update(json!(1), "image/png", jpeg(10)).is_err());
        assert!(update(json!(1), "image/jpeg", b"\x89PNG".to_vec()).is_err());
        assert!(update(json!(0), "image/jpeg", jpeg(10)).is_err());
        assert!(update(json!(1000), "image/jpeg", jpeg(10)).is_err());
        let mut view = Projection::default();
        assert!(
            view.apply(frame(json!({"t":"part"}), vec![jpeg(4)]))
                .is_err(),
            "a part with no picture"
        );
    }

    #[test]
    fn says_what_the_page_needs_and_why_it_stopped() {
        let mut view = Projection::default();
        view.apply(frame(json!({"t":"view","browser":{"open":true,"problem":{"kind":"needs-you","reason":"sign-in","host":"github.com"}}}), vec![]))
            .unwrap();
        assert_eq!(
            view.view.needs_you.as_deref(),
            Some("github.com wants a sign-in. Do it in the browser on your computer.")
        );
        view.apply(frame(
            json!({"t":"update","event":{"problem":null,"stalled":"The tab closed."}}),
            vec![],
        ))
        .unwrap();
        assert_eq!(view.view.needs_you, None);
        assert_eq!(view.view.state, MobileBrowserState::Stalled);
        view.apply(frame(
            json!({"t":"update","event":{"live":true,"control":"owner"}}),
            vec![],
        ))
        .unwrap();
        assert_eq!(view.view.state, MobileBrowserState::Starting);
        assert!(view.view.person_holds);
        view.apply(frame(json!({"t":"view","browser":{"open":false}}), vec![]))
            .unwrap();
        assert_eq!(view.view.state, MobileBrowserState::Closed);
        let ended = view.apply(frame(json!({"t":"end","reason":"forbidden"}), vec![]));
        assert_eq!(ended.unwrap_err().kind(), CallFailureKind::AccessDenied);
    }
}
