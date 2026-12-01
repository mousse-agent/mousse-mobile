//! The page an applet runs in on the phone, built the way desktop builds it (`shared/appletDocument.ts`): the
//! applet's HTML, CSS and JS in one document under a strict Content-Security-Policy (nothing loads from anywhere; only
//! the two scripts carrying this document's nonce run), the phone's theme as desktop's CSS variables, and
//! `window.mousseApplet` (data, state, saveState, resize, reportError, requestConversationInput, icon, iconNames,
//! appearance). The page reports to the app through the web view's own message bridge (`mousseApplet` on iOS,
//! `MousseAppletHost` on Android) instead of desktop's console channel; the app checks every report with
//! [`mobile_applet_event`].
//!
//! Height comes from the page's content, as on desktop: the root element's box (host styles never stretch it to the
//! frame), reported at once and then 100 ms after it settles, and never a change that only follows the frame's own
//! height, so a page sized to the frame (`vh`, `height:100%`) can't grow it forever or shrink it to a line.

use serde_json::{json, Map, Value};
use std::sync::OnceLock;

/// The smallest and tallest height a page reports (desktop's `APPLET_MIN_HEIGHT`, `APPLET_MAX_HEIGHT`).
pub const MIN_HEIGHT: u32 = 32;
pub const MAX_HEIGHT: u32 = 4096;
/// The longest report a page sends (desktop's limit).
const EVENT_LIMIT: usize = 65536;
/// The largest state a phone saves at once (desktop's `REMOTE_APPLET_SAVE_BYTES`).
pub(super) const SAVE_LIMIT: usize = 40 * 1024;

/// The phone's colours, as 0xAARRGGBB, from the app's own theme (`MousseTokens`), for the applet's CSS variables.
#[derive(Clone, Debug, uniffi::Record)]
pub struct MobileAppletColors {
    pub canvas: u32,
    pub raised: u32,
    pub elevated: u32,
    pub sunken: u32,
    pub text: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
    pub line: u32,
    pub line_strong: u32,
    pub accent: u32,
    pub accent_pale: u32,
    pub accent_deep: u32,
    pub on_accent: u32,
    pub success: u32,
    pub warning: u32,
    pub danger: u32,
    pub running: u32,
}

/// How the phone looks now: light or dark, Reduce Motion, its text size in CSS pixels, and its colours.
#[derive(Clone, Debug, uniffi::Record)]
pub struct MobileAppletAppearance {
    pub dark: bool,
    pub reduced_motion: bool,
    pub font_size: f32,
    pub colors: MobileAppletColors,
}

/// What a page reported, checked.
#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum MobileAppletEvent {
    Ready,
    /// The height of its content in CSS pixels, within [`MIN_HEIGHT`] and [`MAX_HEIGHT`].
    Resize {
        height: u32,
    },
    /// The state to keep, as JSON.
    State {
        json: String,
    },
    Error {
        message: String,
    },
    /// Words the applet offers for the conversation; the person decides what to do with them.
    Input {
        text: String,
    },
}

fn css(argb: u32) -> String {
    let [a, r, g, b] = argb.to_be_bytes();
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("rgba({r},{g},{b},{:.3})", a as f32 / 255.0)
    }
}

fn rgb(argb: u32) -> String {
    let [_, r, g, b] = argb.to_be_bytes();
    format!("{r},{g},{b}")
}

