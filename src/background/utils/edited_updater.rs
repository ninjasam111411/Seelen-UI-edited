//! Updates for this personal edited build, from the GitHub release of its fork.
//!
//! Every push to the fork builds a new installer and publishes it with `edited-version.txt`,
//! which holds the commit it was built from. Builds made by that workflow embed the same commit
//! (`SLU_EDITED_SHA`). On launch, if the published commit differs, the new installer is
//! downloaded, Seelen UI closes normally (so the taskbar is restored), and the installer runs
//! in its update mode and opens the app again. Local builds have no embedded commit and never
//! update themselves.

use std::{path::PathBuf, time::Duration};

use seelen_core::state::{HideMode, SeelenWegMode};

use crate::{
    error::ResultLogExt, get_tokio_handle, state::FULL_STATE,
    utils::constants::SEELEN_COMMON,
};

const RELEASE_URL: &str =
    "https://github.com/ninjasam111411/Seelen-UI-edited/releases/download/edited-latest";
const BUILD_SHA: Option<&str> = option_env!("SLU_EDITED_SHA");
/// waits for the desktop to settle after login before checking
const START_DELAY: Duration = Duration::from_secs(20);
/// how often a new build is looked for while Seelen UI runs (only a tiny text file is fetched)
const CHECK_EVERY: Duration = Duration::from_secs(3 * 60);
/// after "Later", the same update is offered again this much later
const REMIND_AFTER: Duration = Duration::from_secs(60 * 60);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// One-time changes to settings saved by earlier edited builds, each recorded by a marker file so
/// the user can change the setting back afterwards.
pub fn migrate_settings() {
    migrate_toolbar();
    migrate_dock();
    migrate_dock_full_width();
    migrate_dock_tab();
    migrate_dock_no_gaps();
}

fn migrate_toolbar() {
    let marker = SEELEN_COMMON.app_data_dir().join("edited-migrated-toolbar-never-hide");
    if marker.exists() {
        return;
    }
    // the toolbar used to hide when a window covered it, which made it slide in and out every
    // time the mouse reached the top of the screen (e.g. for browser tabs)
    if FULL_STATE.load().settings.by_widget.fancy_toolbar.hide_mode != HideMode::Never {
        FULL_STATE.rcu(|state| {
            let mut state = state.cloned();
            state.settings.by_widget.fancy_toolbar.hide_mode = HideMode::Never;
            state
        });
        FULL_STATE.load().write_settings().log_error();
    }
    std::fs::write(&marker, b"done").log_error();
}

/// Same as the toolbar for the dock, which slid in and out over maximized and full screen apps.
fn migrate_dock() {
    let marker = SEELEN_COMMON.app_data_dir().join("edited-migrated-dock-never-hide");
    if marker.exists() {
        return;
    }
    if FULL_STATE.load().settings.by_widget.weg.hide_mode != HideMode::Never {
        FULL_STATE.rcu(|state| {
            let mut state = state.cloned();
            state.settings.by_widget.weg.hide_mode = HideMode::Never;
            state
        });
        FULL_STATE.load().write_settings().log_error();
    }
    std::fs::write(&marker, b"done").log_error();
}

/// The dock's strip showed the wallpaper on both sides of a centered dock (and around its margin)
/// above maximized windows: the dock now fills the strip, like a taskbar.
fn migrate_dock_full_width() {
    let marker = SEELEN_COMMON.app_data_dir().join("edited-migrated-dock-full-width");
    if marker.exists() {
        return;
    }
    let needed = {
        let state = FULL_STATE.load();
        let weg = &state.settings.by_widget.weg;
        weg.mode != SeelenWegMode::FullWidth || weg.margin != 0
    };
    if needed {
        FULL_STATE.rcu(|state| {
            let mut state = state.cloned();
            state.settings.by_widget.weg.mode = SeelenWegMode::FullWidth;
            state.settings.by_widget.weg.margin = 0;
            state
        });
        FULL_STATE.load().write_settings().log_error();
    }
    std::fs::write(&marker, b"done").log_error();
}

