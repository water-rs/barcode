use waterui::{
    Environment,
    app::{App, Windows},
    graphics::{
        canvas::{Cx, Drawing, Interpolation, LinearGradient},
        color::{Srgb, WorkingColor},
    },
    layout::{Point, Rect, Size, UnitPoint},
    prelude::*,
    preview,
};
use waterui_barcode::{Barcode, BarcodeSymbology};

fn teal() -> WorkingColor {
    Srgb::new(0.0, 0.35, 0.4).into()
}

fn navy() -> WorkingColor {
    Srgb::new(0.05, 0.0, 0.3).into()
}

#[preview]
pub fn demo() -> impl View {
    vstack((
        text("Scan me!")
            .title()
            .foreground(Color::srgb(245, 247, 250)),
        Barcode::new(BarcodeSymbology::Qr, "https://waterui.dev").size(300.0, 300.0),
    ))
    .spacing(20.0)
    .background(Color::srgb(31, 35, 38))
    .padding()
}

#[preview(width = 384, height = 384)]
pub fn qr_preview() -> impl View {
    Barcode::new(BarcodeSymbology::Qr, "https://waterui.dev").size(384.0, 384.0)
}

#[preview(width = 640, height = 160)]
pub fn code128_preview() -> impl View {
    Barcode::new(BarcodeSymbology::Code128, "HELLO-WATERUI-128").size(640.0, 160.0)
}

#[preview(width = 384, height = 384)]
pub fn qr_gradient_preview() -> impl View {
    Barcode::new(BarcodeSymbology::Qr, "https://waterui.dev/styled")
        .linear_gradient(
            Color::from(Srgb::new(0.0, 0.25, 0.3)),
            Color::from(Srgb::new(0.35, 0.0, 0.25)),
            UnitPoint::TOP_LEADING,
            UnitPoint::BOTTOM_TRAILING,
        )
        .size(384.0, 384.0)
}

#[preview(width = 384, height = 384)]
pub fn qr_closure_ink_preview() -> impl View {
    Barcode::new(BarcodeSymbology::Qr, "https://waterui.dev/styled")
        .fill_scene(|cx: &mut Cx| {
            let size = cx.size();
            cx.fill(
                size.clone().map(Rect::from_size),
                size.map(|size: Size| {
                    LinearGradient::new(Point::zero(), Point::new(size.width, size.height))
                        .stop(0.0, teal())
                        .stop(1.0, navy())
                        .interpolation(Interpolation::Encoded)
                }),
            );
        })
        .size(384.0, 384.0)
}

#[preview(width = 384, height = 384)]
pub fn qr_drawing_ink_preview() -> impl View {
    let ink = Drawing::record(Size::new(100.0, 100.0), |cx| {
        cx.fill(
            Rect::new(Point::zero(), Size::new(100.0, 100.0)),
            LinearGradient::new(Point::zero(), Point::new(100.0, 100.0))
                .stop(0.0, teal())
                .stop(1.0, navy())
                .interpolation(Interpolation::Encoded),
        );
    });
    Barcode::new(BarcodeSymbology::Qr, "https://waterui.dev/styled")
        .fill_scene(ink)
        .size(384.0, 384.0)
}

pub fn app(env: Environment) -> App<impl Windows> {
    App::new(env).window(Window::new("", demo))
}
