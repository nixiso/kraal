//! Facts about the primary display.

use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SystemParametersInfoW,
};
use windows::core::Result;

use crate::snapping::Rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    pub width: i32,
    pub height: i32,
    pub area: Rect,
    pub dpi: u32,
}

impl Display {
    pub fn current(pretend_dpi: Option<u32>) -> Result<Self> {
        // SAFETY: GetSystemMetrics has no pointers.
        let (width, height) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        Ok(Self {
            width,
            height,
            area: work_area()?,
            dpi: match pretend_dpi {
                Some(dpi) => dpi,
                None => dpi()?,
            },
        })
    }

    /// The name of this resolution in the layout file.
    pub fn key(&self) -> String {
        format!("{}x{}", self.width, self.height)
    }
}

/// The primary display without the taskbar, in physical pixels.
fn work_area() -> Result<Rect> {
    let mut area = RECT::default();
    // SAFETY: SPI_GETWORKAREA writes one RECT, and `area` is a local RECT.
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&raw mut area).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )?;
    }
    Ok(area.into())
}

/// The primary display's DPI. 96 means 100% scaling.
fn dpi() -> Result<u32> {
    let (mut dpi, mut dpi_y) = (96, 96);
    // SAFETY: both pointers refer to locals. The primary display always
    // contains the point (0, 0).
    unsafe {
        let primary = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        GetDpiForMonitor(primary, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y)?;
    }
    Ok(dpi)
}

impl From<RECT> for Rect {
    fn from(rect: RECT) -> Self {
        Self {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }
}

impl From<Rect> for RECT {
    fn from(rect: Rect) -> Self {
        Self {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }
}
