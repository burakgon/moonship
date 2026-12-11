//! Color matching into sRGB through CoreGraphics and ColorSync.

use crate::cf::Cf;
use crate::frameworks::os;

/// `kCGRenderingIntentDefault` from `<CoreGraphics/CGColorSpace.h>`.
const RENDERING_INTENT_DEFAULT: i32 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSpace {
    Srgb,
    GenericRgb,
    DisplayP3,
    DeviceRgb,
}

/// The color in sRGB, components 0 to 1, as macOS's ColorSync matches it.
pub fn to_srgb(space: ColorSpace, rgb: [f64; 3]) -> Result<[f64; 3], String> {
    if !rgb.iter().all(|c| c.is_finite()) {
        return Err("color components must be finite".into());
    }
    let os = os()?;
    let components = [rgb[0], rgb[1], rgb[2], 1.0];
    // SAFETY: each Create/Copy function returns an owned Core Foundation
    // object, wrapped in `Cf` at once so every path releases it; `components`
    // has four channels (R, G, B, alpha) as an RGB space expects, and the
    // returned component pointer is read only within its reported count while
    // `matched` stays alive.
    unsafe {
        let source = match space {
            ColorSpace::Srgb => (os.cg.CGColorSpaceCreateWithName)(os.cg.kCGColorSpaceSRGB),
            ColorSpace::GenericRgb => (os.cg.CGColorSpaceCreateWithName)(os.cg.kCGColorSpaceGenericRGB),
            ColorSpace::DisplayP3 => (os.cg.CGColorSpaceCreateWithName)(os.cg.kCGColorSpaceDisplayP3),
            ColorSpace::DeviceRgb => (os.cg.CGColorSpaceCreateDeviceRGB)(),
        };
        let source = Cf::take(source).ok_or("cannot make source color space")?;
        let target = Cf::take((os.cg.CGColorSpaceCreateWithName)(os.cg.kCGColorSpaceSRGB)).ok_or("no sRGB color space")?;
        let color = Cf::take((os.cg.CGColorCreate)(source.as_ptr(), components.as_ptr())).ok_or("cannot make color")?;
        let matched = Cf::take((os.cg.CGColorCreateCopyByMatchingToColorSpace)(
            target.as_ptr(),
            RENDERING_INTENT_DEFAULT,
            color.as_ptr(),
            std::ptr::null(),
        ))
        .ok_or("cannot match color to sRGB")?;
        let count = (os.cg.CGColorGetNumberOfComponents)(matched.as_ptr());
        let ptr = (os.cg.CGColorGetComponents)(matched.as_ptr());
        if ptr.is_null() || count < 3 {
            return Err("matched color has no RGB components".into());
        }
        let values = std::slice::from_raw_parts(ptr, count);
        Ok([values[0], values[1], values[2]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(got: [f64; 3], want: [f64; 3]) {
        for i in 0..3 {
            assert!(
                (got[i] - want[i]).abs() <= 1e-6,
                "component {i}: got {}, want {} (got={got:?}, want={want:?})",
                got[i],
                want[i]
            );
        }
    }

    // Expected values below come from Apple's NSColor(colorSpace:components:count:)
    // followed by usingColorSpace(.sRGB), computed once with `xcrun swift`.

    #[test]
    fn srgb_is_identity_within_unit_range() {
        let cases = [
            ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
            ([1.0, 1.0, 1.0], [1.0, 1.0, 1.0]),
            ([0.5, 0.25, 0.75], [0.5, 0.25, 0.75]),
            ([0.12, 0.34, 0.56], [0.12, 0.34, 0.56]),
            ([0.9, 0.8, 0.1], [0.9, 0.8, 0.1]),
        ];
        for (input, want) in cases {
            assert_close(to_srgb(ColorSpace::Srgb, input).unwrap(), want);
        }
    }

    #[test]
    fn generic_rgb_matches_nscolor_conversion_to_srgb() {
        let cases = [
            ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
            ([1.0, 1.0, 1.0], [1.0, 0.9999999404, 1.0]),
            ([0.5, 0.25, 0.75], [0.5775876641, 0.3544816375, 0.7960142493]),
            ([0.12, 0.34, 0.56], [0.1482712924, 0.4207578599, 0.6286687255]),
            ([0.9, 0.8, 0.1], [0.9213811755, 0.8272119164, 0.1203808114]),
            ([1.0, 0.0, 0.0], [1.0, 0.1491003036, 0.0]),
            ([0.0, 1.0, 0.0], [0.0, 0.9767891765, 0.0]),
            ([0.0, 0.0, 1.0], [0.0168418996, 0.1983414590, 1.0]),
        ];
        for (input, want) in cases {
            assert_close(to_srgb(ColorSpace::GenericRgb, input).unwrap(), want);
        }
    }

    #[test]
    fn display_p3_matches_nscolor_conversion_to_srgb() {
        let cases = [
            ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
            ([1.0, 1.0, 1.0], [0.9999999404, 1.0, 1.0]),
            ([0.5, 0.25, 0.75], [0.5378292799, 0.2321437299, 0.7770469785]),
            ([0.12, 0.34, 0.56], [0.0, 0.3458909392, 0.5776109695]),
            ([0.9, 0.8, 0.1], [0.9205715060, 0.7954161763, 0.0]),
            ([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            ([0.0, 1.0, 0.0], [0.0, 1.0, 0.0]),
            ([0.0, 0.0, 1.0], [0.0, 0.0002773232, 1.0]),
        ];
        for (input, want) in cases {
            assert_close(to_srgb(ColorSpace::DisplayP3, input).unwrap(), want);
        }
    }

    #[test]
    fn device_rgb_matches_nscolor_conversion_to_srgb() {
        let cases = [
            ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
            ([1.0, 1.0, 1.0], [1.0, 1.0, 1.0]),
            ([0.5, 0.25, 0.75], [0.5, 0.25, 0.75]),
            ([0.12, 0.34, 0.56], [0.12, 0.34, 0.56]),
            ([0.9, 0.8, 0.1], [0.9, 0.8, 0.1]),
        ];
        for (input, want) in cases {
            assert_close(to_srgb(ColorSpace::DeviceRgb, input).unwrap(), want);
        }
    }

    #[test]
    fn out_of_range_is_clamped_and_non_finite_fails() {
        assert_close(to_srgb(ColorSpace::Srgb, [-0.2, 0.5, 1.3]).unwrap(), [0.0, 0.5, 1.0]);
        assert!(to_srgb(ColorSpace::Srgb, [f64::NAN, 0.0, 0.0]).is_err());
        assert!(to_srgb(ColorSpace::DisplayP3, [0.0, f64::INFINITY, 0.0]).is_err());
        assert!(to_srgb(ColorSpace::GenericRgb, [0.0, 0.0, f64::NEG_INFINITY]).is_err());
    }
}