/// The dock folds into a small tab at the top (its "always hide" mode): pressing the tab opens it
/// as a compact, floating dock with bigger icons, and windows get the whole screen below the
/// toolbar.
fn migrate_dock_tab() {
    let marker = SEELEN_COMMON.app_data_dir().join("edited-migrated-dock-tab");
    if marker.exists() {
        return;
    }
    FULL_STATE.rcu(|state| {
        let mut state = state.cloned();
        let weg = &mut state.settings.by_widget.weg;
        weg.hide_mode = HideMode::Always;
        weg.mode = SeelenWegMode::MinContent;
        weg.margin = 8;
        weg.size = weg.size.max(48);
        state
    });
    FULL_STATE.load().write_settings().log_error();
    std::fs::write(&marker, b"done").log_error();
}

/// No space around the dock: it hangs right under the toolbar and its tab right under it.
fn migrate_dock_no_gaps() {
    let marker = SEELEN_COMMON.app_data_dir().join("edited-migrated-dock-no-gaps");
    if marker.exists() {
        return;
    }
    FULL_STATE.rcu(|state| {
        let mut state = state.cloned();
        state.settings.by_widget.weg.margin = 0;
        state
    });
    FULL_STATE.load().write_settings().log_error();
    std::fs::write(&marker, b"done").log_error();
}

/// Looks for a newer build in the background every few minutes: installed right away at start,
/// later only after asking.
pub fn start() {
    let Some(current) = BUILD_SHA.map(str::trim).filter(|sha| !sha.is_empty()) else {
        log::info!("Edited updater: local build, updates are off");
        return;
    };
    get_tokio_handle().spawn(async move {
        tokio::time::sleep(START_DELAY).await;
        // right after start nobody is in the middle of something: install without asking
        let mut ask = false;
        // the build that was put off with "Later", and when
        let mut postponed: Option<(PathBuf, std::time::Instant)> = None;
        loop {
            match check_and_download(current).await {
                Ok(Some(installer)) => {
                    let recently_postponed = postponed.as_ref().is_some_and(|(path, at)| {
                        *path == installer && at.elapsed() < REMIND_AFTER
                    });
                    if !recently_postponed {
                        let choice = if ask { ask_to_install().await } else { Choice::Now };
                        match choice {
                            Choice::Now => {
                                install(installer);
                                return;
                            }
                            Choice::NextStart => {
                                // it is installed by itself the next time Seelen UI starts (when
                                // the PC is turned on again): nothing more to ask until then
                                log::info!("Edited updater: update left for the next start");
                                return;
                            }
                            Choice::Later => {
                                log::info!("Edited updater: update put off for later");
                                postponed = Some((installer, std::time::Instant::now()));
                            }
                        }
                    }
                }
                Ok(None) => log::trace!("Edited updater: up to date ({current})"),
                Err(err) => log::warn!("Edited updater: check failed: {err}"),
            }
            ask = true;
            tokio::time::sleep(CHECK_EVERY).await;
        }
    });
}

enum Choice {
    Now,
    /// when the PC is turned off and on again
    NextStart,
    /// asked again in a while
    Later,
}

const INSTALL_NOW: &str = "Install now";
const NEXT_START: &str = "When I turn the PC on";
const LATER: &str = "Remind me later";

/// Asks before closing Seelen UI to update, since something may be open in it.
async fn ask_to_install() -> Choice {
    use tauri_plugin_dialog::{
        DialogExt, MessageDialogButtons, MessageDialogKind, MessageDialogResult,
    };
    let result = tokio::task::spawn_blocking(|| {
        crate::app::get_app_handle()
            .dialog()
            .message(
                "A new version of New UI is ready.\n\n\
                 Install now: New UI closes for about a minute and opens again by itself.\n\n\
                 When I turn the PC on: it is installed by itself the next time your PC starts, \
                 so turning the PC off at the end of the day is enough.",
            )
            .title("Update ready")
            .kind(MessageDialogKind::Info)
            .buttons(MessageDialogButtons::YesNoCancelCustom(
                INSTALL_NOW.to_string(),
                NEXT_START.to_string(),
                LATER.to_string(),
            ))
            .blocking_show_with_result()
    })
    .await
    .unwrap_or_default();
    match result {
        MessageDialogResult::Yes => Choice::Now,
        MessageDialogResult::No => Choice::NextStart,
        MessageDialogResult::Custom(label) if label == INSTALL_NOW => Choice::Now,
        MessageDialogResult::Custom(label) if label == NEXT_START => Choice::NextStart,
        _ => Choice::Later,
    }
}

