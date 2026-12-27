use {
    anyhow::bail,
    image::{RgbaImage, imageops::crop_imm},
    std::{ffi::c_void, mem},
    windows_sys::Win32::{
        Foundation::{GetLastError, RECT},
        UI::{
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
            Input::KeyboardAndMouse::GetActiveWindow,
            WindowsAndMessaging::{
                GWL_EXSTYLE, GWL_STYLE, GetMenu, GetWindowInfo, GetWindowLongW, PostMessageW,
                SC_MINIMIZE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SetForegroundWindow,
                SetWindowPos, WINDOWINFO, WM_CLOSE, WM_SYSCOMMAND,
            },
        },
    },
};

pub(crate) struct Context {}

impl Context {
    pub(crate) fn new() -> anyhow::Result<Self> {
        Ok(Self {})
    }

    pub(crate) fn active_window_id(&self) -> anyhow::Result<u32> {
        let ret = unsafe { GetActiveWindow() };
        check_winapi_error(!ret.is_null())?;
        Ok(ret as u32)
    }
}

fn check_winapi_error(success: bool) -> anyhow::Result<()> {
    if !success {
        let error = unsafe { GetLastError() };
        bail!("failed to close window (error code: {})", error);
    }
    Ok(())
}

pub(crate) fn all_windows(context: &crate::Context) -> anyhow::Result<Vec<crate::Window>> {
    Ok(xcap::Window::all()?
        .into_iter()
        .map(|window| {
            crate::Window(Window {
                window,
                context: context.clone(),
            })
        })
        .collect())
}

#[derive(Clone)]
pub(crate) struct Window {
    window: xcap::Window,
    context: crate::Context,
}

impl Window {
    pub(crate) fn activate(&self) -> anyhow::Result<()> {
        let ret = unsafe { SetForegroundWindow(self.id()? as *mut c_void) };
        check_winapi_error(ret != 0)
    }

    pub(crate) fn minimize(&self) -> anyhow::Result<()> {
        let ret = unsafe {
            PostMessageW(
                self.id()? as *mut c_void,
                WM_SYSCOMMAND,
                SC_MINIMIZE as usize,
                0,
            )
        };
        check_winapi_error(ret != 0)
    }

    pub(crate) fn close(&self) -> anyhow::Result<()> {
        // xcap returns HWND pointer as window id.
        let ret = unsafe { PostMessageW(self.id()? as *mut c_void, WM_CLOSE, 0, 0) };
        check_winapi_error(ret != 0)
    }

    pub(crate) fn resize(&self, width: i32, height: i32) -> anyhow::Result<()> {
        let hwnd = self.id()? as *mut c_void;
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        check_winapi_error(dpi != 0)?;

        let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) };
        check_winapi_error(style != 0)?;
        let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) };
        check_winapi_error(ex_style != 0)?;

        let menu = unsafe { GetMenu(hwnd) };

        let mut in_out_rect = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        let ret = unsafe {
            AdjustWindowRectExForDpi(
                &mut in_out_rect,
                style as u32,
                (!menu.is_null()).into(),
                ex_style as u32,
                dpi,
            )
        };
        check_winapi_error(ret != 0)?;

        let ret = unsafe {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                in_out_rect.right - in_out_rect.left,
                in_out_rect.bottom - in_out_rect.top,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOOWNERZORDER,
            )
        };
        check_winapi_error(ret != 0)
    }

    pub(crate) fn pid(&self) -> anyhow::Result<u32> {
        self.window.pid().map_err(Into::into)
    }

    pub(crate) fn id(&self) -> anyhow::Result<u32> {
        self.window.id().map_err(Into::into)
    }

    pub(crate) fn app_name(&self) -> anyhow::Result<String> {
        self.window.app_name().map_err(Into::into)
    }

    pub(crate) fn title(&self) -> anyhow::Result<String> {
        self.window.title().map_err(Into::into)
    }

    /// Returns the client area (the window without title bar and borders) in screen coordinates.
    ///
    /// `xcap` reports the geometry of the whole window frame instead.
    fn client_rect(&self) -> anyhow::Result<RECT> {
        let mut info: WINDOWINFO = unsafe { mem::zeroed() };
        info.cbSize = size_of::<WINDOWINFO>() as u32;
        let ret = unsafe { GetWindowInfo(self.id()? as *mut c_void, &mut info) };
        check_winapi_error(ret != 0)?;
        Ok(info.rcClient)
    }

    pub(crate) fn x(&self) -> anyhow::Result<i32> {
        Ok(self.client_rect()?.left)
    }

    pub(crate) fn y(&self) -> anyhow::Result<i32> {
        Ok(self.client_rect()?.top)
    }

    pub(crate) fn width(&self) -> anyhow::Result<u32> {
        let rect = self.client_rect()?;
        Ok((rect.right - rect.left) as u32)
    }

    pub(crate) fn height(&self) -> anyhow::Result<u32> {
        let rect = self.client_rect()?;
        Ok((rect.bottom - rect.top) as u32)
    }

    pub(crate) fn is_minimized(&self) -> anyhow::Result<bool> {
        self.window.is_minimized().map_err(Into::into)
    }

    pub(crate) fn is_maximized(&self) -> anyhow::Result<bool> {
        self.window.is_maximized().map_err(Into::into)
    }

    pub(crate) fn capture_image(&self) -> anyhow::Result<RgbaImage> {
        // `xcap` captures the whole window frame, including the title bar and borders.
        // Crop the image to the client area.
        let image = self.window.capture_image()?;
        let client_rect = self.client_rect()?;
        let left = client_rect.left - self.window.x()?;
        let top = client_rect.top - self.window.y()?;
        let width = client_rect.right - client_rect.left;
        let height = client_rect.bottom - client_rect.top;
        if left < 0
            || top < 0
            || width <= 0
            || height <= 0
            || left + width > image.width() as i32
            || top + height > image.height() as i32
        {
            bail!(
                "client area (left: {left}, top: {top}, width: {width}, height: {height}) \
                is out of bounds of the captured window image ({}x{})",
                image.width(),
                image.height(),
            );
        }
        Ok(crop_imm(&image, left as u32, top as u32, width as u32, height as u32).to_image())
    }

    pub(crate) fn mouse_move(&self, x: i32, y: i32) -> anyhow::Result<()> {
        let global_x = self.x()? + x;
        let global_y = self.y()? + y;
        self.context.mouse_move_global(global_x, global_y)
    }
}