/// Desktop's appearance object (`AppletAppearance`) for the phone's look.
pub(super) fn appearance_value(appearance: &MobileAppletAppearance) -> Value {
    let c = &appearance.colors;
    let mut tokens = Map::new();
    let mut set = |key: &str, value: String| {
        tokens.insert(key.into(), Value::String(value));
    };
    set("--accent", css(c.accent));
    set("--accent-hover", css(c.accent_pale));
    set("--accent-pale", css(c.accent_pale));
    set("--accent-rgb", rgb(c.accent));
    set("--accent-pale-rgb", rgb(c.accent_pale));
    for (name, colour) in [
        ("base", c.canvas),
        ("strong", c.raised),
        ("soft", c.elevated),
        ("muted", c.sunken),
        ("elevated", c.elevated),
    ] {
        set(&format!("--surface-{name}"), css(colour));
        set(&format!("--surface-{name}-rgb"), rgb(colour));
    }
    set("--bg-primary", css(c.canvas));
    set("--bg-secondary", css(c.raised));
    set("--bg-tertiary", css(c.elevated));
    set("--text-primary", css(c.text));
    set("--text-secondary", css(c.text_secondary));
    set("--text-muted", css(c.text_muted));
    set("--border", css(c.line_strong));
    set(
        "--gradient-accent",
        format!(
            "linear-gradient(135deg,{},{})",
            css(c.accent),
            css(c.accent_deep)
        ),
    );
    set("--success", css(c.success));
    set("--warning", css(c.warning));
    set("--danger", css(c.danger));
    set("--status-running", css(c.running));
    set("--ui-line", css(c.line));
    set("--ui-line-strong", css(c.line_strong));
    set("--ui-raised", css(c.raised));
    set("--ui-on-accent", css(c.on_accent));
    set("--ui-control-radius", "10px".into());
    set("--ui-card-radius", "12px".into());
    set("--ui-row-radius", "8px".into());
    set("--ui-gutter", "12px".into());
    set("--theme-btn-padding", "6px 14px".into());
    set("--theme-btn-radius", "10px".into());
    set("--theme-input-padding", "8px 12px".into());
    set("--theme-input-radius", "10px".into());
    set("--theme-card-padding", "12px 14px".into());
    set("--vscode-editor-background", css(c.canvas));
    set("--vscode-editor-foreground", css(c.text));
    let size = if appearance.font_size.is_finite() {
        appearance.font_size.clamp(10.0, 32.0)
    } else {
        15.0
    };
    let scheme = if appearance.dark { "dark" } else { "light" };
    json!({
        "theme": scheme,
        "colorScheme": scheme,
        "fontFamily": "system-ui, -apple-system, Roboto, sans-serif",
        "fontSize": format!("{size:.0}px"),
        "reducedMotion": appearance.reduced_motion,
        "tokens": tokens,
    })
}

/// JSON for a `<script>`: `<` written as `<`, so no value can close the script.
fn script_json(value: &Value) -> String {
    serde_json::to_string(value)
        .unwrap_or_else(|_| "null".into())
        .replace('<', "\\u003c")
}

/// `text` with every `</tag` (any case) written `<\/tag`, so the applet's own source can't close its element early.
fn escape_closing(text: &str, tag: &str) -> String {
    let needle = format!("</{tag}");
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    while let Some(found) = lower[from..].find(&needle) {
        let at = from + found;
        out.push_str(&text[from..at]);
        out.push_str("<\\/");
        from = at + 2;
    }
    out.push_str(&text[from..]);
    out
}