/// Downloads the published installer when its commit differs from this build's.
async fn check_and_download(current: &str) -> Result<Option<PathBuf>, String> {
    let client = reqwest::Client::builder()
        .timeout(DOWNLOAD_TIMEOUT)
        .build()
        .map_err(|e| e.to_string())?;

    let published = client
        .get(format!("{RELEASE_URL}/edited-version.txt"))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?
        .text()
        .await
        .map_err(|e| e.to_string())?;
    let published = published.trim();
    if published.is_empty() || published.eq_ignore_ascii_case(current) {
        return Ok(None);
    }
    let path = SEELEN_COMMON.app_temp_dir().join(format!(
        "New-UI-Setup-{}.exe",
        &published[..published.len().min(12)]
    ));
    remove_old_installers(&path);
    // already downloaded on an earlier check (the update was put off)
    if std::fs::metadata(&path).is_ok_and(|m| m.len() >= 1_000_000) {
        return Ok(Some(path));
    }
    log::info!("Edited updater: new build {published} (running {current}), downloading");

    let bytes = client
        .get(format!("{RELEASE_URL}/Seelen-UI-Edited-Setup.exe"))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;
    // a real installer is tens of MB; anything tiny is an error page
    if bytes.len() < 1_000_000 {
        return Err(format!(
            "installer download too small ({} bytes)",
            bytes.len()
        ));
    }

    std::fs::create_dir_all(SEELEN_COMMON.app_temp_dir()).map_err(|e| e.to_string())?;
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(Some(path))
}

/// Installers of earlier updates are tens of MB each: only the one about to be used is kept.
fn remove_old_installers(keep: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(SEELEN_COMMON.app_temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path != keep && name.starts_with("New-UI-Setup-") && name.ends_with(".exe") {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Closes Seelen UI and installs the update with a small hidden helper (not elevated):
/// it starts the "NewUI Updater" scheduled task, which the installer registered with highest
/// privileges, so no Windows permission prompt appears; when the task is done it opens New UI
/// again. Builds installed before the task existed fall back to running the downloaded installer
/// (`/P` progress bar only, `/UPDATE` keeps the settings, `/R` opens the app again), which shows
/// the prompt one last time.
fn install(installer: PathBuf) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows::Win32::System::Threading::CREATE_NO_WINDOW;

        let app_exe = std::env::current_exe().unwrap_or_default();
        let done = app_exe
            .parent()
            .map(|dir| dir.join("update").join("done.txt"))
            .unwrap_or_default();
        let quote = |p: &std::path::Path| p.display().to_string().replace('\'', "''");
        let script = format!(
            r#"$ErrorActionPreference = 'SilentlyContinue'
$done = '{done}'
$before = if (Test-Path $done) {{ (Get-Item $done).LastWriteTime }} else {{ [datetime]::MinValue }}
Start-Sleep -Seconds 4
schtasks.exe /Run /TN 'NewUI Updater' | Out-Null
if ($LASTEXITCODE -ne 0) {{
  Start-Process -FilePath '{installer}' -ArgumentList '/P','/UPDATE','/R'
  exit
}}
$deadline = (Get-Date).AddMinutes(20)
while ((Get-Date) -lt $deadline) {{
  Start-Sleep -Seconds 3
  if ((Test-Path $done) -and (Get-Item $done).LastWriteTime -gt $before) {{ break }}
}}
Start-Sleep -Seconds 2
Start-Process -FilePath '{app}'
"#,
            done = quote(&done),
            installer = quote(&installer),
            app = quote(&app_exe),
        );
        std::fs::create_dir_all(SEELEN_COMMON.app_temp_dir()).log_error();
        let helper = SEELEN_COMMON.app_temp_dir().join("newui-update-helper.ps1");
        if let Err(err) = std::fs::write(&helper, script) {
            log::error!("Edited updater: could not write the update helper: {err}");
            return;
        }
        let spawned = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&helper)
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn();
        match spawned {
            Ok(_) => {
                log::info!("Edited updater: installing (fallback installer {})", installer.display());
                crate::app::get_app_handle().exit(0);
            }
            Err(err) => log::error!("Edited updater: could not start the update helper: {err}"),
        }
    }
    #[cfg(not(windows))]
    log::warn!("Edited updater: installing is only supported on Windows ({installer:?})");
}
