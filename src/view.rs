use crate::draw::{Ink, ResolvedFill, filled_canvas, inked_canvas, resolve_color};
use crate::qr::reactive_encoding;
use crate::{BarcodeError, BarcodeSource, BarcodeSymbology};
use core::fmt;
use nami::{Computed, SignalExt as _, signal::IntoSignal};
use waterui_accessibility::{AccessibilityLabel, AccessibilityRole};
use waterui_core::{AnyView, Environment, Str, View, layout::UnitPoint, metadata::Metadata};
use waterui_graphics::color::Color;

/// Fill style for dark barcode modules.
///
/// Colors are kept as the unresolved [`Color`] type so that barcode views
/// participate in the same theme/HDR resolution flow as the rest of the
/// component library. The renderer observes those resolved colors for its
/// entire lifetime.
#[derive(Clone, Debug)]
pub enum BarcodeFill {
    /// Solid color fill.
    Solid(Computed<Color>),
    /// Linear gradient fill in normalized barcode-space coordinates.
    LinearGradient {
        /// Gradient start color.
        start_color: Computed<Color>,
        /// Gradient end color.
        end_color: Computed<Color>,
        /// Normalized gradient start point in barcode space.
        start_point: UnitPoint,
        /// Normalized gradient end point in barcode space.
        end_point: UnitPoint,
    },
}

impl BarcodeFill {
    /// Creates a reactive solid module fill.
    #[must_use]
    pub fn solid(color: impl IntoSignal<Color>) -> Self {
        Self::Solid(color.into_computed())
    }

    /// Creates a reactive linear-gradient module fill.
    #[must_use]
    pub fn linear_gradient(
        start_color: impl IntoSignal<Color>,
        end_color: impl IntoSignal<Color>,
        start_point: impl Into<UnitPoint>,
        end_point: impl Into<UnitPoint>,
    ) -> Self {
        Self::LinearGradient {
            start_color: start_color.into_computed(),
            end_color: end_color.into_computed(),
            start_point: start_point.into(),
            end_point: end_point.into(),
        }
    }
}

impl Default for BarcodeFill {
    fn default() -> Self {
        Self::solid(Color::from(waterui_graphics::color::Srgb::BLACK))
    }
}

fn default_light_color() -> Computed<Color> {
    Computed::constant(Color::from(waterui_graphics::color::Srgb::WHITE))
}

fn barcode_label(symbology: BarcodeSymbology, content: &Computed<Str>) -> AccessibilityLabel {
    let kind = match symbology {
        BarcodeSymbology::Qr => "QR code",
        BarcodeSymbology::Code128 => "Code 128 barcode",
    };
    AccessibilityLabel::new(content.map(move |content| Str::from(format!("{kind}: {content}"))))
}

fn apply_barcode_semantics(
    env: &Environment,
    symbology: BarcodeSymbology,
    content: &Computed<Str>,
    view: impl View,
) -> AnyView {
    let mut view = AnyView::new(view);
    if env.get::<AccessibilityRole>().is_none() {
        view = AnyView::new(Metadata::new(view, AccessibilityRole::Image));
    }
    if env.get::<AccessibilityLabel>().is_none() {
        view = AnyView::new(Metadata::new(view, barcode_label(symbology, content)));
    }
    view
}

/// A view that renders a barcode.
///
/// `Barcode` draws QR and linear barcodes as vector geometry on a `Canvas`,
/// so whichever renderer draws the screen around it draws the symbol.
///
/// # Example
///
/// ```rust
/// use waterui_barcode::{Barcode, BarcodeSymbology};
///
/// Barcode::new(BarcodeSymbology::Qr, "https://waterui.dev");
/// Barcode::new(BarcodeSymbology::Code128, "HELLO-WATERUI");
/// ```
#[derive(Clone, Debug)]
pub struct Barcode {
    symbology: BarcodeSymbology,
    content: Computed<Str>,
    source: Computed<Option<BarcodeSource>>,
    error: Computed<Option<BarcodeError>>,
    fill: BarcodeFill,
    light_color: Computed<Color>,
}

/// Barcode view whose dark modules are filled by an [`Ink`].
pub struct BarcodeSceneFill<I: Ink> {
    symbology: BarcodeSymbology,
    content: Computed<Str>,
    source: Computed<Option<BarcodeSource>>,
    error: Computed<Option<BarcodeError>>,
    ink: I,
    light_color: Computed<Color>,
}

impl<I: Ink> fmt::Debug for BarcodeSceneFill<I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BarcodeSceneFill").finish_non_exhaustive()
    }
}

