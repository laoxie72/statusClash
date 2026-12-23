use std::{
    io,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, FILETIME},
        System::Registry::*,
    },
    core::w,
};

pub fn state() -> io::Result<(bool, u64)> {
    let mut key = null_mut();
    let mut enabled = 0u32;
    let mut stamp = FILETIME::default();
    // SAFETY: all buffers are sized for their registry types. The key is closed after both reads.
    unsafe {
        let result = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings"),
            0,
            KEY_QUERY_VALUE,
            &mut key,
        );
        if result != 0 {
            return Err(io::Error::from_raw_os_error(result as i32));
        }
        let value = RegGetValueW(
            key,
            null(),
            w!("ProxyEnable"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut enabled).cast(),
            &mut 4,
        );
        let info = RegQueryInfoKeyW(
            key,
            null_mut(),
            null_mut(),
            null(),
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            &mut stamp,
        );
        RegCloseKey(key);
        if value != 0 && value != ERROR_FILE_NOT_FOUND {
            return Err(io::Error::from_raw_os_error(value as i32));
        }
        if info != 0 {
            return Err(io::Error::from_raw_os_error(info as i32));
        }
        Ok((
            value == 0 && enabled != 0,
            (stamp.dwHighDateTime as u64) << 32 | stamp.dwLowDateTime as u64,
        ))
    }
}
fn local_server(value: &str, port: u16) -> bool {
    let address = if value.contains('=') {
        value
            .split(';')
            .filter_map(|item| item.trim().split_once('='))
            .find(|(k, _)| k.eq_ignore_ascii_case("https"))
            .map(|(_, v)| v)
            .unwrap_or("")
    } else {
        value
    };
    let Some((host, p)) = address.trim().rsplit_once(':') else {
        return false;
    };
    (host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost")) && p.parse::<u16>() == Ok(port)
}
pub fn matches(port: u16) -> bool {
    let mut buf = [0u16; 1024];
    let mut bytes = size_of_val(&buf) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings"),
            w!("ProxyServer"),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    result == 0
        && local_server(
            String::from_utf16_lossy(&buf[..bytes as usize / 2]).trim_end_matches('\0'),
            port,
        )
}
#[cfg(test)]
#[test]
fn proxy_match() {
    assert!(local_server("127.0.0.1:7897", 7897));
    assert!(local_server(
        "http=localhost:8888;https=localhost:7897",
        7897
    ));
    assert!(!local_server("127.0.0.1:8888", 7897));
    assert!(!local_server("remote:7897", 7897));
}
