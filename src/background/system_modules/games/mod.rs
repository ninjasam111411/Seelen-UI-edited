mod application;
mod domain;

use seelen_core::{
    rect::Rect,
    system_state::{GamepadState, InstalledGame, ZOrder},
};

use self::application::GamesManager;
use crate::{
    error::Result,
    platform::window::{Window, WindowState},
    utils::lock_free::TracedMutex,
};

impl crate::tauri_handlers::Handlers {
    pub fn get_installed_games() -> Vec<InstalledGame> {
        GamesManager::instance().installed_games()
    }

    pub fn get_media_folder_items() -> Vec<std::path::PathBuf> {
        GamesManager::instance().media_folder_items()
    }

    /// What is in a folder, for looking through it in the room's file sorter: (path, is folder),
    /// folders first, then by name. Hidden and system files are left out.
    pub fn get_folder_content(path: std::path::PathBuf) -> Vec<(std::path::PathBuf, bool)> {
        folder_content(&path)
    }

    /// The first connected Xbox controller, only while the desktop (or a Seelen UI widget) is in
    /// front, so playing a game with it never moves the console home behind the game.
    pub fn get_gamepad_state() -> Option<GamepadState> {
        GamesManager::instance().gamepad_state()
    }

    /// The window of a game that was just started: the app in front, if it is a real app
    /// window (not the desktop, the taskbar or New UI itself) whose program started after the
    /// game was launched, so an app that was already open (like a browser or chat) is never taken.
    pub fn game_tv_find(launched_at_ms: f64) -> Option<isize> {
        let window = Window::get_foregrounded();
        if !is_game_window(&window) {
            return None;
        }
        // a few seconds of slack for clocks and launchers that start a moment early
        let since = (launched_at_ms as u64).saturating_sub(5_000);
        let started = window.process().started_at_ms().ok()?;
        (started >= since).then(|| window.address())
    }

    /// The live picture way of playing on the TV: the game is made borderless and full size
    /// once, the room's window goes on top of it (the room lets clicks through to the game) and
    /// shows a live picture of the game on its TV at `rect`. The top bar stays above the room
    /// until `cover_bar`. With `rect` None the picture is done: the room goes back behind and
    /// the game itself fills the monitor. False once the game is gone.
    /// While another app is in front (the user switched away), nothing is kept on top of it.
    pub fn game_tv_show(
        hwnd: isize,
        room: isize,
        rect: Option<Rect>,
        cover_bar: bool,
    ) -> Result<bool> {
        let game = Window::from(hwnd);
        let room_window = Window::from(room);
        if !game.is_window() || !room_window.is_window() {
            #[cfg(windows)]
            application::windows_tv::hide();
            *TV_LAYERS.lock() = None;
            return Ok(false);
        }
        take_game(&game, &room_window)?;

        let front = Window::get_foregrounded();
        let in_front =
            front.address() == hwnd || front.process().is_seelen() || front.is_desktop();
        let layers = match (&rect, in_front) {
            (_, false) => Layers::Away,
            (Some(_), true) => Layers::Picture(cover_bar),
            (None, true) => Layers::Full,
        };
        let changed = {
            let mut last = TV_LAYERS.lock();
            let changed = *last != Some((room, hwnd, layers));
            *last = Some((room, hwnd, layers));
            changed
        };
        match layers {
            Layers::Away => {
                if changed {
                    #[cfg(windows)]
                    application::windows_tv::hide();
                    let _ = room_window.set_z_order(ZOrder::NoTopMost);
                    let _ = room_window.set_z_order(ZOrder::Bottom);
                    let _ = game.set_z_order(ZOrder::NoTopMost);
                }
            }
            Layers::Picture(cover_bar) => {
                if changed {
                    let _ = game.set_z_order(ZOrder::NoTopMost);
                    let _ = room_window.set_z_order(ZOrder::TopMost);
                    if !cover_bar {
                        raise_top_bars();
                    }
                }
                #[cfg(windows)]
                application::windows_tv::show(room, hwnd, rect.as_ref().ok_or("no picture")?)?;
            }
            Layers::Full => {
                if changed {
                    #[cfg(windows)]
                    application::windows_tv::hide();
                    let _ = room_window.set_z_order(ZOrder::NoTopMost);
                    let _ = room_window.set_z_order(ZOrder::Bottom);
                    // the game covers the top bar while it plays
                    let _ = game.set_z_order(ZOrder::TopMost);
                }
            }
        }
        Ok(true)
    }

