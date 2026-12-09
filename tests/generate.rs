//! `BarcodeSource::generate`: standalone images decode back to their payload.
#![cfg(feature = "gpu")]

use rxing::{
    BarcodeFormat, BinaryBitmap, DecodeHints, Luma8LuminanceSource, MultiFormatReader, Reader,
    common::HybridBinarizer,
};
use waterui_barcode::{BarcodeSource, BarcodeSymbology};
use waterui_graphics::{OffscreenImage, OffscreenRenderer, gpu::Gpu};

fn decode(image: &OffscreenImage, format: BarcodeFormat) -> String {
    let luminance = image
        .rgba8()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[red, green, blue, _alpha]| {
            u8::try_from(
                (u32::from(red) * 2126 + u32::from(green) * 7152 + u32::from(blue) * 722) / 10_000,
            )
            .expect("weighted RGB luminance must fit into one byte")
        })
        .collect();
    let source = Luma8LuminanceSource::new(luminance, image.width(), image.height())
        .expect("image dimensions must match the pixel buffer");
    let mut bitmap = BinaryBitmap::new(HybridBinarizer::new(source));
    MultiFormatReader::default()
        .decode_with_hints(
            &mut bitmap,
            &DecodeHints {
                PossibleFormats: Some([format].into()),
                TryHarder: Some(true),
                ..DecodeHints::default()
            },
        )
        .expect("the generated image must decode as the requested barcode format")
        .getText()
        .to_owned()
}

fn check(source: &BarcodeSource, format: BarcodeFormat, payload: &str) {
    let renderer =
        OffscreenRenderer::<Gpu>::new().expect("this test requires a working GPU renderer");
    let image = source.generate(&renderer);
    let (width, height) = source.output_size();
    assert_eq!((image.width(), image.height()), (width, height));
    assert_eq!(image.rgba8().len(), width as usize * height as usize * 4);
    assert_eq!(decode(&image, format), payload);
}

#[test]
fn qr_generates_a_decodable_image() {
    let payload = "https://waterui.dev";
    let mut source =
        BarcodeSource::new(BarcodeSymbology::Qr, payload).expect("static test payload must encode");
    source.set_size(768);
    check(&source, BarcodeFormat::QR_CODE, payload);
}

#[test]
fn code128_generates_a_decodable_image() {
    let payload = "HELLO-WATERUI-128";
    let mut source = BarcodeSource::new(BarcodeSymbology::Code128, payload)
        .expect("static test payload must encode");
    // A Code128 symbol is its bar count wide at the smallest extent; a whole
    // number of pixels per module keeps the bars sharp enough to decode.
    source.set_size(1);
    let (bars, _) = source.output_size();
    source.set_size(bars * 4);
    check(&source, BarcodeFormat::CODE_128, payload);
}
