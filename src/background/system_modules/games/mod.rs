mod application;
mod domain;

use seelen_core::{
    rect::Rect,
    system_state::{GamepadState, InstalledGame, ZOrder},
};

use self::application::GamesManager;
use crate::{error::Result, platform::window::Window};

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
    /// window (not the desktop, the taskbar or New UI itself).
    pub fn game_tv_find() -> Option<isize> {
        let window = Window::get_foregrounded();
        is_game_window(&window).then(|| window.address())
    }

    /// Shows the game's window without its frame at `rect` (screen pixels), with the room's
    /// window right below it so the room is what shows around the TV. False once the game's
    /// window is gone.
    pub fn game_tv_place(hwnd: isize, rect: Rect, room: isize) -> Result<bool> {
        let game = Window::from(hwnd);
        if !game.is_window() {
            return Ok(false);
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

    /// Gives the game its frame back and sends the room back behind everything.
    pub fn game_tv_release(hwnd: isize, room: isize) {
        let game = Window::from(hwnd);
        if game.is_window() {
            let _ = game.set_borderless(false);
        }
        let room = Window::from(room);
        if room.is_window() {
            let _ = room.set_z_order(ZOrder::Bottom);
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
