#![allow(unsafe_op_in_unsafe_fn)]

use ms_core::{Rect, TaskbarStyle};
use ms_ui::{PreviewDrawCommand, PreviewPillItem, PreviewRenderScene, PreviewTaskbarIcon, Rgba};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT, D2D1CreateFactory, ID2D1Factory,
    ID2D1HwndRenderTarget,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN;
use windows::core::PCWSTR;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum D2dRenderMode {
    Hardware,
    WarpSoftware,
}

#[derive(Debug)]
pub enum D2dError {
    Factory(windows::core::Error),
    Target(windows::core::Error),
    Text(windows::core::Error),
}

impl std::fmt::Display for D2dError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Factory(error) => write!(f, "Direct2D factory: {error}"),
            Self::Target(error) => write!(f, "Direct2D target: {error}"),
            Self::Text(error) => write!(f, "DirectWrite: {error}"),
        }
    }
}

impl std::error::Error for D2dError {}

pub struct D2dPreviewCanvas {
    target: ID2D1HwndRenderTarget,
    text_format: IDWriteTextFormat,
    mode: D2dRenderMode,
    width: u32,
    height: u32,
}

impl D2dPreviewCanvas {
    pub fn create(hwnd: HWND, width: u32, height: u32) -> Result<Self, D2dError> {
        let factory =
            unsafe { D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
                .map_err(D2dError::Factory)?;
        let text_factory =
            unsafe { DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) }
                .map_err(D2dError::Text)?;
        let text_format = unsafe {
            text_factory.CreateTextFormat(
                PCWSTR(wide("Segoe UI").as_ptr()),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                12.0,
                PCWSTR(wide("").as_ptr()),
            )
        }
        .map_err(D2dError::Text)?;
        let (target, mode) = create_target(&factory, hwnd, width, height, false)
            .or_else(|_| create_target(&factory, hwnd, width, height, true))?;
        Ok(Self {
            target,
            text_format,
            mode,
            width: width.max(1),
            height: height.max(1),
        })
    }

    pub fn mode(&self) -> D2dRenderMode {
        self.mode
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), D2dError> {
        self.width = width.max(1);
        self.height = height.max(1);
        unsafe {
            self.target.Resize(&D2D_SIZE_U {
                width: self.width,
                height: self.height,
            })
        }
        .map_err(D2dError::Target)
    }

    pub fn render(&self, scene: &PreviewRenderScene) -> Result<(), D2dError> {
        unsafe {
            self.target.BeginDraw();
            let clear = color(Rgba(11, 17, 32, 255));
            self.target.Clear(Some(&clear));
            for command in &scene.commands {
                self.draw_command(command).map_err(D2dError::Target)?;
            }
            self.target.EndDraw(None, None).map_err(D2dError::Target)
        }
    }

    unsafe fn draw_command(&self, command: &PreviewDrawCommand) -> windows::core::Result<()> {
        match command {
            PreviewDrawCommand::Wallpaper {
                bounds, fallback, ..
            } => {
                self.fill_rect(*bounds, *fallback, 0.0)?;
            }
            PreviewDrawCommand::Taskbar { bounds, style, .. } => {
                let radius = match style {
                    TaskbarStyle::FullWidth | TaskbarStyle::Classic => 0.0,
                    TaskbarStyle::Dock => 8.0,
                    TaskbarStyle::Pill | TaskbarStyle::NotchedPill => bounds.height as f32 / 2.0,
                };
                self.fill_rect(*bounds, Rgba(18, 22, 30, 242), radius)?;
            }
            PreviewDrawCommand::Start {
                bounds,
                enabled,
                compact,
                ..
            } => {
                self.fill_rect(
                    *bounds,
                    if *enabled {
                        Rgba(18, 22, 30, 245)
                    } else {
                        Rgba(45, 50, 60, 150)
                    },
                    8.0,
                )?;
                self.draw_text(
                    *bounds,
                    if *compact { "⊞" } else { "Start" },
                    if *enabled {
                        Rgba(241, 245, 249, 255)
                    } else {
                        Rgba(150, 160, 175, 190)
                    },
                )?;
            }
            PreviewDrawCommand::Pills {
                bounds,
                enabled,
                items,
                ..
            } => {
                self.fill_rect(
                    *bounds,
                    if *enabled {
                        Rgba(48, 42, 62, 245)
                    } else {
                        Rgba(45, 50, 60, 150)
                    },
                    8.0,
                )?;
                let label = pills_label(items);
                self.draw_text(
                    *bounds,
                    &label,
                    if *enabled {
                        Rgba(241, 245, 249, 255)
                    } else {
                        Rgba(150, 160, 175, 190)
                    },
                )?;
            }
            PreviewDrawCommand::Tray {
                bounds,
                enabled,
                show_time,
                show_date,
                hidden_zone,
                ..
            } => {
                self.fill_rect(
                    *bounds,
                    if *enabled {
                        Rgba(34, 52, 44, 245)
                    } else {
                        Rgba(45, 50, 60, 150)
                    },
                    8.0,
                )?;
                let mut label = String::new();
                if *hidden_zone {
                    label.push_str("^  ");
                }
                if *show_time {
                    label.push_str("14:55");
                }
                if *show_date {
                    label.push_str("  29/12");
                }
                self.draw_text(
                    *bounds,
                    &label,
                    if *enabled {
                        Rgba(241, 245, 249, 255)
                    } else {
                        Rgba(150, 160, 175, 190)
                    },
                )?;
            }
            PreviewDrawCommand::SurfaceZone { bounds, fill, .. } => {
                self.fill_rect(*bounds, *fill, 8.0)?;
            }
            PreviewDrawCommand::SelectionHalo { bounds, .. } => {
                self.stroke_rect(*bounds, Rgba(56, 189, 248, 255), 2.0, 8.0)?;
            }
        }
        Ok(())
    }

