//! Barcode matrix generation.

use barcoders::sym::code128::Code128;
use core::fmt;
use nami::SignalExt as _;
use waterui_core::{Computed, Str, contract_violation};

/// An error produced when barcode content cannot be encoded.
#[derive(Debug, thiserror::Error)]
pub enum BarcodeError {
    /// The payload does not fit into any QR version at the default error
    /// correction level, or the requested version cannot hold it.
    #[error("QR content cannot be encoded: {0:?}")]
    Qr(fast_qr::qr::QRCodeError),
    /// The payload contains characters Code128 cannot represent, or is too
    /// short to encode.
    #[error("Code128 content cannot be encoded: {0}")]
    Code128(barcoders::error::Error),
}

impl Clone for BarcodeError {
    fn clone(&self) -> Self {
        match self {
            Self::Qr(error) => Self::Qr(match error {
                fast_qr::qr::QRCodeError::EncodedData => fast_qr::qr::QRCodeError::EncodedData,
                fast_qr::qr::QRCodeError::SpecifiedVersion => {
                    fast_qr::qr::QRCodeError::SpecifiedVersion
                }
            }),
            Self::Code128(error) => Self::Code128(*error),
        }
    }
}

impl PartialEq for BarcodeError {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Qr(lhs), Self::Qr(rhs)) => matches!(
                (lhs, rhs),
                (
                    fast_qr::qr::QRCodeError::EncodedData,
                    fast_qr::qr::QRCodeError::EncodedData
                ) | (
                    fast_qr::qr::QRCodeError::SpecifiedVersion,
                    fast_qr::qr::QRCodeError::SpecifiedVersion
                )
            ),
            (Self::Code128(lhs), Self::Code128(rhs)) => lhs == rhs,
            _ => false,
        }
    }
}

impl Eq for BarcodeError {}

/// Supported barcode symbologies.
///
/// This enum is `#[non_exhaustive]` so that future symbologies (EAN-13,
/// `DataMatrix`, PDF417, …) can be added without breaking downstream `match`
/// statements. Pattern matches against this type must include a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum BarcodeSymbology {
    /// 2D QR code matrix.
    Qr,
    /// 1D Code128 barcode.
    Code128,
}

/// A barcode data source.
///
/// Encodes module data once during construction; placement and rasterization
/// happen when the barcode is drawn on a canvas.
#[derive(Clone, PartialEq, Eq)]
pub struct BarcodeSource {
    symbology: BarcodeSymbology,
    matrix: BarcodeMatrix,
    /// Output extent, in units; see [`Self::set_size`].
    size: u32,
}

/// Barcode module data, one bit per module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarcodeMatrix {
    /// Matrix width in modules.
    pub width: u32,
    /// Matrix height in modules.
    ///
    /// Two-dimensional symbologies use their encoded row count. Linear
    /// symbologies use one row because bar height is a rendering concern.
    pub height: u32,
    /// Packed matrix data - each u32 contains 32 modules as bits
    /// Bit 0 of word 0 = module (0,0), bit 1 = module (1,0), etc.
    /// 1 = dark module, 0 = light module
    pub packed_data: Vec<u32>,
}

impl BarcodeMatrix {
    /// Returns whether the module at `(x, y)` is dark.
    ///
    /// # Panics
    ///
    /// Panics when `(x, y)` lies outside the matrix.
    #[must_use]
    pub fn is_dark(&self, x: u32, y: u32) -> bool {
        assert!(
            x < self.width && y < self.height,
            "module ({x}, {y}) is outside a {}x{} barcode matrix",
            self.width,
            self.height
        );
        let index = (y * self.width + x) as usize;
        (self.packed_data[index / 32] >> (index % 32)) & 1 == 1
    }
}