/// The phone's line icons (design/mobile-icons.json) under the names desktop gives applets (`APPLET_ICON_GEOMETRY`),
/// as desktop's `[tag, attributes]` lists. A name the phone has no icon for draws desktop's dotted circle.
fn icon_geometry() -> &'static str {
    static GEOMETRY: OnceLock<String> = OnceLock::new();
    GEOMETRY.get_or_init(|| {
        const NAMES: &[(&str, &str)] = &[
            ("plus", "plus"),
            ("x", "close"),
            ("check", "check"),
            ("info", "info"),
            ("alert-triangle", "alert"),
            ("search", "search"),
            ("settings", "settings"),
            ("refresh-cw", "refresh"),
            ("copy", "copy"),
            ("edit", "pencil"),
            ("trash-2", "trash"),
            ("pause", "paused"),
            ("clock", "recent"),
            ("gauge", "gauge"),
            ("user", "user"),
            ("folder", "folder"),
            ("file-text", "fileText"),
            ("arrow-down", "arrowDown"),
            ("chevron-down", "chevronDown"),
            ("chevron-left", "back"),
            ("chevron-right", "chevronRight"),
            ("microphone", "mic"),
            ("send", "send"),
            ("stop", "stop"),
            ("more-horizontal", "more"),
            ("image", "image"),
            ("link", "link"),
            ("paperclip", "paperclip"),
            ("eye", "eye"),
            ("lock", "lock"),
            ("bell", "bell"),
            ("message", "chat"),
        ];
        let icons: Value =
            serde_json::from_str(include_str!("../../design/mobile-icons.json")).unwrap_or_default();
        let mut out = Map::new();
        for (name, phone) in NAMES {
            let Some(icon) = icons.get(*phone) else { continue };
            let mut nodes = Vec::new();
            let fill = json!({"fill":"currentColor","stroke":"none"});
            for (key, filled) in [("stroke", false), ("fill", true)] {
                for d in icon[key].as_array().into_iter().flatten() {
                    let mut attrs = json!({ "d": d });
                    if filled {
                        attrs.as_object_mut().unwrap().extend(fill.as_object().unwrap().clone());
                    }
                    nodes.push(json!(["path", attrs]));
                }
            }
            for (key, filled) in [("circles", false), ("fillCircles", true)] {
                for circle in icon[key].as_array().into_iter().flatten() {
                    let mut attrs = json!({"cx": circle[0], "cy": circle[1], "r": circle[2]});
                    if filled {
                        attrs.as_object_mut().unwrap().extend(fill.as_object().unwrap().clone());
                    }
                    nodes.push(json!(["circle", attrs]));
                }
            }
            for (key, filled) in [("rects", false), ("fillRects", true)] {
                for rect in icon[key].as_array().into_iter().flatten() {
                    let mut attrs = json!({"x": rect[0], "y": rect[1], "width": rect[2], "height": rect[3], "rx": rect[4]});
                    if filled {
                        attrs.as_object_mut().unwrap().extend(fill.as_object().unwrap().clone());
                    }
                    nodes.push(json!(["rect", attrs]));
                }
            }
            if !nodes.is_empty() {
                out.insert((*name).into(), Value::Array(nodes));
            }
        }
        script_json(&Value::Object(out))
    })
}

const POLICY: &str = "default-src 'none'; script-src 'nonce-NONCE'; style-src 'unsafe-inline'; img-src data:; font-src 'none'; connect-src 'none'; media-src 'none'; object-src 'none'; frame-src 'none'; worker-src 'none'; base-uri 'none'; form-action 'none'";

