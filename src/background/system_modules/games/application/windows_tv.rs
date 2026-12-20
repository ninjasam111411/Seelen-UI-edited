//! A live picture of a game's window drawn on the room's TV (a DWM thumbnail), so the game
//! itself never has to change size while the view moves in.

use seelen_core::rect::Rect;
use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Dwm::{
        DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY,
        DWM_TNP_VISIBLE, DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
    },
};

use crate::{error::Result, utils::lock_free::TracedMutex};

static THUMBNAIL: TracedMutex<Option<TvThumbnail>> = TracedMutex::new(None);

struct TvThumbnail {
    handle: isize,
    room: isize,
    game: isize,
}

impl Drop for TvThumbnail {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.handle);
        }
    }
}

/// Shows the game's window inside the room's window at `rect` (physical pixels relative to the
/// room window's client area).
pub fn show(room: isize, game: isize, rect: &Rect) -> Result<()> {
    let mut slot = THUMBNAIL.lock();
    let reuse = slot.as_ref().is_some_and(|t| t.room == room && t.game == game);
    if !reuse {
        *slot = None;
        let handle = unsafe { DwmRegisterThumbnail(HWND(room as _), HWND(game as _))? };
        *slot = Some(TvThumbnail { handle, room, game });
    }
    let thumbnail = slot.as_ref().ok_or("no thumbnail")?;
    let properties = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | DWM_TNP_VISIBLE | DWM_TNP_SOURCECLIENTAREAONLY,
        rcDestination: RECT {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        },
        opacity: 255,
        fVisible: true.into(),
        fSourceClientAreaOnly: true.into(),
        ..Default::default()
    };
    unsafe { DwmUpdateThumbnailProperties(thumbnail.handle, &properties)? };
    Ok(())
}

/// Stops drawing the picture.
pub fn hide() {
    *THUMBNAIL.lock() = None;
}
