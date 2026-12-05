
use anyhow::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Key(u16, bool),
    Pointer(u16, u16, u8),
    ScreenPointer(i32, i32, u8),
    Overflow,
}

#[cfg(windows)]
mod imp {
    use super::Event;
    use anyhow::{bail, Context, Result};
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
    use std::sync::mpsc::{self, Receiver, SyncSender};
    use std::sync::Mutex;
    use std::thread::{self, JoinHandle};
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW,
        GetWindowThreadProcessId, PostThreadMessageW, SetWindowsHookExW, TranslateMessage,
        UnhookWindowsHookEx, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL,
    };

    static SENDER: Mutex<Option<SyncSender<Event>>> = Mutex::new(None);
    static OVERFLOW: AtomicBool = AtomicBool::new(false);
    static DESKTOP: AtomicBool = AtomicBool::new(false);
    static INCLUDE_INJECTED: AtomicBool = AtomicBool::new(false);
    static OWNER: AtomicU32 = AtomicU32::new(0);
    static BUTTONS: AtomicU8 = AtomicU8::new(0);
    static LAST_MOVE: Mutex<Option<Instant>> = Mutex::new(None);

    const WM_KEYDOWN: u32 = 0x0100;
    const WM_KEYUP: u32 = 0x0101;
    const WM_SYSKEYDOWN: u32 = 0x0104;
    const WM_SYSKEYUP: u32 = 0x0105;
    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_RBUTTONDOWN: u32 = 0x0204;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_MBUTTONDOWN: u32 = 0x0207;
    const WM_MBUTTONUP: u32 = 0x0208;
    const WM_MOUSEWHEEL: u32 = 0x020A;
    const WM_QUIT: u32 = 0x0012;
    const LLKHF_INJECTED: u32 = 0x10;
    const LLMHF_INJECTED: u32 = 0x01;

    fn emit(event: Event) {
        if let Ok(guard) = SENDER.lock() {
            if let Some(sender) = guard.as_ref() {
                if sender.try_send(event).is_err() {
                    OVERFLOW.store(true, Ordering::Relaxed);
                }
            }
        }
    }

    fn allowed() -> bool {
        if DESKTOP.load(Ordering::Relaxed) {
            return true;
        }
        let window = unsafe { GetForegroundWindow() };
        if window.is_null() {
            return false;
        }
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(window, &mut pid);
        }
        pid != 0 && pid == OWNER.load(Ordering::Relaxed)
    }

    unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 {
            let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
            if (INCLUDE_INJECTED.load(Ordering::Relaxed) || info.flags & LLKHF_INJECTED == 0)
                && allowed()
            {
                let message = wparam as u32;
                let down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
                let up = message == WM_KEYUP || message == WM_SYSKEYUP;
                if down || up {
                    emit(Event::Key(u16::try_from(info.vkCode).unwrap_or(0), down));
                }
            }
        }
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }

    unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 {
            let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
            if (INCLUDE_INJECTED.load(Ordering::Relaxed) || info.flags & LLMHF_INJECTED == 0)
                && allowed()
            {
                let x = info.pt.x;
                let y = info.pt.y;
                let message = wparam as u32;
                let mut mask = BUTTONS.load(Ordering::Relaxed) & 0x07;
                let mut send = false;
                match message {
                    WM_MOUSEMOVE => {
                        let mut last = LAST_MOVE
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        if last.is_none_or(|last| last.elapsed().as_millis() >= 25) {
                            *last = Some(Instant::now());
                            send = true;
                        }
                    }
                    WM_LBUTTONDOWN => {
                        mask |= 1;
                        send = true;
                    }
                    WM_LBUTTONUP => {
                        mask &= !1;
                        send = true;
                    }
                    WM_RBUTTONDOWN => {
                        mask |= 2;
                        send = true;
                    }
                    WM_RBUTTONUP => {
                        mask &= !2;
                        send = true;
                    }
                    WM_MBUTTONDOWN => {
                        mask |= 4;
                        send = true;
                    }
                    WM_MBUTTONUP => {
                        mask &= !4;
                        send = true;
                    }
                    WM_MOUSEWHEEL => {
                        let delta = ((info.mouseData >> 16) as u16) as i16;
                        mask |= if delta > 0 { 0x40 } else { 0x80 };
                        send = true;
                    }
                    _ => {}
                }
                if send {
                    BUTTONS.store(mask & 0x07, Ordering::Relaxed);
                    emit(Event::ScreenPointer(x, y, mask));
                }
            }
        }
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }

    pub struct Recorder {
        thread_id: u32,
        worker: Option<JoinHandle<()>>,
        events: Receiver<Event>,
    }

    impl Recorder {
        pub fn start(desktop: bool) -> Result<Self> {
            Self::start_with(desktop, false)
        }

        

        fn start_with(desktop: bool, include_injected: bool) -> Result<Self> {
            {
                let guard = SENDER
                    .lock()
                    .map_err(|_| anyhow::anyhow!(crate::i18n::text("msg.c7c0240d68ec7ca0")))?;
                if guard.is_some() {
                    bail!(crate::i18n::text("msg.acafcdacd4cbec16"));
                }
            }
            DESKTOP.store(desktop, Ordering::Relaxed);
            INCLUDE_INJECTED.store(include_injected, Ordering::Relaxed);
            OWNER.store(std::process::id(), Ordering::Relaxed);
            BUTTONS.store(0, Ordering::Relaxed);
            *LAST_MOVE
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            OVERFLOW.store(false, Ordering::Relaxed);
            let (sender, events) = mpsc::sync_channel(4096);
            *SENDER
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(sender);
            let (ready_sender, ready) = mpsc::channel();
            let worker = thread::Builder::new()
                .name("codebase-input-hooks".into())
                .spawn(move || unsafe {
                    let module = GetModuleHandleW(std::ptr::null());
                    let keyboard =
                        SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), module, 0);
                    let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), module, 0);
                    let thread_id = GetCurrentThreadId();
                    let _ = ready_sender.send((!keyboard.is_null(), !mouse.is_null(), thread_id));
                    if !keyboard.is_null() && !mouse.is_null() {
                        let mut message: MSG = std::mem::zeroed();
                        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                            TranslateMessage(&message);
                            DispatchMessageW(&message);
                        }
                    }
                    if !keyboard.is_null() {
                        UnhookWindowsHookEx(keyboard);
                    }
                    if !mouse.is_null() {
                        UnhookWindowsHookEx(mouse);
                    }
                })
                .context(crate::i18n::text("msg.c388d229972a5dc8"))?;
            let (keyboard_ok, mouse_ok, thread_id) = ready
                .recv()
                .context(crate::i18n::text("msg.8e9300ac45155685"))?;
            if !keyboard_ok || !mouse_ok {
                let _ = unsafe { PostThreadMessageW(thread_id, WM_QUIT, 0, 0) };
                let _ = worker.join();
                *SENDER
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                bail!(crate::i18n::text("msg.cd038d2a0b975cd4"));
            }
            Ok(Self {
                thread_id,
                worker: Some(worker),
                events,
            })
        }

        pub fn drain(&self) -> Vec<Event> {
            if OVERFLOW.swap(false, Ordering::Relaxed) {
                let _ = self.events.try_iter().count();
                return vec![Event::Overflow];
            }
            self.events.try_iter().collect()
        }
    }

    impl Drop for Recorder {
        fn drop(&mut self) {
            let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
            *SENDER
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        }
    }
    
}

#[cfg(not(windows))]
mod imp {
    use super::Event;
    use anyhow::{bail, Result};
    use std::sync::mpsc::{self, Receiver};

    pub struct Recorder {
        events: Receiver<Event>,
    }

    impl Recorder {
        pub fn start(_: bool) -> Result<Self> {
            let (_sender, events) = mpsc::channel();
            Ok(Self { events })
        }
        pub fn drain(&self) -> Vec<Event> {
            self.events.try_iter().collect()
        }
    }
}

pub use imp::Recorder;

pub fn start(desktop: bool) -> Result<Recorder> {
    Recorder::start(desktop)
}