    unsafe fn fill_rect(&self, rect: Rect, rgba: Rgba, radius: f32) -> windows::core::Result<()> {
        let brush = self.target.CreateSolidColorBrush(&color(rgba), None)?;
        if radius <= 0.0 {
            self.target.FillRectangle(&d2_rect(rect), &brush);
        } else {
            let rounded = D2D1_ROUNDED_RECT {
                rect: d2_rect(rect),
                radiusX: radius,
                radiusY: radius,
            };
            self.target.FillRoundedRectangle(&rounded, &brush);
        }
        Ok(())
    }

    unsafe fn stroke_rect(
        &self,
        rect: Rect,
        rgba: Rgba,
        width: f32,
        radius: f32,
    ) -> windows::core::Result<()> {
        let brush = self.target.CreateSolidColorBrush(&color(rgba), None)?;
        let rounded = D2D1_ROUNDED_RECT {
            rect: d2_rect(rect),
            radiusX: radius,
            radiusY: radius,
        };
        self.target
            .DrawRoundedRectangle(&rounded, &brush, width, None);
        Ok(())
    }

    unsafe fn draw_text(&self, rect: Rect, text: &str, rgba: Rgba) -> windows::core::Result<()> {
        let brush = self.target.CreateSolidColorBrush(&color(rgba), None)?;
        let utf16 = wide(text);
        self.target.DrawText(
            &utf16,
            &self.text_format,
            &d2_rect(Rect {
                x: rect.x + 7,
                y: rect.y + 3,
                width: rect.width.saturating_sub(14),
                height: rect.height.saturating_sub(6),
            }),
            &brush,
            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE,
            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
        );
        Ok(())
    }
}

fn create_target(
    factory: &ID2D1Factory,
    hwnd: HWND,
    width: u32,
    height: u32,
    software: bool,
) -> Result<(ID2D1HwndRenderTarget, D2dRenderMode), D2dError> {
    let properties = D2D1_RENDER_TARGET_PROPERTIES {
        r#type: if software {
            D2D1_RENDER_TARGET_TYPE_SOFTWARE
        } else {
            D2D1_RENDER_TARGET_TYPE_DEFAULT
        },
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_UNKNOWN,
            alphaMode: D2D1_ALPHA_MODE_IGNORE,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        ..Default::default()
    };
    let hwnd_properties = D2D1_HWND_RENDER_TARGET_PROPERTIES {
        hwnd,
        pixelSize: D2D_SIZE_U {
            width: width.max(1),
            height: height.max(1),
        },
        presentOptions: Default::default(),
    };
    let target = unsafe { factory.CreateHwndRenderTarget(&properties, &hwnd_properties) }
        .map_err(D2dError::Target)?;
    Ok((
        target,
        if software {
            D2dRenderMode::WarpSoftware
        } else {
            D2dRenderMode::Hardware
        },
    ))
}

fn d2_rect(rect: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: rect.x as f32,
        top: rect.y as f32,
        right: (rect.x + rect.width as i32) as f32,
        bottom: (rect.y + rect.height as i32) as f32,
    }
}

fn color(rgba: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: rgba.0 as f32 / 255.0,
        g: rgba.1 as f32 / 255.0,
        b: rgba.2 as f32 / 255.0,
        a: rgba.3 as f32 / 255.0,
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn pills_label(items: &[PreviewPillItem]) -> String {
    let labels: Vec<&str> = items
        .iter()
        .filter(|item| item.enabled)
        .map(|item| item.label.as_str())
        .collect();
    if labels.is_empty() {
        "Pills".to_string()
    } else {
        labels.join(" · ")
    }
}

#[allow(dead_code)]
fn _icon_labels(icons: &[PreviewTaskbarIcon]) -> Vec<&str> {
    icons.iter().map(|icon| icon.label.as_str()).collect()
}
