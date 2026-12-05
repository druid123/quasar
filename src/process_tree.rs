#[cfg(not(windows))]
use anyhow::bail;
use anyhow::{Context, Result};
#[cfg(windows)]
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

pub struct ProcessTree {
    #[cfg(windows)]
    _handle: OwnedHandle,
}
impl ProcessTree {
    #[cfg(windows)]
    pub fn add_pid(&self, pid: u32) -> Result<()> {
        use windows_sys::Win32::{
            Foundation::CloseHandle,
            System::{
                JobObjects::AssignProcessToJobObject,
                Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE},
            },
        };
        unsafe {
            let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            if process.is_null() {
                return Err(std::io::Error::last_os_error())
                    .context(crate::i18n::text("msg.17b202fd61b31f8d"));
            }
            let assigned = AssignProcessToJobObject(self._handle.as_raw_handle() as _, process);
            let error = if assigned == 0 {
                Some(std::io::Error::last_os_error())
            } else {
                None
            };
            CloseHandle(process);
            if let Some(error) = error {
                return Err(error).context(crate::i18n::text("msg.32ba70bdb0c5b43b"));
            }
            Ok(())
        }
    }
    #[cfg(windows)]
    pub fn attach_pid(pid: u32) -> Result<Self> {
        use windows_sys::Win32::{
            Foundation::CloseHandle,
            System::{
                JobObjects::*,
                Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE},
            },
        };
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                return Err(std::io::Error::last_os_error())
                    .context(crate::i18n::text("msg.70193f191591f93c"));
            }
            let handle = OwnedHandle::from_raw_handle(handle as _);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                handle.as_raw_handle() as _,
                JobObjectExtendedLimitInformation,
                &limits as *const _ as *const _,
                std::mem::size_of_val(&limits) as u32,
            ) == 0
            {
                return Err(std::io::Error::last_os_error())
                    .context(crate::i18n::text("msg.7b7b0721631da5ec"));
            }
            let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            if process.is_null() {
                return Err(std::io::Error::last_os_error())
                    .context(crate::i18n::text("msg.822de327b7e222d1"));
            }
            let assigned = AssignProcessToJobObject(handle.as_raw_handle() as _, process);
            let error = if assigned == 0 {
                Some(std::io::Error::last_os_error())
            } else {
                None
            };
            CloseHandle(process);
            if let Some(error) = error {
                return Err(error).context(crate::i18n::text("msg.40e57a4cc3ee35cc"));
            }
            Ok(Self { _handle: handle })
        }
    }
    #[cfg(windows)]
    pub(crate) fn confirm_empty(&self) -> Result<()> {
        use windows_sys::Win32::System::JobObjects::{
            JobObjectBasicAccountingInformation, QueryInformationJobObject,
            JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
        };
        let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe {
            QueryInformationJobObject(
                self._handle.as_raw_handle() as _,
                JobObjectBasicAccountingInformation,
                &mut info as *mut _ as _,
                std::mem::size_of_val(&info) as u32,
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error()).context("Browser job accounting failed");
        }
        anyhow::ensure!(
            info.ActiveProcesses == 0,
            crate::browser::runtime::internal_failure(
                "Browser job is not empty before cache cleanup",
                "msg.49451d9476b706a7"
            )
        );
        Ok(())
    }
    #[cfg(windows)]
    pub(crate) fn terminate_and_wait(&self, timeout: std::time::Duration) -> Result<()> {
        use windows_sys::Win32::System::JobObjects::{
            JobObjectBasicAccountingInformation, QueryInformationJobObject, TerminateJobObject,
            JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
        };
        unsafe {
            if TerminateJobObject(self._handle.as_raw_handle() as _, 1) == 0 {
                return Err(std::io::Error::last_os_error())
                    .context("Browser job termination failed");
            }
            let deadline = std::time::Instant::now() + timeout;
            loop {
                let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = std::mem::zeroed();
                if QueryInformationJobObject(
                    self._handle.as_raw_handle() as _,
                    JobObjectBasicAccountingInformation,
                    &mut info as *mut _ as _,
                    std::mem::size_of_val(&info) as u32,
                    std::ptr::null_mut(),
                ) == 0
                {
                    return Err(std::io::Error::last_os_error())
                        .context("Browser job accounting failed");
                }
                if info.ActiveProcesses == 0 {
                    return Ok(());
                }
                anyhow::ensure!(
                    std::time::Instant::now() < deadline,
                    crate::browser::runtime::internal_failure(
                        "Browser job did not become empty before cleanup deadline",
                        "msg.6bc850df1d4b3c06"
                    )
                );
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    }
    
    #[cfg(not(windows))]
    pub fn attach_pid(_pid: u32) -> Result<Self> {
        bail!(crate::i18n::text("msg.f45652c6ead61a23"));
    }
}

pub fn run_stdio_child(command: std::process::Command) -> Result<()> {
    run_piped_child(command, std::io::stdin(), std::io::stdout())
}
fn run_piped_child(
    mut command: std::process::Command,
    input: impl std::io::Read + Send + 'static,
    output: impl std::io::Write + Send + 'static,
) -> Result<()> {
    use std::{
        io::{Read, Write},
        process::Stdio,
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
        time::Duration,
    };
    struct ChildGuard(std::process::Child);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut child = ChildGuard(
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .context(crate::i18n::text("msg.9e07ff26a6c86714"))?,
    );
    let mut child_input = child
        .0
        .stdin
        .take()
        .context(crate::i18n::text("msg.0b1e990843769df5"))?;
    let mut child_output = child
        .0
        .stdout
        .take()
        .context(crate::i18n::text("msg.d35379562b9d6132"))?;
    let downstream_broken = Arc::new(AtomicBool::new(false));
    std::thread::Builder::new()
        .name("proxy-child-input".into())
        .spawn(move || {
            let mut input = input;
            let _ = std::io::copy(&mut input, &mut child_input);
            drop(child_input);
        })
        .context(crate::i18n::text("msg.ae58a5fcab6b3974"))?;
    let output_broken = downstream_broken.clone();
    let output_thread = std::thread::Builder::new()
        .name("proxy-child-output".into())
        .spawn(move || {
            let mut output = output;
            let mut bytes = [0u8; 32768];
            while let Ok(count) = child_output.read(&mut bytes) {
                if count == 0 {
                    break;
                }
                if output
                    .write_all(&bytes[..count])
                    .and_then(|_| output.flush())
                    .is_err()
                {
                    output_broken.store(true, Ordering::Release);
                    break;
                }
            }
        })
        .context(crate::i18n::text("msg.04cf9967bff88a15"))?;
    loop {
        if let Some(status) = child
            .0
            .try_wait()
            .context(crate::i18n::text("msg.fe8900af98d417bf"))?
        {
            let _ = output_thread.join();
            anyhow::ensure!(
                status.success(),
                crate::tr_format!("msg.766f119974207bb1", status = status)
            );
            return Ok(());
        }
        if downstream_broken.load(Ordering::Acquire) {
            let _ = child.0.kill();
            let _ = child.0.wait();
            let _ = output_thread.join();
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}


