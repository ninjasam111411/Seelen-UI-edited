use windows::Win32::{
    Foundation::{VARIANT_FALSE, VARIANT_TRUE},
    System::TaskScheduler::{
        IExecAction2, ITaskFolder, ITaskService, TASK_ACTION_EXEC, TASK_CREATE_OR_UPDATE,
        TASK_LOGON_INTERACTIVE_TOKEN, TASK_RUNLEVEL_HIGHEST, TASK_TRIGGER_LOGON, TaskScheduler,
    },
    UI::Shell::FOLDERID_LocalAppData,
};
use windows_core::{BSTR, Interface};

use crate::{
    enviroment::was_installed_using_msix,
    error::Result,
    windows_api::{WindowsApi, com::Com},
};

pub struct TaskSchedulerHelper {}

static GROUP_FOLDER: &str = "\\New UI";
static SERVICE_TASK_NAME: &str = "New UI Service";
// before the rename the tasks lived in \Seelen
static LEGACY_FOLDER: &str = "\\Seelen";
static OLD_APP_TASK_NAME: &str = "Seelen-UI";
static LEGACY_SERVICE_TASK_NAME: &str = "Seelen UI Service";

impl TaskSchedulerHelper {
    unsafe fn get_task_service() -> Result<ITaskService> {
        unsafe {
            let task_service: ITaskService = Com::create_instance(&TaskScheduler)?;
            task_service.Connect(
                &Default::default(),
                &Default::default(),
                &Default::default(),
                &Default::default(),
            )?;
            Ok(task_service)
        }
    }

    unsafe fn register_task(folder: &ITaskFolder, task_name: &str, task_xml: &BSTR) -> Result<()> {
        unsafe {
            folder.RegisterTask(
                &task_name.into(),
                task_xml,
                TASK_CREATE_OR_UPDATE.0,
                &Default::default(),
                &Default::default(),
                TASK_LOGON_INTERACTIVE_TOKEN,
                &Default::default(),
            )?;
            log::debug!("Registered task {}", task_name);
            Ok(())
        }
    }

    /// this task handles the startup of the service and the app on login
    pub fn create_service_task() -> Result<()> {
        log::debug!("Creating service task...");
        let service_path = if was_installed_using_msix() {
            WindowsApi::known_folder(FOLDERID_LocalAppData)?
                .join("Microsoft\\WindowsApps\\newui-service.exe")
        } else {
            std::env::current_exe()?
        };
        Com::run_with_context(|| unsafe {
            let task_service = Self::get_task_service()?;
            // tasks from before the rename: remember if they ran on logon, then remove them
            let root_folder = task_service.GetFolder(&"\\".into())?;
            let mut run_on_logon = true;
            if let Ok(legacy) = task_service.GetFolder(&LEGACY_FOLDER.into()) {
                if let Ok(old) = legacy
                    .GetTask(&LEGACY_SERVICE_TASK_NAME.into())
                    .or_else(|_| legacy.GetTask(&OLD_APP_TASK_NAME.into()))
                {
                    let mut count = 0i32;
                    if old
                        .Definition()
                        .and_then(|d| d.Triggers())
                        .and_then(|t| t.Count(&mut count))
                        .is_ok()
                    {
                        run_on_logon = count > 0;
                    }
                }
                let _ = legacy.DeleteTask(&LEGACY_SERVICE_TASK_NAME.into(), 0);
                let _ = legacy.DeleteTask(&OLD_APP_TASK_NAME.into(), 0);
                let _ = root_folder.DeleteFolder(&LEGACY_FOLDER.into(), 0);
            };
            // an existing New UI task keeps its own setting
            if let Ok(folder) = task_service.GetFolder(&GROUP_FOLDER.into())
                && let Ok(current) = folder.GetTask(&SERVICE_TASK_NAME.into())
            {
                let mut count = 0i32;
                if current
                    .Definition()
                    .and_then(|d| d.Triggers())
                    .and_then(|t| t.Count(&mut count))
                    .is_ok()
                {
                    run_on_logon = count > 0;
                }
            }

            let task = task_service.NewTask(0)?;
            task.Principal()?.SetRunLevel(TASK_RUNLEVEL_HIGHEST)?;

            let settings = task.Settings()?;
            settings.SetPriority(2)?;
            settings.SetHidden(VARIANT_TRUE)?;
            settings.SetAllowDemandStart(VARIANT_TRUE)?;
            settings.SetDisallowStartIfOnBatteries(VARIANT_FALSE)?;
            settings.SetStopIfGoingOnBatteries(VARIANT_FALSE)?;

            let triggers = task.Triggers()?;
            if run_on_logon {
                triggers.Create(TASK_TRIGGER_LOGON)?;
            }

            let actions = task.Actions()?;
            let exec_action: IExecAction2 = actions.Create(TASK_ACTION_EXEC)?.cast()?;
            exec_action.SetPath(&service_path.to_string_lossy().to_string().into())?;
            exec_action.SetArguments(&"--startup".into())?;

            let mut task_xml = BSTR::new();
            task.XmlText(&mut task_xml)?;
            Self::register_task(
                &root_folder,
                &format!("{GROUP_FOLDER}\\{SERVICE_TASK_NAME}"),
                &task_xml,
            )?;
            Ok(())
        })
    }

    pub fn set_run_on_logon(enabled: bool) -> Result<()> {
        Com::run_with_context(|| unsafe {
            let task_service = Self::get_task_service()?;
            let seelen_folder = task_service.GetFolder(&GROUP_FOLDER.into())?;
            let task = seelen_folder.GetTask(&SERVICE_TASK_NAME.into())?;
            let task = task.Definition()?;
            let triggers = task.Triggers()?;
            triggers.Clear()?;
            if enabled {
                triggers.Create(TASK_TRIGGER_LOGON)?;
            }
            let mut task_xml = BSTR::new();
            task.XmlText(&mut task_xml)?;
            Self::register_task(&seelen_folder, SERVICE_TASK_NAME, &task_xml)?;
            Ok(())
        })
    }

    pub fn remove_service_task() -> Result<()> {
        Com::run_with_context(|| unsafe {
            let task_service: ITaskService = Com::create_instance(&TaskScheduler)?;
            task_service.Connect(
                &Default::default(),
                &Default::default(),
                &Default::default(),
                &Default::default(),
            )?;
            if let Ok(seelen_folder) = task_service.GetFolder(&GROUP_FOLDER.into()) {
                let _ = seelen_folder.DeleteTask(&SERVICE_TASK_NAME.into(), 0);
            }
            Ok(())
        })
    }
}
