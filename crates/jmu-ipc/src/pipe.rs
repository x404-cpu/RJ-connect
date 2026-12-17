//! One length-prefixed JSON request per local connection. The owner is fixed
//! when the service is registered, not chosen by the first connecting client.
use super::{Command, Reply};
use serde::{de::DeserializeOwned, Serialize};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    mem::{size_of, zeroed},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, *},
    Storage::FileSystem::*,
    System::{Pipes::*, Services::*, Threading::*},
};
use zeroize::Zeroizing;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn process_sid(process: HANDLE) -> io::Result<String> {
    unsafe {
        let mut token = null_mut();
        check(OpenProcessToken(process, TOKEN_QUERY, &mut token))?;
        let mut buf = [0usize; 128];
        let mut len = 0;
        let result = check(GetTokenInformation(
            token,
            TokenUser,
            buf.as_mut_ptr().cast(),
            size_of::<[usize; 128]>() as u32,
            &mut len,
        ));
        CloseHandle(token);
        result?;
        let sid = (*(buf.as_ptr().cast::<TOKEN_USER>())).User.Sid;
        let mut value = null_mut();
        check(ConvertSidToStringSidW(sid, &mut value))?;
        let mut n = 0;
        while *value.add(n) != 0 {
            n += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(value, n));
        LocalFree(value.cast());
        Ok(s)
    }
}

pub fn current_sid() -> io::Result<String> {
    process_sid(unsafe { GetCurrentProcess() })
}

pub fn valid_sid(s: &str) -> bool {
    s.starts_with("S-1-")
        && s.len() < 185
        && s[4..]
            .split('-')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

pub const SERVICE: &str = "JmuDaemon";

/// None = service not installed, Some(0) = installed but stopped.
pub fn service_pid() -> io::Result<Option<u32>> {
    unsafe {
        let scm = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if scm.is_null() {
            return Err(io::Error::last_os_error());
        }
        let service = OpenServiceW(scm, wide(SERVICE).as_ptr(), SERVICE_QUERY_STATUS);
        let err = io::Error::last_os_error();
        CloseServiceHandle(scm);
        if service.is_null() {
            return if err.raw_os_error() == Some(ERROR_SERVICE_DOES_NOT_EXIST as i32) {
                Ok(None)
            } else {
                Err(err)
            };
        }
        let mut status: SERVICE_STATUS_PROCESS = zeroed();
        let mut n = 0;
        let result = check(QueryServiceStatusEx(
            service,
            SC_STATUS_PROCESS_INFO,
            (&mut status as *mut SERVICE_STATUS_PROCESS).cast(),
            size_of::<SERVICE_STATUS_PROCESS>() as _,
            &mut n,
        ));
        CloseServiceHandle(service);
        result?;
        Ok(Some(status.dwProcessId))
    }
}

fn name(service: bool, owner: &str) -> String {
    let scope = if service { "service" } else { owner };
    format!(r"\\.\pipe\RuijieConnect.v1.{scope}")
}

fn verify(file: &File, service: bool, owner: &str) -> io::Result<()> {
    unsafe {
        let mut pid = 0;
        check(GetNamedPipeServerProcessId(file.as_raw_handle(), &mut pid))?;
        let trusted = if service {
            pid != 0 && service_pid()? == Some(pid)
        } else {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut buf = vec![0u16; 32768];
            let mut n = buf.len() as u32;
            let found = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut n);
            let sid = process_sid(process);
            CloseHandle(process);
            let expected = std::env::current_exe()?.with_file_name("jmu-daemon.exe");
            found != 0
                && sid? == owner
                && String::from_utf16_lossy(&buf[..n as usize])
                    .eq_ignore_ascii_case(&expected.to_string_lossy())
        };
        if trusted {
            Ok(())
        } else {
            Err(io::ErrorKind::PermissionDenied.into())
        }
    }
}

fn read<T: DeserializeOwned>(reader: &mut impl Read, limit: usize) -> io::Result<T> {
    let mut size = [0u8; 4];
    reader.read_exact(&mut size)?;
    let size = u32::from_le_bytes(size) as usize;
    if size == 0 || size > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut buf = Zeroizing::new(vec![0u8; size]);
    reader.read_exact(&mut buf)?;
    serde_json::from_slice(&buf).map_err(|_| io::ErrorKind::InvalidData.into())
}

fn write(writer: &mut impl Write, value: &impl Serialize) -> io::Result<()> {
    let bytes = Zeroizing::new(serde_json::to_vec(value)?);
    writer.write_all(&(bytes.len() as u32).to_le_bytes())?;
    writer.write_all(&bytes)
}

pub fn request(service: bool, cmd: &Command) -> io::Result<Reply> {
    let owner = current_sid()?;
    let path = name(service, &owner);
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .security_qos_flags(SECURITY_IDENTIFICATION | SECURITY_SQOS_PRESENT)
        .open(path)?;
    verify(&file, service, &owner)?;
    write(&mut file, cmd)?;
    read(&mut file, 2 << 20)
}

pub struct Server(File);
impl Server {
    pub fn bind(service: bool, owner: &str) -> io::Result<Self> {
        if !valid_sid(owner) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let acl = wide(&format!("D:P(A;;GA;;;SY)(A;;GA;;;{owner})"));
        unsafe {
            let mut sd = null_mut();
            check(ConvertStringSecurityDescriptorToSecurityDescriptorW(
                acl.as_ptr(),
                1,
                &mut sd,
                null_mut(),
            ))?;
            let sa = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as _,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            };
            let raw = CreateNamedPipeW(
                wide(&name(service, owner)).as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_REJECT_REMOTE_CLIENTS,
                1,
                65536,
                16384,
                1000,
                &sa,
            );
            let err = io::Error::last_os_error();
            LocalFree(sd);
            if raw == INVALID_HANDLE_VALUE {
                return Err(err);
            }
            Ok(Self(File::from_raw_handle(raw)))
        }
    }

    pub fn serve(mut self, mut handle: impl FnMut(Command) -> Option<Reply>) {
        let pipe = self.0.as_raw_handle();
        loop {
            unsafe {
                if ConnectNamedPipe(pipe, null_mut()) == 0 && GetLastError() != ERROR_PIPE_CONNECTED
                {
                    DisconnectNamedPipe(pipe);
                    continue;
                }
            }
            if let Ok(cmd) = read(&mut self.0, 16384) {
                let Some(reply) = handle(cmd) else {
                    break;
                };
                if write(&mut self.0, &reply).is_ok() {
                    unsafe {
                        FlushFileBuffers(pipe);
                    }
                }
            }
            unsafe {
                DisconnectNamedPipe(pipe);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limit_before_allocation() {
        assert!(read::<Command>(&mut &u32::MAX.to_le_bytes()[..], 16384).is_err());
        assert!(!valid_sid("S-1-5-123)(A;;GA;;;WD"));
        assert!(valid_sid(&current_sid().unwrap()));
    }
    #[test]
    fn status_never_transmits_password() {
        let mut frame = Vec::new();
        write(
            &mut frame,
            &Reply {
                state: Default::default(),
                error: None,
                report: None,
            },
        )
        .unwrap();
        let reply = read::<Reply>(&mut frame.as_slice(), 2 << 20).unwrap();
        assert!(!reply.state.has_password);
        assert!(!String::from_utf8_lossy(&frame).contains("\"password\""));
    }
}