impl fmt::Debug for BarcodeSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BarcodeSource")
            .field("symbology", &self.symbology)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl BarcodeSource {
    /// Creates a new barcode source for `symbology` from `content`.
    ///
    /// # Errors
    ///
    /// Returns [`BarcodeError::Qr`] when QR encoding exceeds capacity, or
    /// [`BarcodeError::Code128`] when `content` contains characters Code128
    /// cannot represent or is too short to encode.
    pub fn new(symbology: BarcodeSymbology, content: impl Into<Str>) -> Result<Self, BarcodeError> {
        let content = content.into();
        Self::encode(symbology, content.as_ref())
    }

    fn encode(symbology: BarcodeSymbology, content: &str) -> Result<Self, BarcodeError> {
        let matrix = match symbology {
            BarcodeSymbology::Qr => Self::generate_qr_matrix(content)?,
            BarcodeSymbology::Code128 => Self::generate_code128_matrix(content)?,
        };
        Ok(Self {
            symbology,
            matrix,
            size: 256,
        })
    }

    /// Sets the output extent, in units.
    ///
    /// This is the size the barcode *is* when nothing else decides: the
    /// canvas' intrinsic size, which layout reads through [`Self::output_size`].
    pub const fn set_size(&mut self, size: u32) {
        self.size = size;
    }

    /// Returns the output extent set by [`Self::set_size`].
    #[must_use]
    pub const fn size(&self) -> u32 {
        self.size
    }

    /// Returns source symbology.
    #[must_use]
    pub const fn symbology(&self) -> BarcodeSymbology {
        self.symbology
    }

    /// Returns quiet-zone width in modules.
    #[must_use]
    pub const fn quiet_zone(&self) -> u32 {
        match self.symbology {
            BarcodeSymbology::Qr => 4,
            BarcodeSymbology::Code128 => 10,
        }
    }

    pub(crate) const fn vertical_quiet_zone(&self) -> u32 {
        match self.symbology {
            BarcodeSymbology::Qr => self.quiet_zone(),
            BarcodeSymbology::Code128 => 0,
        }
    }

    pub(crate) const fn preserves_square_modules(&self) -> bool {
        match self.symbology {
            BarcodeSymbology::Qr => true,
            BarcodeSymbology::Code128 => false,
        }
    }

    /// Returns the encoded matrix.
    ///
    /// Visible only inside the barcode crate; external code should obtain a
    /// rendered barcode through [`crate::Barcode`] or [`crate::BarcodeRenderer`]
    /// rather than poking at the cached matrix.
    ///
    pub(crate) const fn matrix(&self) -> &BarcodeMatrix {
        &self.matrix
    }

    fn generate_qr_matrix(content: &str) -> Result<BarcodeMatrix, BarcodeError> {
        let qr = fast_qr::QRBuilder::new(content.as_bytes())
            .build()
            .map_err(BarcodeError::Qr)?;

        let dimension = u32::try_from(qr.size)
            .expect("BarcodeSource::generate_qr_matrix: QR size must fit into u32");
        let total_modules = (dimension * dimension) as usize;
        let num_words = total_modules.div_ceil(32);
        let mut packed_data = vec![0u32; num_words];

        for y in 0..dimension {
            for x in 0..dimension {
                let linear_idx = (y * dimension + x) as usize;
                if qr
                    .data
                    .as_slice()
                    .get(linear_idx)
                    .is_some_and(|m| m.value())
                {
                    let word_idx = linear_idx / 32;
                    let bit_idx = linear_idx % 32;
                    packed_data[word_idx] |= 1u32 << bit_idx;
                }
            }
        }

        Ok(BarcodeMatrix {
            width: dimension,
            height: dimension,
            packed_data,
        })
    }

    /// The size this barcode is, in units: the extent [`Self::size`] asks for,
    /// floored at one unit per module (quiet zone included) so no module can
    /// collapse.
    ///
    /// A QR code is that extent on both sides. A Code128 symbol is its bar
    /// count wide, floored at the extent, and the extent tall — the symbology
    /// fixes no bar height, so the configured extent is the one there is.
    /// The barcode's canvas reports exactly this, in points, as its intrinsic
    /// size.
    #[must_use]
    pub fn output_size(&self) -> (u32, u32) {
        let quiet_zone = self.quiet_zone();
        let configured_size = self.size;
        let matrix = self.matrix();
        match self.symbology {
            BarcodeSymbology::Qr => {
                let extent = matrix.width + quiet_zone * 2;
                let target_size = configured_size.max(extent);
                (target_size, target_size)
            }
            BarcodeSymbology::Code128 => {
                let width = configured_size.max(matrix.width + quiet_zone * 2);
                (width, configured_size)
            }
        }
    }

    fn generate_code128_matrix(content: &str) -> Result<BarcodeMatrix, BarcodeError> {
        // Barcoders requires an explicit start charset marker; default to charset B.
        let payload = match content.chars().next() {
            Some('À' | 'Ɓ' | 'Ć') => content.to_string(),
            _ => format!("Ɓ{content}"),
        };
        let encoded = Code128::new(payload)
            .map_err(BarcodeError::Code128)?
            .encode();
        assert!(!encoded.is_empty(), "Code128 encoder returned no modules");

        let width = u32::try_from(encoded.len())
            .expect("BarcodeSource::generate_code128_matrix: encoded length must fit into u32");
        let mut packed_data = vec![0u32; encoded.len().div_ceil(32)];

        for (linear_idx, module) in encoded.into_iter().enumerate() {
            if module == 1 {
                let word_idx = linear_idx / 32;
                let bit_idx = linear_idx % 32;
                packed_data[word_idx] |= 1u32 << bit_idx;
            }
        }

        Ok(BarcodeMatrix {
            width,
            height: 1,
            packed_data,
        })
    }
}

nami::impl_constant!(BarcodeSource);

#[derive(Clone, PartialEq, Eq)]
struct EncodedBarcode {
    source: Option<BarcodeSource>,
    error: Option<BarcodeError>,
}