impl Barcode {
    /// Creates a barcode view for `symbology`.
    ///
    /// Content is a signal: a rotating token, live pairing URL, or changing
    /// order id re-encodes the matrix in place without rebuilding the view.
    ///
    /// In debug builds, an unencodable value reports a contract violation and
    /// panics. In release builds, it logs an error, keeps drawing the last
    /// valid matrix, and surfaces the failure through [`Self::error`].
    /// Pre-validate runtime user input with [`BarcodeSource::new`].
    ///
    /// [`BarcodeSource::new`]: crate::BarcodeSource::new
    pub fn new(symbology: BarcodeSymbology, content: impl IntoSignal<Str>) -> Self {
        let content = content.into_computed();
        let encoded = reactive_encoding(symbology, &content);
        Self {
            symbology,
            content,
            source: encoded.source,
            error: encoded.error,
            fill: BarcodeFill::default(),
            light_color: default_light_color(),
        }
    }

    #[cfg(test)]
    pub(crate) fn new_with_error_reporter(
        symbology: BarcodeSymbology,
        content: impl IntoSignal<Str>,
        on_error: impl Fn(BarcodeSymbology, &BarcodeError) + 'static,
    ) -> Self {
        let content = content.into_computed();
        let encoded = crate::qr::reactive_encoding_with(symbology, &content, on_error);
        Self {
            symbology,
            content,
            source: encoded.source,
            error: encoded.error,
            fill: BarcodeFill::default(),
            light_color: default_light_color(),
        }
    }

    /// Returns a signal carrying the latest encoding error, or `None` when the
    /// current content encoded cleanly.
    ///
    /// In release builds, when a signal emits an unencodable value, this signal
    /// updates to `Some(...)` while the view keeps drawing the last valid
    /// matrix.
    #[must_use]
    pub fn error(&self) -> Computed<Option<BarcodeError>> {
        self.error.clone()
    }

    /// Sets a solid dark module color.
    #[must_use]
    pub fn dark_color(mut self, color: impl IntoSignal<Color>) -> Self {
        self.fill = BarcodeFill::solid(color);
        self
    }

    /// Sets a linear gradient fill for dark modules.
    ///
    /// Gradient coordinates are normalized to the barcode square via
    /// [`UnitPoint`]: `UnitPoint::TOP_LEADING` = top-left,
    /// `UnitPoint::BOTTOM_TRAILING` = bottom-right.
    #[must_use]
    pub fn linear_gradient(
        mut self,
        start_color: impl IntoSignal<Color>,
        end_color: impl IntoSignal<Color>,
        start_point: impl Into<UnitPoint>,
        end_point: impl Into<UnitPoint>,
    ) -> Self {
        self.fill = BarcodeFill::linear_gradient(start_color, end_color, start_point, end_point);
        self
    }

    /// Sets the light module/background color.
    #[must_use]
    pub fn light_color(mut self, color: impl IntoSignal<Color>) -> Self {
        self.light_color = color.into_computed();
        self
    }

    /// Fills dark modules with arbitrary canvas content.
    ///
    /// `ink` is a [`Drawing`](waterui_graphics::canvas::Drawing) or a closure
    /// drawing on the barcode's canvas; it draws across the whole box and is
    /// clipped to the dark modules.
    #[must_use]
    pub fn fill_scene<I: Ink>(self, ink: I) -> BarcodeSceneFill<I> {
        BarcodeSceneFill {
            symbology: self.symbology,
            content: self.content,
            source: self.source,
            error: self.error,
            ink,
            light_color: self.light_color,
        }
    }
}

impl<I: Ink> BarcodeSceneFill<I> {
    /// Returns a signal carrying the latest encoding error, or `None` when the
    /// current content encoded cleanly.
    #[must_use]
    pub fn error(&self) -> Computed<Option<BarcodeError>> {
        self.error.clone()
    }

    /// Sets light module/background color for the masked barcode output.
    #[must_use]
    pub fn light_color(mut self, color: impl IntoSignal<Color>) -> Self {
        self.light_color = color.into_computed();
        self
    }
}

impl View for Barcode {
    fn body(self, env: &Environment) -> impl View {
        let Self {
            symbology,
            content,
            source,
            error: _,
            fill,
            light_color,
        } = self;
        let canvas = filled_canvas(
            source,
            resolve_color(light_color, env),
            ResolvedFill::new(fill, env),
        );
        apply_barcode_semantics(env, symbology, &content, canvas)
    }
}

impl<I: Ink> View for BarcodeSceneFill<I> {
    fn body(self, env: &Environment) -> impl View {
        let canvas = inked_canvas(self.source, resolve_color(self.light_color, env), self.ink);
        apply_barcode_semantics(env, self.symbology, &self.content, canvas)
    }
}

