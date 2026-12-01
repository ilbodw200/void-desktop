use std::{
    io,
    os::windows::{ffi::OsStrExt, io::{AsRawHandle, FromRawHandle, OwnedHandle}},
    path::Path,
    ptr::null,
};
use tokio::process::Child;
use windows_sys::Win32::{
    Foundation::{HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0},
    System::{
        Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
        JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE},
        Threading::{OpenProcess, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE},
    },
};

pub fn create_job() -> io::Result<OwnedHandle> {
    let raw = unsafe { CreateJobObjectW(null(), null()) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    let job = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let result = unsafe {
        SetInformationJobObject(raw, JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of_val(&limits) as u32)
    };
    if result == 0 { Err(io::Error::last_os_error()) } else { Ok(job) }
}

pub fn attach(job: &OwnedHandle, child: &Child) -> io::Result<()> {
    let process = child.raw_handle().ok_or_else(|| io::Error::other("winws is no longer running"))?;
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), process) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn clear_orphans(executable: &Path) -> Result<(), String> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(format!("Could not check running winws processes: {}", io::Error::last_os_error()));
    }
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut active = std::collections::HashSet::new();
    let mut candidates = Vec::new();
    let mut present = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) };
    while present != 0 {
        active.insert(entry.th32ProcessID);
        let name = String::from_utf16_lossy(&entry.szExeFile)
            .trim_end_matches(char::from(0)).to_owned();
        if name.eq_ignore_ascii_case("winws.exe") {
            candidates.push((entry.th32ProcessID, entry.th32ParentProcessID));
        }
        present = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
    let expected: Vec<_> = executable.as_os_str().encode_wide().collect();
    for (pid, parent) in candidates {
        if active.contains(&parent) { continue; }
        let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid) };
        if raw.is_null() { continue; }
        let process = unsafe { OwnedHandle::from_raw_handle(raw) };
        if !matches_image(process.as_raw_handle(), &expected) { continue; }
        // Only reclaim a worker from VOID's protected runtime whose parent has exited.
        let _ = unsafe { TerminateProcess(process.as_raw_handle(), 0) };
        if unsafe { WaitForSingleObject(process.as_raw_handle(), 2500) } != WAIT_OBJECT_0 {
            return Err("A previous VOID winws worker could not be stopped. Restart Windows and retry.".into());
        }
    }
    Ok(())
}

fn matches_image(process: HANDLE, expected: &[u16]) -> bool {
    let mut image = vec![0_u16; 32768];
    let mut length = image.len() as u32;
    if unsafe { QueryFullProcessImageNameW(process, 0, image.as_mut_ptr(), &mut length) } == 0 {
        return false;
    }
    image.truncate(length as usize);
    String::from_utf16_lossy(&image).eq_ignore_ascii_case(&String::from_utf16_lossy(expected))
}