/// Live source and error signals derived from a reactive barcode payload.
pub struct ReactiveBarcode {
    pub source: Computed<Option<BarcodeSource>>,
    pub error: Computed<Option<BarcodeError>>,
}

fn report_contract_violation(symbology: BarcodeSymbology, error: &BarcodeError) {
    contract_violation!("barcode content cannot be encoded for {symbology:?}: {error}");
}

/// Encodes a barcode whose payload follows `content`, keeping the last valid
/// matrix whenever a subsequent value cannot be encoded.
#[must_use]
pub fn reactive_encoding(symbology: BarcodeSymbology, content: &Computed<Str>) -> ReactiveBarcode {
    reactive_encoding_with(symbology, content, report_contract_violation)
}

pub fn reactive_encoding_with(
    symbology: BarcodeSymbology,
    content: &Computed<Str>,
    on_error: impl Fn(BarcodeSymbology, &BarcodeError) + 'static,
) -> ReactiveBarcode {
    let state =
        content.scan(
            None::<BarcodeSource>,
            move |last_valid, value| match BarcodeSource::encode(symbology, value.as_ref()) {
                Ok(source) => {
                    *last_valid = Some(source.clone());
                    EncodedBarcode {
                        source: Some(source),
                        error: None,
                    }
                }
                Err(error) => {
                    on_error(symbology, &error);
                    EncodedBarcode {
                        source: last_valid.clone(),
                        error: Some(error),
                    }
                }
            },
        );
    let source = state.map(|encoded| encoded.source).distinct().computed();
    let error = state.map(|encoded| encoded.error).distinct().computed();
    ReactiveBarcode { source, error }
}

/// Rasterizing a barcode into a standalone image.
///
/// This is the one part of the crate that needs a GPU device: everything else
/// draws on a canvas, which the renderer around it rasterizes.
#[cfg(feature = "gpu")]
impl BarcodeSource {
    /// Renders this barcode at its [`Self::output_size`] through `renderer`:
    /// black modules on a white background, recorded as a
    /// [`Drawing`](waterui_graphics::canvas::Drawing) by the geometry the
    /// barcode's canvas draws.
    ///
    /// # Panics
    ///
    /// Panics when the output dimensions are degenerate or the offscreen
    /// render fails.
    #[must_use]
    pub fn generate(
        &self,
        renderer: &waterui_graphics::OffscreenRenderer<waterui_graphics::gpu::Gpu>,
    ) -> waterui_graphics::OffscreenImage {
        let (width, height) = self.output_size();
        let size = waterui_graphics::OffscreenSize::try_from_pixels(width, height)
            .expect("BarcodeSource::generate: dimensions must be non-zero");
        renderer
            .render_drawing(&crate::draw::barcode_drawing(self), size)
            .expect("BarcodeSource::generate: GPU offscreen render should succeed")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The configured extent is the size on both sides, floored at the module
    /// grid with its quiet zone so no module can collapse.
    #[test]
    fn a_qr_code_is_its_extent_squared_floored_at_its_modules() {
        let mut source = BarcodeSource::new(BarcodeSymbology::Qr, "https://waterui.dev")
            .expect("static payload must encode");
        assert_eq!(source.output_size(), (256, 256));

        let modules = source.matrix().width + source.quiet_zone() * 2;
        source.set_size(1);
        assert_eq!(source.output_size(), (modules, modules));
    }

    /// Code128 fixes no bar height, so the extent is the height and the bar
    /// count is the width, each floored where a floor exists.
    #[test]
    fn a_code128_is_its_bars_wide_and_its_extent_tall() {
        let mut source = BarcodeSource::new(BarcodeSymbology::Code128, "HELLO-WATERUI")
            .expect("static payload must encode");
        let bars = source.matrix().width + source.quiet_zone() * 2;
        assert!(
            bars < 256,
            "the fixture must be narrower than the default extent"
        );
        assert_eq!(source.output_size(), (256, 256));

        source.set_size(40);
        assert_eq!(source.output_size(), (bars, 40));
    }

    #[test]
    fn code128_matrix_stores_one_row_of_modules() {
        let source = BarcodeSource::new(BarcodeSymbology::Code128, "HELLO-WATERUI-128")
            .expect("static test payload must encode");
        let matrix = source.matrix();

        assert_eq!(matrix.height, 1);
        assert_eq!(matrix.packed_data.len(), matrix.width.div_ceil(32) as usize);
    }

    #[test]
    fn qr_matrix_remains_square() {
        let source = BarcodeSource::new(BarcodeSymbology::Qr, "https://waterui.dev")
            .expect("static test payload must encode");
        let matrix = source.matrix();

        assert_eq!(matrix.width, matrix.height);
        assert_eq!(
            matrix.packed_data.len(),
            (matrix.width * matrix.height).div_ceil(32) as usize
        );
    }
}
