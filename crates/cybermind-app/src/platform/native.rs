use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, Result, bail, ensure};
use cybermind_core::Date;
use cybermind_live::Account;
use cybermind_mcp::Live;
use cybermind_update::{Installed, Place, Source};
use futures::FutureExt;
use futures::channel::{mpsc, oneshot};
use futures::future::{BoxFuture, LocalBoxFuture};
use gpui::{App, Application, PathPromptOptions, Window};
use tokio::runtime::Runtime;

use super::{LiveCall, OpenedFile, Release, SavedFile};

pub fn application() -> Application {
    gpui_platform::application()
}

/// The Dock takes the icon from the installed app. A program started without
/// one, as while developing, has to bring its own.
#[cfg(target_os = "macos")]
pub fn show_icon_in_dock() {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::{NSBundle, NSData};

    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    if NSBundle::mainBundle().bundleIdentifier().is_some() {
        return;
    }
    let picture = NSData::with_bytes(include_bytes!("../../../../packaging/icon.png"));
    let icon = NSImage::initWithData(NSImage::alloc(), &picture);
    // SAFETY: this is the main thread, and the image is a valid one or none.
    unsafe {
        NSApplication::sharedApplication(main_thread).setApplicationIconImage(icon.as_deref())
    };
}

/// GPUI does not know what menus call these keys, and macOS then shows the
/// first letter of their names: "T" for Tab.
#[cfg(target_os = "macos")]
const KEYS_IN_MENUS: [(&str, &str); 2] = [("tab", "\t"), ("enter", "\r")];

/// Corrects the keys that the menu bar shows. For after every change of it.
#[cfg(target_os = "macos")]
pub fn name_keys_in_menus() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    use objc2_foundation::NSString;

    let bar =
        MainThreadMarker::new().and_then(|main| NSApplication::sharedApplication(main).mainMenu());
    let menus = bar.iter().flat_map(|bar| bar.itemArray());
    let items = menus
        .filter_map(|menu| menu.submenu())
        .flat_map(|menu| menu.itemArray());
    for item in items {
        let key = item.keyEquivalent().to_string();
        if let Some((_, symbol)) = KEYS_IN_MENUS.iter().find(|(name, _)| *name == key) {
            item.setKeyEquivalent(&NSString::from_str(symbol));
        }
    }
}

pub fn toggle_full_screen(window: &Window) {
    window.toggle_fullscreen();
}

pub fn read_file(path: &Path) -> Result<OpenedFile> {
    let bytes =
        std::fs::read(path).with_context(|| format!("{} cannot be read", path.display()))?;
    Ok(OpenedFile {
        name: file_name(path),
        path: Some(path.to_owned()),
        bytes,
    })
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// The system dialog cannot filter by extension; unusable files are refused
/// when they are read.
pub fn pick_file(
    cx: &App,
    _extensions: &[&str],
) -> LocalBoxFuture<'static, Result<Option<OpenedFile>>> {
    let paths = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("Open".into()),
    });
    async move {
        let paths = paths.await??;
        let path = paths.and_then(|paths| paths.into_iter().next());
        path.map(|path| read_file(&path)).transpose()
    }
    .boxed_local()
}

/// Asks where to save and writes the file there.
pub fn save_as(
    cx: &App,
    name: &str,
    bytes: Vec<u8>,
) -> LocalBoxFuture<'static, Result<Option<SavedFile>>> {
    let directory = std::env::home_dir().map_or_else(PathBuf::new, |home| home.join("Documents"));
    let path = cx.prompt_for_new_path(&directory, Some(name));
    async move {
        let Some(path) = path.await?? else {
            return Ok(None);
        };
        write_file(&path, &bytes)?;
        Ok(Some(SavedFile {
            name: file_name(&path),
            path: Some(path),
        }))
    }
    .boxed_local()
}

