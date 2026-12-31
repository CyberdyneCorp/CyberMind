use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use anyhow::{Context, Result, anyhow, bail};
use cybermind_core::Date;
use cybermind_live::Account;
use futures::FutureExt;
use futures::channel::{mpsc, oneshot};
use futures::future::LocalBoxFuture;
use gpui::{App, Application};
use gpui_platform_web::{CanvasFontFallback, WebBackendPreference, WebPlatform};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    Blob, BlobPropertyBag, HtmlAnchorElement, HtmlInputElement, IdbDatabase, IdbRequest,
    IdbTransaction, IdbTransactionMode, Url,
};

use super::{LiveCall, OpenedFile, Release, SavedFile};

const SESSION_KEY: &str = "cybermind.session";
const STORE: &str = "sessions";

pub fn application() -> Application {
    gpui_platform::web_init();
    // Browser fonts stand in for emoji and CJK, which the bundled font lacks.
    let platform = WebPlatform::new_with_backend_and_font_fallback(
        false,
        WebBackendPreference::Auto,
        CanvasFontFallback::EmojiAndCjk,
    );
    Application::with_platform(Rc::new(platform))
}

/// Enlarges the whole page. GPUI would take only its canvas, and then the
/// browser does not let any key through to the text field that GPUI listens to.
pub fn toggle_full_screen(_: &gpui::Window) {
    let document = web_sys::window().and_then(|window| window.document());
    let Some(document) = document else { return };
    if document.fullscreen_element().is_some() {
        document.exit_fullscreen();
    } else if let Some(page) = document.document_element() {
        page.request_fullscreen().ok();
    }
}

fn js_error(error: JsValue) -> anyhow::Error {
    anyhow!("{error:?}")
}

fn document() -> Result<web_sys::Document> {
    let window = web_sys::window().context("there is no browser window")?;
    window.document().context("there is no document")
}

fn create<T: JsCast>(tag: &str) -> Result<T> {
    let element = document()?.create_element(tag).map_err(js_error)?;
    let element = element.dyn_into::<T>();
    element.map_err(|_| anyhow!("<{tag}> is not supported"))
}

/// Opens the browser's file chooser. It has to appear while the click or key
/// press is being handled, so this is not deferred to the future.
pub fn pick_file(
    _cx: &App,
    extensions: &[&str],
) -> LocalBoxFuture<'static, Result<Option<OpenedFile>>> {
    let chosen = show_file_chooser(extensions);
    async move {
        let Some(file) = chosen?.await.unwrap_or(None) else {
            return Ok(None);
        };
        let buffer = JsFuture::from(file.array_buffer())
            .await
            .map_err(js_error)?;
        Ok(Some(OpenedFile {
            name: file.name(),
            path: None,
            bytes: js_sys::Uint8Array::new(&buffer).to_vec(),
        }))
    }
    .boxed_local()
}

fn show_file_chooser(extensions: &[&str]) -> Result<oneshot::Receiver<Option<web_sys::File>>> {
    let input: HtmlInputElement = create("input")?;
    input.set_type("file");
    let extensions = extensions.iter().map(|e| format!(".{e}"));
    input.set_accept(&extensions.collect::<Vec<_>>().join(","));
    let (sender, receiver) = oneshot::channel();
    let sender = Rc::new(RefCell::new(Some(sender)));
    for event in ["change", "cancel"] {
        let (sender, source) = (sender.clone(), input.clone());
        let listener = Closure::once_into_js(move || {
            if let Some(sender) = sender.borrow_mut().take() {
                let file = source.files().and_then(|files| files.get(0));
                sender.send(file).ok();
            }
        });
        input
            .add_event_listener_with_callback(event, listener.unchecked_ref())
            .map_err(js_error)?;
    }
    input.click();
    Ok(receiver)
}

/// Saves through the browser's download list.
pub fn save_as(
    _cx: &App,
    name: &str,
    bytes: Vec<u8>,
) -> LocalBoxFuture<'static, Result<Option<SavedFile>>> {
    let result = download(name, &bytes).map(|()| {
        Some(SavedFile {
            name: name.to_owned(),
            path: None,
        })
    });
    async move { result }.boxed_local()
}

fn download(name: &str, bytes: &[u8]) -> Result<()> {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let options = BlobPropertyBag::new();
    options.set_type("application/octet-stream");
    let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &options).map_err(js_error)?;
    let url = Url::create_object_url_with_blob(&blob).map_err(js_error)?;
    let link: HtmlAnchorElement = create("a")?;
    link.set_href(&url);
    link.set_download(name);
    link.click();
    // The download holds its own reference by the time click() returns.
    Url::revoke_object_url(&url).map_err(js_error)
}

pub fn write_file(_path: &Path, _bytes: &[u8]) -> Result<()> {
    bail!("browsers cannot write to a path")
}

pub fn today() -> Date {
    let now = js_sys::Date::new_0();
    let year = now.get_full_year() as i32;
    Date::new(year, now.get_month() + 1, now.get_date()).unwrap_or_default()
}

// ---- session ---------------------------------------------------------------
// IndexedDB, because the simpler `localStorage` is full after about 5 MB.

pub async fn load_session() -> Option<String> {
    let stored = read_session().await.ok().flatten();
    // Where versions before IndexedDB kept it.
    stored.or_else(|| {
        let storage = web_sys::window()?.local_storage().ok()??;
        storage.get_item(SESSION_KEY).ok()?
    })
}