/// Desktop's host styles (`APPLET_HOST_STYLES`): themed page, buttons, fields and thin scrollbars, after the applet's
/// own CSS. No root scrollbar here: a phone's scrollbars overlay the page and take no width.
const HOST_STYLES: &str = r###":root{--theme-spacing-xs:2px;--theme-spacing-sm:4px;--theme-spacing-md:6px;--theme-spacing-lg:8px;--theme-spacing-xl:12px;--theme-spacing-2xl:16px;--theme-spacing-3xl:24px;--theme-radius-sm:4px;--theme-radius-md:6px;--theme-radius-lg:8px;--theme-radius-xl:12px;--theme-radius-2xl:14px;color-scheme:var(--mousse-color-scheme)}
html{margin:0;background:transparent!important;color:var(--text-primary);font-family:var(--mousse-font-family)!important;font-size:var(--mousse-font-size)!important;-webkit-text-size-adjust:100%;-webkit-tap-highlight-color:transparent}
body{margin:0;background:transparent!important;color:var(--text-primary);font-family:inherit;font-size:inherit}*,*::before,*::after{box-sizing:border-box}button,input,textarea,select{font:inherit}
:where(button){border-radius:var(--theme-btn-radius,6px);border:0;font-size:13px;font-weight:500;line-height:1.4;background:rgba(var(--accent-rgb),.12);color:var(--text-secondary);transition:background .15s,opacity .15s,color .15s}:where(button:active:not(:disabled)){background:rgba(var(--accent-pale-rgb),.2);color:var(--text-primary)}:where(button:not([class])){display:inline-flex;align-items:center;justify-content:center;gap:6px;padding:var(--theme-btn-padding,6px 14px)}
button{cursor:pointer}button:disabled,input:disabled,select:disabled,textarea:disabled{opacity:.5;cursor:not-allowed}a{color:var(--accent)}
:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
:where(input:not([type=checkbox]):not([type=radio]):not([type=range]):not([type=color]),textarea,select){padding:var(--theme-input-padding,8px 12px);border-radius:var(--theme-input-radius,6px);border:1px solid var(--border);background:var(--surface-strong);color:var(--text-primary)}:where(input,textarea)::placeholder{color:var(--text-muted)}input[type=checkbox],input[type=radio],input[type=range]{accent-color:var(--accent)}
.btn,.icon-btn{display:inline-flex;align-items:center;justify-content:center;gap:6px;border:0;font-weight:500;line-height:1.4;color:var(--text-primary);background:var(--surface-soft);transition:background .15s,opacity .15s,color .15s}
.btn{padding:var(--theme-btn-padding,6px 14px);border-radius:var(--theme-btn-radius,6px);font-size:13px}.icon-btn{width:32px;height:32px;padding:0;border-radius:var(--ui-control-radius,6px);flex-shrink:0}
.btn-primary,.icon-btn-primary{background-image:var(--gradient-accent);background-color:var(--accent);color:var(--ui-on-accent,#fff)}.btn-primary:active:not(:disabled),.icon-btn-primary:active:not(:disabled){filter:brightness(1.08)}
.btn-ghost,.icon-btn-ghost{background:rgba(var(--accent-rgb),.12);color:var(--text-secondary)}.btn-ghost:active:not(:disabled),.icon-btn-ghost:active:not(:disabled){background:rgba(var(--accent-pale-rgb),.2);color:var(--text-primary)}
.btn-danger,.icon-btn-danger{background:var(--danger);color:var(--ui-on-accent,#fff)}.btn-success,.icon-btn-success{background:var(--success);color:var(--surface-muted,#171820)}.btn:disabled,.icon-btn:disabled{box-shadow:none;opacity:.5;cursor:not-allowed}.btn-sm{padding:4px 10px;font-size:12px;min-height:26px}.mousse-icon{display:inline-block;vertical-align:middle;flex-shrink:0}
html body *{scrollbar-width:thin}
@media(prefers-reduced-motion:reduce){*,*::before,*::after{animation:none!important;transition:none!important;scroll-behavior:auto!important}}html[data-mousse-reduced-motion=true] *,html[data-mousse-reduced-motion=true] *::before,html[data-mousse-reduced-motion=true] *::after{animation:none!important;transition:none!important;scroll-behavior:auto!important}
"###;

/// The page's own script, before the applet's: the bridge, the theme, icons, `window.mousseApplet` and the height
/// reports. `__X__` names are filled in by [`document`].
const BOOTSTRAP: &str = r###"(()=>{
 const ios=window.webkit&&window.webkit.messageHandlers&&window.webkit.messageHandlers.mousseApplet,android=window.MousseAppletHost;
 try{delete window.MousseAppletHost}catch{}
 const deliver=ios?message=>ios.postMessage(message):android?message=>android.post(message):()=>{};
 for(const key of ['RTCPeerConnection','webkitRTCPeerConnection','RTCDataChannel','WebTransport'])try{Object.defineProperty(window,key,{value:undefined,writable:false,configurable:false})}catch{}
 for(const [key,value] of Object.entries({alert:()=>{},confirm:()=>false,prompt:()=>null,print:()=>{},open:()=>null}))try{Object.defineProperty(window,key,{value,writable:false,configurable:false})}catch{}
 const clock=performance.now.bind(performance);let count=0,epoch=-1e9;
 try{Object.defineProperty(window,'console',{value:Object.freeze(Object.fromEntries(Object.getOwnPropertyNames(console).map(key=>[key,()=>{}]))),writable:false,configurable:false})}catch{}
 const post=(type,payload)=>{try{const message=JSON.stringify({type,payload});if(message.length<=65536)deliver(message)}catch{}};
 const send=(type,payload)=>{const now=clock();if(now-epoch>=1000){epoch=now;count=0}if(++count>30)return;post(type,payload)};
 let currentAppearance;
 const applyAppearance=value=>{
  if(!value||typeof value!=='object'||!['dark','light'].includes(value.colorScheme)||typeof value.reducedMotion!=='boolean'||!value.tokens||typeof value.tokens!=='object')return false;
  const safe=v=>typeof v==='string'&&v.length<=512&&!/[<>;{}@\u0000-\u001f]/.test(v)&&!/url\s*\(|expression\s*\(/i.test(v);
  if(!safe(value.fontFamily)||!safe(value.fontSize))return false;
  const tokens={};for(const [key,token] of Object.entries(value.tokens)){if(/^--[a-zA-Z0-9-]{1,64}$/.test(key)&&safe(token))tokens[key]=token}
  currentAppearance=Object.freeze({theme:value.theme,colorScheme:value.colorScheme,fontFamily:value.fontFamily,fontSize:value.fontSize,reducedMotion:value.reducedMotion,tokens:Object.freeze(tokens)});
  const root=document.documentElement;for(const [key,token] of Object.entries(tokens))root.style.setProperty(key,token);
  root.style.setProperty('--mousse-color-scheme',value.colorScheme);root.style.setProperty('--mousse-font-family',value.fontFamily);root.style.setProperty('--mousse-font-size',value.fontSize);root.dataset.theme=value.colorScheme;root.dataset.mousseReducedMotion=String(value.reducedMotion);
  document.dispatchEvent(new CustomEvent('mousse-appearance-change',{detail:currentAppearance}));return true;
 };
 Object.defineProperty(window,'__mousseApplyAppearance',{value:applyAppearance,writable:false,configurable:false});applyAppearance(__APPEARANCE__);
 const iconGeometry=__ICONS__,missingIcon=[["circle",{cx:12,cy:12,r:8,"stroke-dasharray":"2 3"}]],iconNames=Object.freeze(Object.keys(iconGeometry));
 const makeIcon=(name,options={})=>{
  const canonical=typeof name==='string'&&Object.hasOwn(iconGeometry,name)?name:undefined;
  const size=typeof options.size==='number'&&Number.isFinite(options.size)?Math.min(128,Math.max(8,options.size)):16;
  const stroke=typeof options.strokeWidth==='number'&&Number.isFinite(options.strokeWidth)?Math.min(4,Math.max(.5,options.strokeWidth)):1.5;
  const ns='http://www.w3.org/2000/svg',svg=document.createElementNS(ns,'svg');for(const [key,value] of Object.entries({width:size,height:size,viewBox:'0 0 24 24',fill:'none',stroke:'currentColor','stroke-width':stroke,'stroke-linecap':'round','stroke-linejoin':'round','data-mousse-icon-name':canonical??'missing',class:'mousse-icon',focusable:'false'}))svg.setAttribute(key,String(value));
  const label=typeof options.label==='string'?options.label.slice(0,160):'';if(label){svg.setAttribute('role','img');svg.setAttribute('aria-label',label)}else svg.setAttribute('aria-hidden','true');
  for(const [tag,attributes] of canonical?iconGeometry[canonical]:missingIcon){const node=document.createElementNS(ns,tag);for(const [key,value] of Object.entries(attributes))node.setAttribute(key,String(value));svg.appendChild(node)}return svg;
 };
 Object.defineProperty(window,'mousseApplet',{value:Object.freeze({get appearance(){return currentAppearance},icon:makeIcon,iconNames,data:__DATA__,state:__STATE__,saveState:value=>send('state',value),resize:height=>send('resize',height),reportError:message=>send('error',String(message).slice(0,2000)),requestConversationInput:text=>send('conversation-input',String(text).slice(0,4000))}),writable:false,configurable:false});
 addEventListener('error',event=>{event.preventDefault();const message=String(event.message);if(message.startsWith('ResizeObserver loop'))return;send('error',message.slice(0,2000))});
 addEventListener('unhandledrejection',event=>{event.preventDefault();send('error','An applet promise failed.')});
 addEventListener('click',event=>{const link=event.target instanceof Element&&event.target.closest('a[href]');if(link)event.preventDefault()},true);
 addEventListener('submit',event=>event.preventDefault(),true);
 addEventListener('DOMContentLoaded',()=>{
  const decorate=root=>{if(!(root instanceof Element))return;const nodes=[...(root.matches('[data-mousse-icon]')?[root]:[]),...root.querySelectorAll('[data-mousse-icon]')].slice(0,256);for(const node of nodes){const name=node.getAttribute('data-mousse-icon'),key=JSON.stringify([name,node.getAttribute('data-icon-size'),node.getAttribute('data-icon-label')]);if(node.dataset.mousseIconRendered===key)continue;try{node.replaceChildren(makeIcon(name,{size:Number(node.getAttribute('data-icon-size'))||16,label:node.getAttribute('data-icon-label')||''}));node.dataset.mousseIconRendered=key}catch{}}};decorate(document.body);new MutationObserver(records=>{for(const record of records){if(record.type==='attributes')decorate(record.target);else for(const node of record.addedNodes)decorate(node)}}).observe(document.body,{subtree:true,childList:true,attributes:true,attributeFilter:['data-mousse-icon','data-icon-size','data-icon-label']});
  setTimeout(()=>send('ready',null),0);
  let sizeTimer,sized,changed=true;
  const reportSize=()=>{sizeTimer=undefined;if(!innerWidth)return;const height=Math.ceil(document.documentElement.getBoundingClientRect().height),width=innerWidth,viewport=innerHeight;if(sized&&height===sized.height)return;if(sized&&!changed&&width===sized.width&&viewport!==sized.viewport)return;changed=false;sized={height,width,viewport};send('resize',height)};
  const ownMark=record=>record.type==='attributes'&&record.attributeName==='data-mousse-icon-rendered';
  new MutationObserver(records=>{if(records.some(record=>!ownMark(record)))changed=true}).observe(document.documentElement,{subtree:true,childList:true,attributes:true,characterData:true});
  for(const type of ['load','transitionend','animationend'])document.addEventListener(type,()=>{changed=true},true);
  const sizes=new ResizeObserver(()=>{clearTimeout(sizeTimer);if(sized)sizeTimer=setTimeout(reportSize,100);else reportSize()});sizes.observe(document.documentElement);sizes.observe(document.body)});
})();"###;

/// The page for an applet's `source` (desktop's applet source: `html`, `css`, `js`, `data`) with its saved `state`.
/// None when the source is not an applet's.
pub(super) fn document(
    source: &Value,
    state: &Value,
    appearance: &MobileAppletAppearance,
    nonce: &str,
) -> Option<String> {
    let html = source["html"].as_str()?;
    let css = escape_closing(source["css"].as_str()?, "style");
    let js = escape_closing(source["js"].as_str()?, "script");
    let data = source.get("data").cloned().unwrap_or(Value::Null);
    let bootstrap = BOOTSTRAP
        .replace(
            "__APPEARANCE__",
            &script_json(&appearance_value(appearance)),
        )
        .replace("__ICONS__", icon_geometry())
        .replace("__DATA__", &script_json(&data))
        .replace("__STATE__", &script_json(state));
    let policy = POLICY.replace("NONCE", nonce);
    let mut page =
        String::with_capacity(html.len() + css.len() + js.len() + bootstrap.len() + 8192);
    page.push_str("<!doctype html><html><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"");
    page.push_str(&policy);
    page.push_str(
        "\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><style>",
    );
    page.push_str(&css);
    page.push_str("</style><style id=\"mousse-applet-host-style\">");
    page.push_str(HOST_STYLES);
    page.push_str("</style><script nonce=\"");
    page.push_str(nonce);
    page.push_str("\">");
    page.push_str(&bootstrap);
    page.push_str("</script></head><body>");
    page.push_str(html);
    page.push_str("<style id=\"mousse-applet-final-style\">");
    page.push_str(HOST_STYLES);
    page.push_str("</style><script nonce=\"");
    page.push_str(nonce);
    page.push_str("\">");
    page.push_str(&js);
    page.push_str("</script></body></html>");
    Some(page)
}

/// A fresh nonce for one page: 24 random bytes as hex.
pub(super) fn nonce() -> String {
    let mut bytes = [0u8; 24];
    if getrandom::fill(&mut bytes).is_err() {
        // Without randomness the page still runs; the CSP then only keeps out scripts the applet adds later.
        bytes = [7; 24];
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The page for an applet's source JSON and saved state JSON, for the demo and for tests: what [`super::applets`]
/// builds after reading them from the computer.
#[uniffi::export]
pub fn mobile_applet_document(
    source_json: String,
    state_json: Option<String>,
    appearance: MobileAppletAppearance,
) -> Option<String> {
    let source: Value = serde_json::from_str(&source_json).ok()?;
    let state = state_json
        .and_then(|state| serde_json::from_str(&state).ok())
        .unwrap_or(Value::Null);
    document(&source, &state, &appearance, &nonce())
}

/// A script that gives a running page the phone's new look (light or dark, text size, Reduce Motion), which it hears
/// as `mousse-appearance-change`, so a theme change keeps what the person did in it.
#[uniffi::export]
pub fn mobile_applet_appearance_script(appearance: MobileAppletAppearance) -> String {
    format!(
        "window.__mousseApplyAppearance&&window.__mousseApplyAppearance({});0",
        script_json(&appearance_value(&appearance))
    )
}

/// What a page reported through the bridge, checked: None for anything that isn't a report this phone takes.
#[uniffi::export]
pub fn mobile_applet_event(raw: String) -> Option<MobileAppletEvent> {
    if raw.len() > EVENT_LIMIT {
        return None;
    }
    let value: Value = serde_json::from_str(&raw).ok()?;
    let payload = &value["payload"];
    let text = |max: usize| -> Option<String> {
        let text: String = payload.as_str()?.chars().take(max).collect();
        Some(text)
    };
    match value["type"].as_str()? {
        "ready" => Some(MobileAppletEvent::Ready),
        "resize" => {
            let height = payload.as_f64().filter(|height| height.is_finite())?;
            Some(MobileAppletEvent::Resize {
                height: height.round().clamp(MIN_HEIGHT as f64, MAX_HEIGHT as f64) as u32,
            })
        }
        "state" => {
            let json = serde_json::to_string(payload).ok()?;
            (json.len() <= SAVE_LIMIT).then_some(MobileAppletEvent::State { json })
        }
        "error" => Some(MobileAppletEvent::Error {
            message: text(2000)?,
        }),
        "conversation-input" => text(4000)
            .filter(|text| !text.trim().is_empty())
            .map(|text| MobileAppletEvent::Input { text }),
        _ => None,
    }
}
