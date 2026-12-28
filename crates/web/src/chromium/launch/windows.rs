//! Chromium accepts two inherited pipe handles on Windows. The standard
//! library's Command does not expose a handle list on stable Rust.
use super::{Path, PipeReader, PipeWriter, args, io};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROCESS_INFORMATION, STARTUPINFOEXW, TerminateProcess,
    UpdateProcThreadAttribute, WaitForSingleObject,
};

pub(in crate::chromium) struct Process(OwnedHandle);

impl Process {
    pub fn ended(&mut self) -> bool {
        // SAFETY: this is our live process handle. A zero timeout only polls.
        unsafe { WaitForSingleObject(self.0.as_raw_handle(), 0) == WAIT_OBJECT_0 }
    }

    pub fn stop(&mut self) {
        if self.ended() {
            return;
        }
        // SAFETY: CreateProcessW returned this process handle to this owner.
        unsafe {
            TerminateProcess(self.0.as_raw_handle(), 1);
            WaitForSingleObject(self.0.as_raw_handle(), 2000);
        }
    }
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// Only paths and switches assembled here enter the command line.
fn command(bin: &Path, profile: &Path, pipes: [u32; 2]) -> io::Result<Vec<u16>> {
    let extra = format!("--remote-debugging-io-pipes={},{}", pipes[0], pipes[1]);
    let words = std::iter::once(bin.as_os_str().to_owned())
        .chain(args(profile))
        .chain([extra.into()]);
    let mut line = Vec::new();
    for word in words {
        if word.encode_wide().any(|c| matches!(c, 0 | 34)) {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        if !line.is_empty() {
            line.push(32);
        }
        line.push(34);
        line.extend(word.encode_wide());
        line.push(34);
    }
    line.push(0);
    Ok(line)
}

fn environment(profile: &Path) -> Vec<u16> {
    let mut env = Vec::new();
    for name in [
        "APPDATA",
        "LOCALAPPDATA",
        "PATH",
        "SystemRoot",
        "TEMP",
        "TMP",
        "USERPROFILE",
        "WINDIR",
    ] {
        let value = match name {
            "PATH" | "SystemRoot" | "WINDIR" => std::env::var_os(name),
            _ => Some(profile.as_os_str().to_owned()),
        };
        if let Some(value) = value {
            env.extend(name.encode_utf16());
            env.push(u16::from(b'='));
            env.extend(wide(&value));
        }
    }
    env.push(0);
    env
}

pub(in crate::chromium) fn spawn(
    bin: &Path,
    profile: &Path,
) -> io::Result<(Process, PipeReader, PipeWriter)> {
    let (read, send) = io::pipe()?;
    let (hear, write) = io::pipe()?;
    let handles = [read.as_raw_handle(), write.as_raw_handle()];
    let mut line = command(bin, profile, handles.map(|h| h as usize as u32))?;
    let (app, dir) = (wide(bin.as_os_str()), wide(profile.as_os_str()));
    let env = environment(profile);
    let mut process = PROCESS_INFORMATION::default();
    let mut bytes = 0;
    // SAFETY: the documented first call only returns the size for one entry.
    unsafe {
        InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut bytes);
    }
    if bytes == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut buffer = vec![0usize; bytes.div_ceil(size_of::<usize>())];
    let attributes: LPPROC_THREAD_ATTRIBUTE_LIST = buffer.as_mut_ptr().cast();
    // SAFETY: the aligned buffer outlives the list, both pipe handles remain
    // owned until launch completes, and STARTUPINFOEXW points at that list.
    unsafe {
        if InitializeProcThreadAttributeList(attributes, 1, 0, &mut bytes) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut info = STARTUPINFOEXW::default();
        info.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        info.lpAttributeList = attributes;
        let ok = handles
            .iter()
            .all(|&h| SetHandleInformation(h, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) != 0)
            && UpdateProcThreadAttribute(
                attributes,
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                handles.as_ptr().cast(),
                size_of_val(&handles),
                null_mut(),
                null(),
            ) != 0
            && CreateProcessW(
                app.as_ptr(),
                line.as_mut_ptr(),
                null(),
                null(),
                1,
                CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
                env.as_ptr().cast(),
                dir.as_ptr(),
                &info.StartupInfo,
                &mut process,
            ) != 0;
        let error = (!ok).then(io::Error::last_os_error);
        DeleteProcThreadAttributeList(attributes);
        if let Some(error) = error {
            return Err(error);
        }
        drop(OwnedHandle::from_raw_handle(process.hThread));
        Ok((
            Process(OwnedHandle::from_raw_handle(process.hProcess)),
            hear,
            send,
        ))
    }
}
