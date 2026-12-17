#![windows_subsystem = "windows"]
mod policy;
mod runtime;
mod session;
mod storage;
use jmu_ipc::pipe::{self, SERVICE};
use std::{env, ffi::OsString, io, sync::mpsc, thread, time::Duration};
use windows_service::{
    define_windows_service,
    service::*,
    service_control_handler::{self, ServiceControlHandlerResult},
    service_dispatcher,
    service_manager::{ServiceManager, ServiceManagerAccess},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
define_windows_service!(service_entry, service_main);

fn service_main(_: Vec<OsString>) {
    let (tx, rx) = mpsc::channel();
    let Ok(handle) = service_control_handler::register(SERVICE, move |c| match c {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            let _ = tx.send(());
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    }) else {
        return;
    };
    let status = |state, exit| ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted: if state == ServiceState::Running {
            ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
        } else {
            ServiceControlAccept::empty()
        },
        exit_code: ServiceExitCode::Win32(exit),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    };
    let _ = handle.set_service_status(status(ServiceState::Running, 0));
    let result = runtime::run(true, env::args().nth(2).unwrap_or_default(), rx);
    let _ = handle.set_service_status(status(
        ServiceState::Stopped,
        if result.is_ok() { 0 } else { 1 },
    ));
}

fn remove() -> Result<()> {
    if pipe::service_pid()?.is_none() {
        return Ok(());
    }
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)?;
    let service = manager.open_service(
        SERVICE,
        ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE,
    )?;
    if service.query_status()?.current_state != ServiceState::Stopped {
        service.stop()?;
        for _ in 0..100 {
            if service.query_status()?.current_state == ServiceState::Stopped {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
    service.delete()?;
    Ok(())
}

fn install(owner: String) -> Result<()> {
    if !pipe::valid_sid(&owner) {
        return Err(io::Error::from(io::ErrorKind::InvalidInput).into());
    }
    let exe = env::current_exe()?;
    let program_files = std::path::PathBuf::from(
        env::var_os("ProgramFiles").ok_or(io::Error::from(io::ErrorKind::NotFound))?,
    );
    if !exe
        .canonicalize()?
        .starts_with(program_files.canonicalize()?)
    {
        return Err("服务必须安装在 Program Files 中".into());
    }
    storage::secure_service_directory()?;
    let manager = ServiceManager::local_computer(
        None::<&str>,
        ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
    )?;
    let service = manager.create_service(
        &ServiceInfo {
            name: SERVICE.into(),
            display_name: "Ruijie Connect Service".into(),
            service_type: ServiceType::OWN_PROCESS,
            start_type: ServiceStartType::AutoStart,
            error_control: ServiceErrorControl::Normal,
            executable_path: exe,
            launch_arguments: vec!["--service".into(), owner.into()],
            dependencies: vec![],
            account_name: None,
            account_password: None,
        },
        ServiceAccess::START | ServiceAccess::CHANGE_CONFIG | ServiceAccess::DELETE,
    )?;
    service.set_description("负责校园网有线认证、心跳与断线重连。")?;
    if let Err(e) = service.start::<&str>(&[]) {
        service.delete()?;
        return Err(e.into());
    }
    Ok(())
}

fn main() -> Result<()> {
    match env::args().nth(1).as_deref() {
        Some("--service") => service_dispatcher::start(SERVICE, service_entry)?,
        Some("--enable-service") => install(env::args().nth(2).unwrap_or_default())?,
        Some("--disable-service") => remove()?,
        Some("--user") if pipe::service_pid()?.is_none() => {
            let (_tx, rx) = mpsc::channel();
            runtime::run(false, pipe::current_sid()?, rx)?;
        }
        _ => return Err("请通过 Ruijie Connect 启动".into()),
    }
    Ok(())
}