/// Replaces a file in one step, so a crash cannot leave half of it.
pub fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut partial = path.as_os_str().to_owned();
    partial.push(".partial");
    let partial = PathBuf::from(partial);
    std::fs::write(&partial, bytes)
        .and_then(|()| std::fs::rename(&partial, path))
        .with_context(|| format!("{} cannot be written", path.display()))
}

pub fn today() -> Date {
    let today = jiff::Zoned::now().date();
    let (month, day) = (today.month() as u32, today.day() as u32);
    Date::new(today.year().into(), month, day).unwrap_or_default()
}

fn session_file() -> Option<PathBuf> {
    Some(cybermind_mcp::data_folder()?.join("session.json"))
}

pub async fn load_session() -> Option<String> {
    std::fs::read_to_string(session_file()?).ok()
}

pub async fn store_session(session: String) -> Result<()> {
    let path = session_file().context("there is no data folder")?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    write_file(&path, session.as_bytes())
}

// ---- the assistant ---------------------------------------------------------

pub const KEY_STORAGE: &str = "The key is kept in the keychain of this computer.";

fn key_entry() -> Result<keyring::Entry> {
    Ok(keyring::Entry::new("CyberMind", "Claude API key")?)
}

/// May wait for the user to unlock the keychain.
pub fn load_key() -> Result<Option<String>> {
    match key_entry()?.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(error).context("The keychain cannot be read"),
    }
}

pub fn store_key(key: Option<&str>) -> Result<()> {
    let entry = key_entry()?;
    let stored = match key {
        Some(key) => entry.set_password(key),
        None => entry.delete_credential(),
    };
    match stored {
        Err(keyring::Error::NoEntry) => Ok(()),
        stored => stored.context("The keychain cannot be changed"),
    }
}

/// Runs a future that needs the network. Dropping the result stops it.
pub fn network<T: Send + 'static>(
    future: impl Future<Output = Result<T>> + Send + 'static,
) -> BoxFuture<'static, Result<T>> {
    static RUNTIME: OnceLock<Option<Runtime>> = OnceLock::new();
    // Tests have no network, and their clock is not the one of the runtime.
    if cfg!(test) {
        return future.boxed();
    }
    let start = || {
        let mut builder = tokio::runtime::Builder::new_multi_thread();
        builder.worker_threads(1).enable_all().build().ok()
    };
    let Some(runtime) = RUNTIME.get_or_init(start) else {
        return async { bail!("The network cannot be used") }.boxed();
    };
    let mut task = AbortOnDrop(runtime.spawn(future));
    async move { (&mut task.0).await? }.boxed()
}

/// What futures for [`network`] have to be: they run in another thread.
pub trait Movable: Send {}

impl<T: Send> Movable for T {}

/// Where shared maps are. Without the address of a server the app has no
/// sharing at all.
pub fn account() -> Option<Account> {
    let setting = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    if cfg!(test) {
        return None;
    }
    let built_in = option_env!("CYBERMIND_SERVER").map(str::to_owned);
    let server = setting("CYBERMIND_SERVER").or(built_in)?;
    let built_in = option_env!("CYBERMIND_WEB_APP").map(str::to_owned);
    Some(Account {
        app: setting("CYBERMIND_WEB_APP")
            .or(built_in)
            .unwrap_or_else(|| server.clone()),
        server,
        // Until there is a way to sign in.
        token: setting("CYBERMIND_TOKEN")?,
        organization: setting("CYBERMIND_ORGANIZATION"),
    })
}

/// Links to shared maps lead to the web app.
pub fn opened_link() -> Option<String> {
    None
}

struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Tool calls from other assistants for the open map, while this is kept.
pub struct LiveCalls(#[expect(dead_code, reason = "listens until dropped")] Live);

pub const HAS_LIVE_CALLS: bool = true;

pub fn live_calls() -> Result<(LiveCalls, mpsc::UnboundedReceiver<LiveCall>)> {
    let file = cybermind_mcp::live_file().context("there is no data folder")?;
    let (sender, receiver) = mpsc::unbounded();
    let live = Live::start(file, move |tool, args| {
        let (answer, result) = oneshot::channel();
        let call = LiveCall { tool, args, answer };
        sender
            .unbounded_send(call)
            .context("CyberMind is closing")?;
        futures::executor::block_on(result).context("CyberMind is closing")?
    })?;
    Ok((LiveCalls(live), receiver))
}

// ---- updates ---------------------------------------------------------------

/// `None` if this build has no source for updates.
pub fn find_update() -> Option<BoxFuture<'static, Result<Option<Release>>>> {
    let source = Source::built_in()?;
    if let Some(installed) = installed() {
        installed.clean_up();
    }
    Some(network(async move {
        let found = cybermind_update::check(&source, env!("CARGO_PKG_VERSION")).await?;
        Ok(found.map(|update| Release {
            version: update.version.to_string(),
            notes: update.notes.clone(),
            update,
        }))
    }))
}

fn installed() -> Option<Installed> {
    Installed::of(&std::env::current_exe().ok()?.canonicalize().ok()?)
}

/// Returns what to start again.
pub fn install_update(release: Release) -> BoxFuture<'static, Result<PathBuf>> {
    network(async move {
        // On Linux the path of a program changes when its file is replaced.
        let program = std::env::current_exe()?.canonicalize()?;
        let installed = Installed::of(&program).context("the app has no folder")?;
        ensure!(
            installed.is_writable(),
            "you may not change the folder of the app. On a Mac, move CyberMind into the \
             Applications folder first. If it came from a .deb, install the newer .deb"
        );
        let archive = release.update.download().await?;
        installed.replace(&archive)?;
        Ok(match installed.place {
            Place::Bundle(bundle) => bundle,
            Place::Folder(_) => program,
        })
    })
}

// ---- licences --------------------------------------------------------------

/// Shows the licence texts of the libraries, fonts and icons in the app.
pub fn open_licences(cx: &App) -> Result<()> {
    let page = licences_of(&std::env::current_exe()?.canonicalize()?);
    let page = page.context("The licence texts are part of the packages of CyberMind")?;
    cx.open_with_system(&page);
    Ok(())
}

/// Where packaging/package.py puts them.
fn licences_of(program: &Path) -> Option<PathBuf> {
    let folder = program.parent()?;
    let places = [
        Some(folder.join("licences")),
        folder
            .parent()
            .map(|above| above.join("Resources/licences")),
        folder
            .parent()
            .map(|above| above.join("share/cybermind/licences")),
    ];
    let mut pages = places.into_iter().flatten().map(|p| p.join("index.html"));
    pages.find(|page| page.is_file())
}

/// Files the user opens with the app from outside, such as by a double click.
pub fn opened_files(app: &Application) -> mpsc::UnboundedReceiver<PathBuf> {
    let (sender, receiver) = mpsc::unbounded();
    app.on_open_urls(move |urls| {
        let paths = urls.iter().filter_map(|url| {
            let url = url::Url::parse(url).ok()?;
            url.to_file_path().ok()
        });
        for path in paths {
            sender.unbounded_send(path).ok();
        }
    });
    receiver
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_licences_of_every_package_are_found() {
        let root = std::env::temp_dir().join(format!("cybermind licences {}", std::process::id()));
        for (program, licences) in [
            (
                "CyberMind.app/Contents/MacOS",
                "CyberMind.app/Contents/Resources/licences",
            ),
            ("CyberMind", "CyberMind/licences"),
            ("usr/bin", "usr/share/cybermind/licences"),
        ] {
            let program = root.join(program).join("cybermind");
            assert_eq!(licences_of(&program), None);
            let folder = root.join(licences);
            std::fs::create_dir_all(&folder).unwrap();
            let page = folder.join("index.html");
            std::fs::write(&page, "").unwrap();
            assert_eq!(licences_of(&program), Some(page));
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