    /// Gives the game back its own frame and size, and sends the room back behind everything.
    pub fn game_tv_release(hwnd: isize, room: isize) {
        *TV_LAYERS.lock() = None;
        #[cfg(windows)]
        application::windows_tv::hide();
        let taken = TV_GAME.lock().take();
        let game = Window::from(hwnd);
        if game.is_window() {
            let _ = game.set_z_order(ZOrder::NoTopMost);
            if let Some(taken) = taken.filter(|t| t.hwnd == hwnd) {
                if taken.removed_frame {
                    let _ = game.set_borderless(false);
                }
                let _ = game.set_rect(&taken.rect);
            }
        }
        let room = Window::from(room);
        if room.is_window() {
            let _ = room.set_z_order(ZOrder::NoTopMost);
            let _ = room.set_z_order(ZOrder::Bottom);
        }
    }
}

/// What is on top while a game plays on the TV.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Layers {
    /// another app is in front: nothing is kept on top
    Away,
    /// the room with the live picture on top (true: it covers the top bar too)
    Picture(bool),
    /// the game itself on top
    Full,
}

/// The z-order last set: (room, game, layers), so it is only changed when it needs to, not on
/// every frame.
static TV_LAYERS: TracedMutex<Option<(isize, isize, Layers)>> = TracedMutex::new(None);

/// The game being shown on the TV, with what it was like before, to give it back.
static TV_GAME: TracedMutex<Option<TakenGame>> = TracedMutex::new(None);

struct TakenGame {
    hwnd: isize,
    /// where it was before
    rect: Rect,
    /// it had a frame that was taken off
    removed_frame: bool,
}

/// True for the window of the game playing on the TV (sized by the room: nothing else should
/// move it).
pub fn is_tv_game(hwnd: isize) -> bool {
    TV_GAME.lock().as_ref().is_some_and(|t| t.hwnd == hwnd)
}

/// The first time a game is shown: no frame, and the size of the room's monitor. Done once, so
/// the game never changes size again (games reload when they do).
fn take_game(game: &Window, room: &Window) -> Result<()> {
    let hwnd = game.address();
    if is_tv_game(hwnd) {
        return Ok(());
    }
    let rect = game.outer_rect()?;
    // a game that refuses (exclusive full screen, or running as administrator) stays as it is
    let removed_frame = game.set_borderless(true).unwrap_or(false);
    *TV_GAME.lock() = Some(TakenGame {
        hwnd,
        rect,
        removed_frame,
    });
    let full = room.outer_rect()?;
    if game.outer_rect().ok().as_ref() != Some(&full) {
        game.set_rect(&full)?;
    }
    Ok(())
}

/// New UI's top bars back above everything (they stay visible over the room until the game's
/// picture reaches them).
fn raise_top_bars() {
    if let Ok(windows) = Window::enumerate() {
        for window in windows {
            if window.title() == "Fancy Toolbar" && window.process().is_seelen() {
                // the bar hides itself over full screen apps, like the game behind the room:
                // shown again here, as it is not covered yet
                if !window.is_visible() {
                    let _ = window.set_state_async(WindowState::ShownNoActivate);
                }
                let _ = window.set_z_order(ZOrder::TopMost);
            }
        }
    }
}

/// shells and tool windows that are never a game
const NOT_GAMES: [&str; 6] = [
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Progman",
    "WorkerW",
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
];

fn is_game_window(window: &Window) -> bool {
    if !window.is_window() || !window.is_visible() || window.is_minimized() || window.is_desktop() {
        return false;
    }
    if window.process().is_seelen() || NOT_GAMES.contains(&window.class().as_str()) {
        return false;
    }
    window
        .outer_rect()
        .is_ok_and(|r| r.right - r.left >= 320 && r.bottom - r.top >= 200)
}

/// most files a folder shows in the file sorter
const MAX_FOLDER_ENTRIES: usize = 2000;

fn folder_content(path: &std::path::Path) -> Vec<(std::path::PathBuf, bool)> {
    let Ok(read) = std::fs::read_dir(path) else {
        return Vec::new();
    };
    let mut entries: Vec<(std::path::PathBuf, bool)> = read
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.starts_with(['.', '$']) || name == "desktop.ini" || name == "thumbs.db" {
                return None;
            }
            let metadata = entry.metadata().ok()?;
            if application::is_hidden_file(&metadata) {
                return None;
            }
            Some((entry.path(), metadata.is_dir()))
        })
        .take(MAX_FOLDER_ENTRIES)
        .collect();
    entries.sort_by(|(a, a_dir), (b, b_dir)| {
        let name =
            |p: &std::path::PathBuf| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
        b_dir.cmp(a_dir).then_with(|| name(a).cmp(&name(b)))
    });
    entries
}
