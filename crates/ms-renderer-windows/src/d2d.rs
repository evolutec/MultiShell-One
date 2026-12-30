#![allow(unsafe_op_in_unsafe_fn)]

use ms_core::{Rect, TaskbarStyle};
use ms_platform_windows::TaskbarLayerKind;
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
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN;
use windows::core::PCWSTR;

const TASKBAR_BG: Rgba = Rgba(32, 35, 35, 255);
const LAYER_START: Rgba = Rgba(50, 74, 96, 255);
const LAYER_APPS: Rgba = Rgba(53, 63, 72, 255);
const LAYER_PILL: Rgba = Rgba(104, 77, 86, 255);
const LAYER_TRAY: Rgba = Rgba(71, 81, 60, 255);
const LAYER_CONTROL_CENTER: Rgba = Rgba(103, 89, 75, 255);
const LAYER_CUSTOMIZATION: Rgba = Rgba(51, 80, 106, 255);
const START_TILE: Rgba = Rgba(0, 164, 239, 255);
const START_TILE_DISABLED: Rgba = Rgba(88, 100, 114, 255);
const ICON_SLOT_ACTIVE: Rgba = Rgba(68, 71, 74, 255);
const ICON_SLOT_RUNNING: Rgba = Rgba(47, 49, 51, 255);
const ICON_SLOT_IDLE: Rgba = Rgba(39, 41, 43, 255);
const ICON_SLOT_ACTIVE_BORDER: Rgba = Rgba(108, 114, 120, 255);
const TEXT_PRIMARY: Rgba = Rgba(241, 245, 249, 255);
const TEXT_MUTED: Rgba = Rgba(150, 160, 175, 255);
const HALO: Rgba = Rgba(56, 189, 248, 255);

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

