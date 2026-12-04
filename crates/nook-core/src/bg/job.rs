//! Kill-on-close process tree. On Windows the child goes into a job object with
//! `KILL_ON_JOB_CLOSE`, so when `nook run` exits or is killed (Claude's TaskStop) the whole
//! tree dies. Elsewhere the child gets its own process group instead.

use std::process::{Child, Command};

/// Owns the job object; dropping it (or the process dying) kills everything inside.
pub struct Job {
    #[cfg(windows)]
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
unsafe impl Send for Job {}

impl Job {
    /// Create the job (None if the OS refuses; the caller then runs without it).
    #[cfg(windows)]
    pub fn new() -> Option<Job> {
        use windows_sys::Win32::System::JobObjects::*;
        // SAFETY: plain Win32 calls with a zeroed, correctly sized info struct.
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const std::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                windows_sys::Win32::Foundation::CloseHandle(handle);
                return None;
            }
            Some(Job { handle })
        }
    }

    #[cfg(not(windows))]
    pub fn new() -> Option<Job> {
        Some(Job {})
    }

    /// Put the spawned child (and so everything it starts later) into the job.
    #[cfg(windows)]
    pub fn assign(&self, child: &Child) -> bool {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: both handles are valid for the duration of the call.
        unsafe {
            windows_sys::Win32::System::JobObjects::AssignProcessToJobObject(self.handle, child.as_raw_handle() as _) != 0
        }
    }

    #[cfg(not(windows))]
    pub fn assign(&self, _child: &Child) -> bool {
        true
    }
}

#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: the handle came from CreateJobObjectW and is closed once.
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

/// Set up the command so the child leads its own process group (Unix); a no-op on Windows.
pub fn prepare(cmd: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = cmd;
}
