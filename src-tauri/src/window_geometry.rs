use crate::models::WindowDefaults;

#[cfg(windows)]
pub fn launch_window_for_pid(pid: u32) -> Option<WindowDefaults> {
    windows_impl::launch_window_for_pid(pid)
}

#[cfg(not(windows))]
pub fn launch_window_for_pid(_pid: u32) -> Option<WindowDefaults> {
    None
}

#[cfg(windows)]
mod windows_impl {
    use crate::models::WindowDefaults;
    use std::ffi::c_void;

    type Bool = i32;
    type Hwnd = isize;
    type Lparam = isize;

    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    struct WindowSearch {
        pid: u32,
        hwnd: Hwnd,
    }

    extern "system" {
        fn EnumWindows(
            callback: Option<unsafe extern "system" fn(Hwnd, Lparam) -> Bool>,
            lparam: Lparam,
        ) -> Bool;
        fn GetWindowThreadProcessId(hwnd: Hwnd, process_id: *mut u32) -> u32;
        fn IsWindowVisible(hwnd: Hwnd) -> Bool;
        fn GetWindowRect(hwnd: Hwnd, rect: *mut Rect) -> Bool;
        fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> Bool;
    }

    pub fn launch_window_for_pid(pid: u32) -> Option<WindowDefaults> {
        let hwnd = find_visible_window_for_pid(pid)?;
        let mut outer = Rect::default();
        let mut client = Rect::default();

        let ok = unsafe {
            GetWindowRect(hwnd, &mut outer) != 0 && GetClientRect(hwnd, &mut client) != 0
        };
        if !ok {
            return None;
        }

        let width = (client.right - client.left).max(1) as u32;
        let height = (client.bottom - client.top).max(1) as u32;
        Some(WindowDefaults {
            x: Some(outer.left),
            y: Some(outer.top),
            width: Some(width),
            height: Some(height),
        })
    }

    fn find_visible_window_for_pid(pid: u32) -> Option<Hwnd> {
        let mut search = WindowSearch { pid, hwnd: 0 };
        unsafe {
            EnumWindows(
                Some(enum_windows_for_pid),
                (&mut search as *mut WindowSearch).cast::<c_void>() as Lparam,
            );
        }
        (search.hwnd != 0).then_some(search.hwnd)
    }

    unsafe extern "system" fn enum_windows_for_pid(hwnd: Hwnd, lparam: Lparam) -> Bool {
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }

        let search = &mut *(lparam as *mut WindowSearch);
        let mut window_pid = 0;
        GetWindowThreadProcessId(hwnd, &mut window_pid);
        if window_pid == search.pid {
            search.hwnd = hwnd;
            return 0;
        }

        1
    }
}
