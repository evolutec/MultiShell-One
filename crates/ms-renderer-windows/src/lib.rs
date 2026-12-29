//! Renderer Windows réel pour la scène Settings de MultiShell-One.
//!
//! La crate traduit le modèle portable `ms-ui` en une fenêtre HWND autonome.
//! Aucun état de configuration n'est modifié par le renderer : les clics sont
//! remontés à l'orchestrateur, qui décide ensuite de la commande réversible.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum RendererError {
    #[error("le renderer Settings Windows n'est disponible que sur Windows")]
    UnsupportedHost,
    #[cfg(windows)]
    #[error("la création de la fenêtre Settings a échoué (code {0})")]
    Win32(u32),
}

#[cfg(windows)]
mod windows_renderer {
    use super::RendererError;
    use ms_core::{Profile, Rect, TaskbarStyle};
    use ms_ui::{
        PreviewDrawCommand, PreviewModel, PreviewRenderScene, PreviewVisualKind, Rgba,
        SettingsNavigation, VirtualDesktopPreview,
    };
    use windows::Win32::Foundation::{COLORREF, GENERIC_READ, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, CreateCompatibleDC,
        CreateDIBSection, CreateSolidBrush, DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint,
        FillRect, FrameRect, GetObjectW, HBITMAP, HDC, HGDIOBJ, PAINTSTRUCT, SRCCOPY, SelectObject,
        StretchBlt,
    };
    use windows::Win32::Graphics::Imaging::IWICImagingFactory;
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone,
        WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA,
        GetWindowLongPtrW, MSG, PM_REMOVE, PeekMessageW, PostMessageW, RegisterClassW, SW_HIDE,
        SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, ShowWindow,
        WINDOW_EX_STYLE, WM_LBUTTONDOWN, WM_NCDESTROY, WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_POPUP,
    };
    use windows::core::PCWSTR;

    const CLASS_NAME: &[u16] = &[
        b'M' as u16,
        b'S' as u16,
        b'O' as u16,
        b'_' as u16,
        b'S' as u16,
        b'e' as u16,
        b't' as u16,
        b't' as u16,
        b'i' as u16,
        b'n' as u16,
        b'g' as u16,
        b's' as u16,
        b'P' as u16,
        b'r' as u16,
        b'e' as u16,
        b'v' as u16,
        b'i' as u16,
        b'e' as u16,
        b'w' as u16,
        0,
    ];
    const WINDOW_TITLE: &[u16] = &[
        b'M' as u16,
        b'u' as u16,
        b'l' as u16,
        b't' as u16,
        b'i' as u16,
        b'S' as u16,
        b'h' as u16,
        b'e' as u16,
        b'l' as u16,
        b'l' as u16,
        b'-' as u16,
        b'O' as u16,
        b'n' as u16,
        b'e' as u16,
        0,
    ];

    #[derive(Debug)]
    struct WindowState {
        scene: PreviewRenderScene,
        click: Option<(i32, i32)>,
    }

    pub struct SettingsPreviewWindow {
        hwnd: HWND,
    }

    impl SettingsPreviewWindow {
        pub fn create(
            scene: PreviewRenderScene,
            width: u32,
            height: u32,
        ) -> Result<Self, RendererError> {
            let window_class = WNDCLASSW {
                lpfnWndProc: Some(settings_wnd_proc),
                lpszClassName: PCWSTR(CLASS_NAME.as_ptr()),
                ..Default::default()
            };
            unsafe {
                let _ = RegisterClassW(&window_class);
            }
            let hwnd = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0),
                    PCWSTR(CLASS_NAME.as_ptr()),
                    PCWSTR(WINDOW_TITLE.as_ptr()),
                    WS_POPUP,
                    0,
                    0,
                    width.max(1) as i32,
                    height.max(1) as i32,
                    None,
                    None,
                    None,
                    None,
                )
            }
            .map_err(|error| RendererError::Win32(error.code().0 as u32))?;
            let state = Box::new(WindowState { scene, click: None });
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
            }
            Ok(Self { hwnd })
        }

        pub fn hwnd(&self) -> HWND {
            self.hwnd
        }

        pub fn show(&self) {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOW);
            }
        }

        pub fn hide(&self) {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }

        pub fn set_position(&self, x: i32, y: i32, width: u32, height: u32) {
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    x,
                    y,
                    width.max(1) as i32,
                    height.max(1) as i32,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
        }

        pub fn update_scene(&mut self, scene: PreviewRenderScene) {
            let state = unsafe { GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) } as *mut WindowState;
            if state.is_null() {
                return;
            }
            unsafe {
                (*state).scene = scene;
                let _ = PostMessageW(Some(self.hwnd), WM_PAINT, WPARAM(0), LPARAM(0));
            }
        }

        pub fn take_click(&mut self) -> Option<(i32, i32)> {
            let state = unsafe { GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) } as *mut WindowState;
            if state.is_null() {
                return None;
            }
            unsafe { (*state).click.take() }
        }
    }

    impl Drop for SettingsPreviewWindow {
        fn drop(&mut self) {
            let state = unsafe { GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) } as *mut WindowState;
            if !state.is_null() {
                unsafe {
                    SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                    drop(Box::from_raw(state));
                }
            }
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }

    pub struct SettingsPreviewController {
        profile: Profile,
        preview: VirtualDesktopPreview,
        model: PreviewModel,
        window: SettingsPreviewWindow,
        pending_navigation: Option<SettingsNavigation>,
    }

    impl SettingsPreviewController {
        pub fn create(
            profile: Profile,
            preview: VirtualDesktopPreview,
            width: u32,
            height: u32,
        ) -> Result<Self, RendererError> {
            let model = PreviewModel::default();
            let scene = model.render_scene(&profile, &preview);
            Ok(Self {
                profile,
                preview,
                model,
                window: SettingsPreviewWindow::create(scene, width, height)?,
                pending_navigation: None,
            })
        }

        pub fn window(&self) -> &SettingsPreviewWindow {
            &self.window
        }

        pub fn show(&self) {
            self.window.show();
        }

        pub fn pump_messages(&mut self) -> bool {
            let mut message = MSG::default();
            loop {
                let has_message =
                    unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() };
                if !has_message {
                    break;
                }
                if message.message == windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                    return false;
                }
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::TranslateMessage(&message);
                    let _ = DispatchMessageW(&message);
                }
            }
            if let Some((x, y)) = self.window.take_click() {
                if let Some(navigation) =
                    self.model
                        .activate_visual(&self.profile, &self.preview, x, y)
                {
                    self.window
                        .update_scene(self.model.render_scene(&self.profile, &self.preview));
                    self.pending_navigation = Some(navigation);
                }
            }
            true
        }

        pub fn take_navigation(&mut self) -> Option<SettingsNavigation> {
            self.pending_navigation.take()
        }
    }

    unsafe extern "system" fn settings_wnd_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
                let state = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const WindowState;
                if !state.is_null() {
                    unsafe { paint_scene(hdc, &(*state).scene) };
                }
                unsafe {
                    let _ = EndPaint(hwnd, &paint);
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let state = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowState;
                if !state.is_null() {
                    let packed = lparam.0 as u32;
                    let x = i16::from_ne_bytes((packed as u16).to_ne_bytes()) as i32;
                    let y = i16::from_ne_bytes(((packed >> 16) as u16).to_ne_bytes()) as i32;
                    unsafe {
                        (*state).click = Some((x, y));
                    }
                }
                LRESULT(0)
            }
            WM_NCDESTROY => {
                let state = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowState;
                if !state.is_null() {
                    unsafe {
                        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                        drop(Box::from_raw(state));
                    }
                }
                unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
            }
            _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
        }
    }

    unsafe fn paint_scene(hdc: HDC, scene: &PreviewRenderScene) {
        for command in &scene.commands {
            match command {
                PreviewDrawCommand::Wallpaper {
                    bounds,
                    source,
                    fallback,
                    ..
                } => {
                    let painted = source
                        .as_deref()
                        .is_some_and(|path| unsafe { paint_bitmap(hdc, *bounds, path) });
                    if !painted {
                        unsafe { fill(hdc, *bounds, *fallback) };
                    }
                }
                PreviewDrawCommand::Taskbar { bounds, style, .. } => {
                    let color = match style {
                        TaskbarStyle::FullWidth => Rgba(20, 24, 32, 245),
                        TaskbarStyle::Classic => Rgba(30, 35, 45, 245),
                        TaskbarStyle::Dock => Rgba(32, 42, 60, 245),
                        TaskbarStyle::Pill => Rgba(38, 32, 62, 245),
                        TaskbarStyle::NotchedPill => Rgba(47, 35, 62, 245),
                    };
                    unsafe {
                        rounded_fill(
                            hdc,
                            *bounds,
                            color,
                            if matches!(style, TaskbarStyle::FullWidth | TaskbarStyle::Classic) {
                                0
                            } else {
                                22
                            },
                        )
                    };
                }
                PreviewDrawCommand::SurfaceZone {
                    kind,
                    bounds,
                    fill: color,
                    ..
                } => {
                    unsafe {
                        rounded_fill(
                            hdc,
                            *bounds,
                            *color,
                            if matches!(kind, PreviewVisualKind::Widgets) {
                                10
                            } else {
                                8
                            },
                        )
                    };
                }
                PreviewDrawCommand::SelectionHalo { bounds, .. } => {
                    unsafe { frame(hdc, *bounds, Rgba(112, 196, 255, 255)) };
                }
            }
        }
    }

    unsafe fn fill(hdc: HDC, rect: Rect, color: Rgba) {
        let native = RECT {
            left: rect.x,
            top: rect.y,
            right: rect.x + rect.width as i32,
            bottom: rect.y + rect.height as i32,
        };
        let brush = unsafe { CreateSolidBrush(to_colorref(color)) };
        unsafe {
            let _ = FillRect(hdc, &native, brush);
            let _ = DeleteObject(HGDIOBJ(brush.0));
        }
    }

    unsafe fn rounded_fill(hdc: HDC, rect: Rect, color: Rgba, radius: i32) {
        if radius == 0 {
            unsafe { fill(hdc, rect, color) };
            return;
        }
        let brush = unsafe { CreateSolidBrush(to_colorref(color)) };
        let right = rect.x + rect.width as i32;
        let bottom = rect.y + rect.height as i32;
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::RoundRect(
                hdc,
                rect.x,
                rect.y,
                right,
                bottom,
                radius * 2,
                radius * 2,
            );
            let _ = DeleteObject(HGDIOBJ(brush.0));
        }
    }

    unsafe fn frame(hdc: HDC, rect: Rect, color: Rgba) {
        let native = RECT {
            left: rect.x,
            top: rect.y,
            right: rect.x + rect.width as i32,
            bottom: rect.y + rect.height as i32,
        };
        let brush = unsafe { CreateSolidBrush(to_colorref(color)) };
        unsafe {
            let _ = FrameRect(hdc, &native, brush);
            let _ = DeleteObject(HGDIOBJ(brush.0));
        }
    }

    unsafe fn paint_bitmap(hdc: HDC, rect: Rect, path: &str) -> bool {
        let Some(bitmap) = (unsafe { load_wic_bitmap(path) }) else {
            return false;
        };
        let source = unsafe { CreateCompatibleDC(Some(hdc)) };
        if source.is_invalid() {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
            }
            return false;
        }
        let previous = unsafe { SelectObject(source, HGDIOBJ(bitmap.0)) };
        let mut info = BITMAP::default();
        let valid = unsafe {
            GetObjectW(
                HGDIOBJ(bitmap.0),
                std::mem::size_of::<BITMAP>() as i32,
                Some((&mut info as *mut BITMAP).cast()),
            )
        } != 0;
        if valid {
            unsafe {
                let _ = StretchBlt(
                    hdc,
                    rect.x,
                    rect.y,
                    rect.width as i32,
                    rect.height as i32,
                    Some(source),
                    0,
                    0,
                    info.bmWidth,
                    info.bmHeight,
                    SRCCOPY,
                );
            }
        }
        unsafe {
            let _ = SelectObject(source, previous);
            let _ = DeleteDC(source);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
        }
        valid
    }

    unsafe fn load_wic_bitmap(path: &str) -> Option<HBITMAP> {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let factory: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()? };
        let mut wide: Vec<u16> = path.encode_utf16().collect();
        wide.push(0);
        let decoder = unsafe {
            factory
                .CreateDecoderFromFilename(
                    PCWSTR(wide.as_ptr()),
                    None,
                    GENERIC_READ,
                    WICDecodeMetadataCacheOnLoad,
                )
                .ok()?
        };
        let frame = unsafe { decoder.GetFrame(0).ok()? };
        let converter = unsafe { factory.CreateFormatConverter().ok()? };
        unsafe {
            converter
                .Initialize(
                    &frame,
                    &GUID_WICPixelFormat32bppBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )
                .ok()?;
        }
        let mut width = 0u32;
        let mut height = 0u32;
        unsafe {
            converter.GetSize(&mut width, &mut height).ok()?;
        }
        if width == 0 || height == 0 {
            return None;
        }
        let stride = width.checked_mul(4)?;
        let mut pixels = vec![0u8; stride.checked_mul(height)? as usize];
        unsafe {
            converter
                .CopyPixels(std::ptr::null(), stride, &mut pixels)
                .ok()?;
        }
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap =
            unsafe { CreateDIBSection(None, &mut info, DIB_RGB_COLORS, &mut bits, None, 0).ok()? };
        if bits.is_null() {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
            }
            return None;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast(), pixels.len());
        }
        Some(bitmap)
    }

    fn to_colorref(color: Rgba) -> COLORREF {
        COLORREF(u32::from(color.0) | (u32::from(color.1) << 8) | (u32::from(color.2) << 16))
    }
}

#[cfg(windows)]
pub use windows_renderer::{SettingsPreviewController, SettingsPreviewWindow};

#[cfg(not(windows))]
pub struct SettingsPreviewWindow;