impl From<windows::core::Error> for D2dError {
    fn from(error: windows::core::Error) -> Self {
        Self::Target(error)
    }
}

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
        unsafe {
            let _ = text_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            let _ = text_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        }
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
            self.target.Clear(Some(&color(TASKBAR_BG)));
            for command in &scene.commands {
                self.draw_command(command).map_err(D2dError::Target)?;
            }
            self.target.EndDraw(None, None).map_err(D2dError::Target)
        }
    }

    unsafe fn draw_command(&self, command: &PreviewDrawCommand) -> windows::core::Result<()> {
        match command {
            PreviewDrawCommand::Wallpaper { bounds, fallback, .. } => {
                self.fill_rect(*bounds, *fallback, 0.0)
            }
            PreviewDrawCommand::Taskbar {
                bounds,
                style,
                geometry,
                icons,
                ..
            } => {
                let radius = match style {
                    TaskbarStyle::FullWidth | TaskbarStyle::Classic => 0.0,
                    _ => geometry.layout.corner_radius as f32,
                };
                self.fill_rect(*bounds, TASKBAR_BG, radius)?;
                let base = geometry.layout.visual;
                for layer in &geometry.layers {
                    let local = Rect {
                        x: bounds.x + (layer.bounds.x - base.x),
                        y: bounds.y + (layer.bounds.y - base.y),
                        width: layer.bounds.width,
                        height: layer.bounds.height,
                    };
                    let (fill, label, tiles) = match layer.kind {
                        TaskbarLayerKind::Start => (LAYER_START, None, true),
                        TaskbarLayerKind::PinnedApp => (LAYER_APPS, None, false),
                        TaskbarLayerKind::Pill => (LAYER_PILL, Some("Pills"), false),
                        TaskbarLayerKind::NotificationArea => (LAYER_TRAY, Some("Tray"), false),
                        TaskbarLayerKind::ControlCenter => {
                            (LAYER_CONTROL_CENTER, Some("CC"), false)
                        }
                        TaskbarLayerKind::Customization => {
                            (LAYER_CUSTOMIZATION, Some("Config"), false)
                        }
                    };
                    self.fill_rect(local, fill, 6.0)?;
                    if tiles {
                        self.draw_start_tiles(local, START_TILE)?;
                    } else if let Some(label) = label {
                        self.draw_text(local, label, TEXT_PRIMARY)?;
                    }
                }
                for slot in &geometry.icon_slots {
                    let local = Rect {
                        x: bounds.x + (slot.bounds.x - base.x),
                        y: bounds.y + (slot.bounds.y - base.y),
                        width: slot.bounds.width,
                        height: slot.bounds.height,
                    };
                    let icon = icons.get(slot.index);
                    let active = icon.is_some_and(|icon| icon.active);
                    let running = icon.is_some_and(|icon| icon.running);
                    let fill = if active {
                        ICON_SLOT_ACTIVE
                    } else if running {
                        ICON_SLOT_RUNNING
                    } else {
                        ICON_SLOT_IDLE
                    };
                    self.fill_rect(local, fill, 5.0)?;
                    if active {
                        self.stroke_rect(local, ICON_SLOT_ACTIVE_BORDER, 1.0, 5.0)?;
                    }
                    if let Some(icon) = icon {
                        let inset = 6;
                        let glyph = Rect {
                            x: local.x + inset,
                            y: local.y + inset,
                            width: local.width.saturating_sub(inset as u32 * 2).max(1),
                            height: local.height.saturating_sub(inset as u32 * 2).max(1),
                        };
                        let tint = if active {
                            Rgba(140, 160, 190, 255)
                        } else if running {
                            Rgba(110, 126, 150, 255)
                        } else {
                            Rgba(88, 100, 120, 255)
                        };
                        self.fill_rect(glyph, tint, 4.0)?;
                        if let Some(ch) = icon.label.chars().next() {
                            self.draw_text(glyph, &ch.to_uppercase().to_string(), TEXT_PRIMARY)?;
                        }
                    }
                }
                Ok(())
            }
            PreviewDrawCommand::Start {
                bounds,
                enabled,
                compact,
                ..
            } => {
                let radius = (bounds.height / 2).min(14) as f32;
                self.fill_rect(*bounds, TASKBAR_BG, radius)?;
                if *compact {
                    let tile = ((bounds.height as f32 * 0.24).round() as i32).clamp(4, 10);
                    let inner = Rect {
                        x: bounds.x + (bounds.width as i32 - tile) / 2,
                        y: bounds.y + (bounds.height as i32 - tile) / 2,
                        width: tile as u32,
                        height: tile as u32,
                    };
                    self.fill_rect(
                        inner,
                        if *enabled { START_TILE } else { START_TILE_DISABLED },
                        (tile as f32 * 0.12).max(1.0),
                    )?;
                } else {
                    self.draw_start_tiles(
                        *bounds,
                        if *enabled { START_TILE } else { START_TILE_DISABLED },
                    )?;
                }
                Ok(())
            }
            PreviewDrawCommand::Pills {
                bounds,
                enabled,
                items,
                ..
            } => {
                let radius = (bounds.height / 2).min(14) as f32;
                self.fill_rect(
                    *bounds,
                    if *enabled {
                        LAYER_PILL
                    } else {
                        Rgba(52, 47, 55, 255)
                    },
                    radius,
                )?;
                let label = pills_label(items, *enabled);
                self.draw_text(
                    *bounds,
                    &label,
                    if *enabled { TEXT_PRIMARY } else { TEXT_MUTED },
                )
            }
            PreviewDrawCommand::Tray {
                bounds,
                enabled,
                show_time,
                show_date,
                hidden_zone,
                ..
            } => {
                let radius = (bounds.height / 2).min(14) as f32;
                self.fill_rect(
                    *bounds,
                    if *enabled {
                        LAYER_TRAY
                    } else {
                        Rgba(45, 49, 44, 255)
                    },
                    radius,
                )?;
                let label = tray_label(*enabled, *show_time, *show_date, *hidden_zone);
                self.draw_text(
                    *bounds,
                    &label,
                    if *enabled { TEXT_PRIMARY } else { TEXT_MUTED },
                )
            }
            PreviewDrawCommand::SurfaceZone { bounds, fill, .. } => {
                self.fill_rect(*bounds, *fill, 8.0)
            }
            PreviewDrawCommand::SelectionHalo { bounds, .. } => {
                self.stroke_rect(*bounds, HALO, 2.0, 8.0)
            }
        }
    }

    unsafe fn draw_start_tiles(&self, rect: Rect, tile_color: Rgba) -> windows::core::Result<()> {
        let cx = rect.x + rect.width as i32 / 2;
        let cy = rect.y + rect.height as i32 / 2;
        let tile = ((rect.height as f32 * 0.146).round() as i32).clamp(3, 8);
        let gap = 2i32;
        for (dx, dy) in [
            (-tile - gap / 2, -tile - gap / 2),
            (gap / 2, -tile - gap / 2),
            (-tile - gap / 2, gap / 2),
            (gap / 2, gap / 2),
        ] {
            self.fill_rect(
                Rect {
                    x: cx + dx,
                    y: cy + dy,
                    width: tile as u32,
                    height: tile as u32,
                },
                tile_color,
                0.0,
            )?;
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
                x: rect.x + 4,
                y: rect.y + 2,
                width: rect.width.saturating_sub(8),
                height: rect.height.saturating_sub(4),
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

fn pills_label(items: &[PreviewPillItem], enabled: bool) -> String {
    if !enabled {
        return "Pills (off)".to_string();
    }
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

fn tray_label(enabled: bool, show_time: bool, show_date: bool, hidden_zone: bool) -> String {
    if !enabled {
        return "Tray (off)".to_string();
    }
    let mut parts = Vec::new();
    if hidden_zone {
        parts.push("^".to_string());
    }
    if show_time {
        parts.push("14:55".to_string());
    }
    if show_date {
        parts.push("29/12".to_string());
    }
    if parts.is_empty() {
        "Tray".to_string()
    } else {
        parts.join("  ")
    }
}

#[allow(dead_code)]
fn _icon_labels(icons: &[PreviewTaskbarIcon]) -> Vec<&str> {
    icons.iter().map(|icon| icon.label.as_str()).collect()
}
