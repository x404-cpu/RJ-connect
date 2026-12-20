use crate::{Command, Reply};
use std::{
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr, UnixListener, UnixStream},
    },
    time::Duration,
};
use zeroize::Zeroizing;

fn address() -> io::Result<SocketAddr> {
    SocketAddr::from_abstract_name(format!("rj-connect-v1-{}", unsafe { libc::geteuid() }))
}
// Abstract sockets have no file permissions. Authenticate both endpoints
// before sending credentials or accepting a command.
fn verify(s: &UnixStream) -> io::Result<()> {
    let mut peer = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = std::mem::size_of_val(&peer) as libc::socklen_t;
    // SAFETY: peer and len are writable for the duration of getsockopt.
    if unsafe {
        libc::getsockopt(
            s.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut peer).cast(),
            &mut len,
        )
    } != 0
        || peer.uid != unsafe { libc::geteuid() }
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.set_write_timeout(Some(Duration::from_secs(5)))
}
fn read<T: serde::de::DeserializeOwned>(mut s: &UnixStream, max: usize) -> io::Result<T> {
    let mut n = [0; 4];
    s.read_exact(&mut n)?;
    let len = u32::from_be_bytes(n) as usize;
    if len > max {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut b = Zeroizing::new(vec![0; len]);
    s.read_exact(&mut b)?;
    Ok(serde_json::from_slice(&b)?)
}
fn write(mut s: &UnixStream, value: &impl serde::Serialize) -> io::Result<()> {
    let b = Zeroizing::new(serde_json::to_vec(value)?);
    s.write_all(&(b.len() as u32).to_be_bytes())?;
    s.write_all(&b)
}
pub fn service_pid() -> io::Result<Option<u32>> {
    Ok(None)
}
pub fn request(_: bool, cmd: &Command) -> io::Result<Reply> {
    let s = UnixStream::connect_addr(&address()?)?;
    verify(&s)?;
    write(&s, cmd)?;
    read(&s, 2 * 1024 * 1024)
}
pub struct Server(UnixListener);
impl Server {
    pub fn bind(_: bool, _: &str) -> io::Result<Self> {
        Ok(Self(UnixListener::bind_addr(&address()?)?))
    }
    pub fn serve(self, mut handle: impl FnMut(Command) -> Option<Reply>) {
        for s in self.0.incoming().flatten() {
            if verify(&s).is_err() {
                continue;
            }
            if let Ok(cmd) = read(&s, 16384) {
                if let Some(reply) = handle(cmd) {
                    let _ = write(&s, &reply);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_round_trip_and_size_limit() {
        let (client, server) = UnixStream::pair().unwrap();
        verify(&server).unwrap();
        verify(&client).unwrap();
        write(&client, &Command::Status).unwrap();
        assert!(matches!(
            read::<Command>(&server, 1024).unwrap(),
            Command::Status
        ));
        (&client).write_all(&u32::MAX.to_be_bytes()).unwrap();
        assert!(
            matches!(read::<Command>(&server,1024),Err(e) if e.kind()==io::ErrorKind::InvalidData)
        );
    }
}