/// Free-function entry point for a barcode view.
///
/// See [`Barcode::new`] for content and error-reporting semantics.
#[must_use]
pub fn barcode(symbology: BarcodeSymbology, content: impl IntoSignal<Str>) -> Barcode {
    Barcode::new(symbology, content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::Cell;
    use std::{cell::RefCell, rc::Rc};
    use waterui_core::{Binding, Signal as _};

    fn assert_retains_last_valid_matrix_and_reports_error(
        symbology: BarcodeSymbology,
        initial: &str,
        invalid: &str,
        recovery: &str,
        is_expected_error: impl Fn(&BarcodeError) -> bool,
    ) {
        let content = Binding::container(Str::from(initial.to_owned()));
        let violations = Rc::new(Cell::new(0usize));
        let counter = violations.clone();
        let view = Barcode::new_with_error_reporter(symbology, content.clone(), move |_, _| {
            counter.set(counter.get() + 1);
        });
        let error = view.error();
        let source = view.source;

        let initial_source = source
            .snapshot()
            .expect("initial valid payload must produce a matrix");
        assert_eq!(error.snapshot(), None);
        assert_eq!(violations.get(), 0);

        let observed_errors = Rc::new(RefCell::new(Vec::new()));
        let log = observed_errors.clone();
        let _guard = error.watch(move |ctx| log.borrow_mut().push(ctx.into_value()));

        content.set(Str::from(invalid.to_owned()));
        assert_eq!(violations.get(), 1);
        let current_error = error
            .snapshot()
            .expect("unencodable payload must be exposed via error()");
        assert!(
            is_expected_error(&current_error),
            "unexpected {current_error:?}"
        );
        assert_eq!(
            source.snapshot().as_ref(),
            Some(&initial_source),
            "last valid matrix must remain active after an unencodable update"
        );

        content.set(Str::from(recovery.to_owned()));
        assert_eq!(error.snapshot(), None);
        let recovered_source = source
            .snapshot()
            .expect("valid recovery payload must produce a matrix");
        assert_ne!(recovered_source, initial_source);

        // Changing between two valid payloads must not re-notify error().
        content.set(Str::from(initial.to_owned()));
        assert_eq!(observed_errors.borrow().len(), 2);
        assert!(observed_errors.borrow()[0].is_some());
        assert_eq!(observed_errors.borrow()[1], None);
    }

    #[test]
    fn code128_retains_last_valid_matrix_and_exposes_error() {
        assert_retains_last_valid_matrix_and_reports_error(
            BarcodeSymbology::Code128,
            "ORDER-42",
            "café",
            "ORDER-43",
            |err| matches!(err, BarcodeError::Code128(_)),
        );
    }

    #[test]
    fn qr_retains_last_valid_matrix_and_exposes_error() {
        let oversized = "x".repeat(4000);
        assert_retains_last_valid_matrix_and_reports_error(
            BarcodeSymbology::Qr,
            "https://waterui.dev",
            &oversized,
            "https://waterui.dev/next",
            |err| matches!(err, BarcodeError::Qr(_)),
        );
    }

    #[test]
    fn initial_unencodable_value_has_no_matrix_until_valid() {
        for (symbology, invalid, valid) in [
            (BarcodeSymbology::Code128, "€", "ORDER-1"),
            (BarcodeSymbology::Qr, &"x".repeat(4000), "OK"),
        ] {
            let content = Binding::container(Str::from(invalid.to_owned()));
            let view = Barcode::new_with_error_reporter(symbology, content.clone(), |_, _| {});
            let error = view.error();
            let source = view.source;

            assert!(source.snapshot().is_none());
            assert!(error.snapshot().is_some());

            content.set(Str::from(valid.to_owned()));
            assert!(source.snapshot().is_some());
            assert_eq!(error.snapshot(), None);
        }
    }

    #[test]
    fn scene_fill_preserves_error_signal() {
        let content = Binding::container(Str::from_static("ORDER-42"));
        let view =
            Barcode::new_with_error_reporter(BarcodeSymbology::Code128, content.clone(), |_, _| {})
                .fill_scene(|_: &mut waterui_graphics::canvas::Cx| {});
        let error = view.error();
        assert_eq!(error.snapshot(), None);

        content.set(Str::from_static("café"));
        assert!(matches!(error.snapshot(), Some(BarcodeError::Code128(_))));
    }

    #[test]
    #[cfg_attr(
        debug_assertions,
        should_panic(expected = "barcode content cannot be encoded")
    )]
    fn code128_unencodable_signal_reports_contract_violation() {
        let order = Binding::container(Str::from_static("ORDER-42"));
        let view = barcode(BarcodeSymbology::Code128, order.clone());
        let error = view.error();
        assert_eq!(error.snapshot(), None);

        order.set(Str::from_static("café"));
        assert!(matches!(error.snapshot(), Some(BarcodeError::Code128(_))));
    }

    #[test]
    #[cfg_attr(
        debug_assertions,
        should_panic(expected = "barcode content cannot be encoded")
    )]
    fn qr_unencodable_signal_reports_contract_violation() {
        let content = Binding::container(Str::from_static("https://waterui.dev"));
        let view = barcode(BarcodeSymbology::Qr, content.clone());
        let error = view.error();
        assert_eq!(error.snapshot(), None);

        content.set(Str::from("x".repeat(4000)));
        assert!(matches!(error.snapshot(), Some(BarcodeError::Qr(_))));
    }
}