async fn read_session() -> Result<Option<String>> {
    let transaction = transaction(IdbTransactionMode::Readonly).await?;
    let store = transaction.object_store(STORE).map_err(js_error)?;
    let request = store.get(&SESSION_KEY.into()).map_err(js_error)?;
    Ok(result_of(&request).await?.as_string())
}

pub async fn store_session(session: String) -> Result<()> {
    let transaction = transaction(IdbTransactionMode::Readwrite).await?;
    let store = transaction.object_store(STORE).map_err(js_error)?;
    store
        .put_with_key(&session.into(), &SESSION_KEY.into())
        .map_err(js_error)?;
    // A full disk shows only when the transaction ends.
    let (settled, ended) = signal();
    transaction.set_oncomplete(Some(&settled));
    transaction.set_onabort(Some(&settled));
    ended.await?;
    match transaction.error() {
        Some(error) => bail!("{}", error.message()),
        None => Ok(()),
    }
}

async fn transaction(mode: IdbTransactionMode) -> Result<IdbTransaction> {
    let window = web_sys::window().context("there is no browser window")?;
    let factory = window.indexed_db().map_err(js_error)?;
    let factory = factory.context("browser storage is turned off")?;
    let request = factory.open_with_u32("cybermind", 1).map_err(js_error)?;
    let opening = request.clone();
    // Runs once in every browser, the first time the app is used there.
    let create = Closure::once_into_js(move || {
        if let Ok(database) = opening.result() {
            let database: IdbDatabase = database.unchecked_into();
            database.create_object_store(STORE).ok();
        }
    });
    request.set_onupgradeneeded(Some(create.unchecked_ref()));
    let database: IdbDatabase = result_of(&request).await?.unchecked_into();
    let transaction = database.transaction_with_str_and_mode(STORE, mode);
    // Waits for the transaction, so another tab is never locked out.
    database.close();
    transaction.map_err(js_error)
}

async fn result_of(request: &IdbRequest) -> Result<JsValue> {
    let (settled, ended) = signal();
    request.set_onsuccess(Some(&settled));
    request.set_onerror(Some(&settled));
    ended.await?;
    request.result().map_err(js_error)
}

/// A callback that ends the wait on the receiver.
fn signal() -> (js_sys::Function, oneshot::Receiver<()>) {
    let (sender, receiver) = oneshot::channel();
    let callback = Closure::once_into_js(move || {
        sender.send(()).ok();
    });
    (callback.unchecked_into(), receiver)
}

// ---- the assistant ---------------------------------------------------------

/// Other scripts on the page could read anything the browser stores.
pub const KEY_STORAGE: &str = "The key is forgotten when you close this tab. Use a key with a \
                               spending limit, and only on a site you trust.";

pub fn load_key() -> Result<Option<String>> {
    Ok(None)
}

pub fn store_key(_key: Option<&str>) -> Result<()> {
    Ok(())
}

/// Runs a future that needs the network. Dropping the result stops it.
pub fn network<T: 'static>(
    future: impl Future<Output = Result<T>> + 'static,
) -> LocalBoxFuture<'static, Result<T>> {
    future.boxed_local()
}

/// Futures stay in the one thread that there is.
pub trait Movable {}

impl<T> Movable for T {}

/// Where shared maps are. The page names the server in `<meta>`; without it the
/// app has no sharing at all.
pub fn account() -> Option<Account> {
    let meta = |name: &str| {
        let found = document()
            .ok()?
            .query_selector(&format!("meta[name={name}]"));
        let content = found.ok()??.get_attribute("content")?;
        Some(content).filter(|content| !content.is_empty())
    };
    // Until there is a way to sign in.
    let storage = web_sys::window()?.session_storage().ok()??;
    let address = web_sys::window()?.location().href().ok()?;
    let page = address.split(['#', '?']).next()?;
    Some(Account {
        server: meta("cybermind-server")?,
        app: page.to_owned(),
        token: storage.get_item("cybermind.token").ok()??,
        organization: storage.get_item("cybermind.organization").ok()?,
    })
}

/// The link that opened the page, if it is one to a shared map. It leaves the
/// address bar, because an invitation is a secret.
pub fn opened_link() -> Option<String> {
    let window = web_sys::window()?;
    let link = window.location().hash().ok()?;
    let is_shared = ["#map=", "#invitation="]
        .iter()
        .any(|start| link.starts_with(start));
    if !is_shared {
        return None;
    }
    let (page, address) = (window.location(), window.history().ok()?);
    let page = page.pathname().ok()? + &page.search().ok()?;
    address
        .replace_state_with_url(&JsValue::NULL, "", Some(&page))
        .ok();
    Some(link)
}

/// Other programs cannot reach a page in the browser.
pub struct LiveCalls;

pub const HAS_LIVE_CALLS: bool = false;

pub fn live_calls() -> Result<(LiveCalls, mpsc::UnboundedReceiver<LiveCall>)> {
    bail!("this needs the desktop app")
}

/// Trunk.toml puts the page beside the app.
pub fn open_licences(_cx: &App) -> Result<()> {
    let window = web_sys::window().context("there is no browser window")?;
    // Later and without GPUI: Safari draws the app again while it opens a
    // page, which fails as long as the app is busy.
    wasm_bindgen_futures::spawn_local(async move {
        window.open_with_url("licences/index.html").ok();
    });
    Ok(())
}

/// A page is always the version that its server has.
pub fn find_update() -> Option<LocalBoxFuture<'static, Result<Option<Release>>>> {
    None
}

pub fn install_update(_release: Release) -> LocalBoxFuture<'static, Result<PathBuf>> {
    async { bail!("reload the page instead") }.boxed_local()
}
