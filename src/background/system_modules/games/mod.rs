mod application;
mod domain;

use seelen_core::{
    rect::Rect,
    system_state::{GamepadState, InstalledGame, ZOrder},
};

use self::application::GamesManager;
use crate::{error::Result, platform::window::Window, utils::lock_free::TracedMutex};

/// The z-order last set for the live picture: (room, game, bar covered), so it is only changed
/// when it needs to, not on every frame.
static TV_LAYERS: TracedMutex<Option<(isize, isize, bool)>> = TracedMutex::new(None);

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

    /// Shows the game's window without its frame at `rect` (screen pixels), with the room's
    /// window right below it so the room is what shows around the TV. False once the game's
    /// window is gone.
    /// `expected` is where it was put last time: if the window is somewhere else now, the user
    /// moved, resized or maximized it themselves, and it is left alone (false).
    pub fn game_tv_place(
        hwnd: isize,
        rect: Rect,
        room: isize,
        expected: Option<Rect>,
    ) -> Result<bool> {
        let game = Window::from(hwnd);
        if !game.is_window() || game.is_minimized() {
            return Ok(false);
        }
        if let (Some(expected), Ok(now)) = (expected, game.outer_rect()) {
            let moved = (now.left - expected.left).abs() > 24
                || (now.top - expected.top).abs() > 24
                || (now.right - expected.right).abs() > 24
                || (now.bottom - expected.bottom).abs() > 24;
            if moved {
                return Ok(false);
            }
        }
        // a game that refuses (exclusive full screen, or running as administrator) just stays
        // as it is
        let _ = game.set_borderless(true);
        game.set_rect(&rect)?;
        let room = Window::from(room);
        if room.is_window() {
            let _ = room.place_below(&game);
        }
        Ok(true)
    }

    /// The live picture way of playing on the TV: the game is made borderless and full size
    /// once, the room's window goes on top of it (the room lets clicks through to the game) and
    /// shows a live picture of the game on its TV at `rect`. The top bar stays above the room
    /// until `cover_bar`. With `rect` None the picture is done: the room goes back behind and
    /// the game itself fills the monitor. False once the game is gone.
    pub fn game_tv_show(hwnd: isize, room: isize, rect: Option<Rect>, cover_bar: bool) -> Result<bool> {
        let game = Window::from(hwnd);
        let room_window = Window::from(room);
        if !game.is_window() || !room_window.is_window() {
            #[cfg(windows)]
            application::windows_tv::hide();
            return Ok(false);
        }
        // once: no frame, and the size of the room's monitor
        let full = room_window.outer_rect()?;
        if game.outer_rect().ok().as_ref() != Some(&full) {
            let _ = game.set_borderless(true);
            game.set_rect(&full)?;
        }
        match rect {
            Some(rect) => {
                let layers = Some((room, hwnd, cover_bar));
                let changed = *TV_LAYERS.lock() != layers;
                if changed {
                    let _ = room_window.set_z_order(ZOrder::TopMost);
                    if !cover_bar {
                        raise_top_bars();
                    }
                    *TV_LAYERS.lock() = layers;
                }
                #[cfg(windows)]
                application::windows_tv::show(room, hwnd, &rect)?;
            }
            None => {
                // full screen reached (marked with the game's handle negated): done only once
                let done = Some((room, -hwnd, true));
                if *TV_LAYERS.lock() != done {
                    #[cfg(windows)]
                    application::windows_tv::hide();
                    let _ = room_window.set_z_order(ZOrder::NoTopMost);
                    let _ = room_window.set_z_order(ZOrder::Bottom);
                    // the game covers the top bar while it plays
                    let _ = game.set_z_order(ZOrder::TopMost);
                    *TV_LAYERS.lock() = done;
                }
            }
        }
        Ok(true)
    }

    /// Gives the game its frame back and sends the room back behind everything.
    pub fn game_tv_release(hwnd: isize, room: isize) {
        *TV_LAYERS.lock() = None;
        #[cfg(windows)]
        application::windows_tv::hide();
        let game = Window::from(hwnd);
        if game.is_window() {
            let _ = game.set_z_order(ZOrder::NoTopMost);
            let _ = game.set_borderless(false);
        }
        let room = Window::from(room);
        if room.is_window() {
            let _ = room.set_z_order(ZOrder::NoTopMost);
            let _ = room.set_z_order(ZOrder::Bottom);
        }
    }
}

/// New UI's top bars back above everything (they stay visible over the room until the game's
/// picture reaches them).
fn raise_top_bars() {
    if let Ok(windows) = Window::enumerate() {
        for window in windows {
            if window.title() == "Fancy Toolbar" && window.process().is_seelen() {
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
