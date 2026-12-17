use jmu_ipc::Settings;
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::LocalFree, Security::Cryptography::*, Storage::FileSystem::*,
};
use zeroize::{Zeroize, Zeroizing};

pub fn root(service: bool) -> io::Result<PathBuf> {
    let key = if service {
        "ProgramData"
    } else {
        "LOCALAPPDATA"
    };
    let base = std::env::var_os(key).ok_or(io::ErrorKind::NotFound)?;
    let dir = PathBuf::from(base).join("Ruijie Connect");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[derive(Default, Serialize, Deserialize)]
pub struct Profile {
    pub settings: Settings,
    pub password: String,
}

impl Drop for Profile {
    fn drop(&mut self) {
        self.password.zeroize();
    }
}

// DPAPI binds to the running identity (the interactive user or LocalSystem).
// Machine-wide decryption is intentionally never enabled.
fn crypt(input: &[u8], encrypt: bool) -> io::Result<Zeroizing<Vec<u8>>> {
    let src = CRYPT_INTEGER_BLOB {
        cbData: input
            .len()
            .try_into()
            .map_err(|_| io::ErrorKind::InvalidInput)?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut dst = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &src,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut dst,
            )
        } else {
            CryptUnprotectData(
                &src,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut dst,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let buf = std::slice::from_raw_parts_mut(dst.pbData, dst.cbData as usize);
        let bytes = Zeroizing::new(buf.to_vec());
        buf.zeroize();
        LocalFree(dst.pbData.cast());
        Ok(bytes)
    }
}

impl Profile {
    pub fn load(dir: &Path) -> io::Result<Self> {
        let data = match fs::read(dir.join("profile.dat")) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            result => result?,
        };
        let decoded = crypt(&data, false)?;
        serde_json::from_slice(&decoded).map_err(|_| io::ErrorKind::InvalidData.into())
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let data = if self.settings.remember {
            serde_json::to_vec(self)?
        } else {
            serde_json::to_vec(&Self {
                settings: self.settings.clone(),
                password: String::new(),
            })?
        };
        let encrypted = crypt(&Zeroizing::new(data), true)?;
        let path = dir.join("profile.dat");
        let tmp = dir.join("profile.tmp");
        let mut f = fs::File::create(&tmp)?;
        io::Write::write_all(&mut f, &encrypted)?;
        f.sync_all()?;
        drop(f);
        let wide = |p: &Path| {
            p.as_os_str()
                .encode_wide()
                .chain(Some(0))
                .collect::<Vec<_>>()
        };
        let ok = unsafe {
            MoveFileExW(
                wide(&tmp).as_ptr(),
                wide(&path).as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_round_trip_and_forget() {
        let dir = std::env::temp_dir().join(format!("jmu-storage-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut p = Profile::default();
        p.password = "temporary-unit-test-secret".into();
        p.settings.account = "sample".into();
        p.save(&dir).unwrap();
        let bytes = fs::read(dir.join("profile.dat")).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains(&p.password));
        assert_eq!(Profile::load(&dir).unwrap().password, p.password);
        p.settings.remember = false;
        p.save(&dir).unwrap();
        assert!(Profile::load(&dir).unwrap().password.is_empty());
        fs::remove_file(dir.join("profile.dat")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

pub fn secure_service_directory() -> io::Result<()> {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::{
        Foundation::ERROR_ALREADY_EXISTS,
        Security::{Authorization::*, *},
    };
    let dir = PathBuf::from(std::env::var_os("ProgramData").ok_or(io::ErrorKind::NotFound)?)
        .join("Ruijie Connect");
    let name = dir
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    unsafe {
        let mut sd = null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            windows_sys::core::w!("O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)"),
            1,
            &mut sd,
            null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as _,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        };
        let created = CreateDirectoryW(name.as_ptr(), &sa);
        let error = io::Error::last_os_error();
        LocalFree(sd);
        if created != 0 {
            return Ok(());
        }
        if error.raw_os_error() != Some(ERROR_ALREADY_EXISTS as i32) {
            return Err(error);
        }
        if fs::symlink_metadata(&dir)?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut owner = null_mut();
        let mut previous = null_mut();
        let rc = GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut previous,
        );
        if rc != 0 {
            return Err(io::Error::from_raw_os_error(rc as _));
        }
        let trusted = IsWellKnownSid(owner, WinBuiltinAdministratorsSid) != 0
            || IsWellKnownSid(owner, WinLocalSystemSid) != 0;
        LocalFree(previous);
        if !trusted {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }
}
