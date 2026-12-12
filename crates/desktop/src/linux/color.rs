//! Conversion from the color spaces used by iTerm palettes to sRGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSpace {
    Srgb,
    GenericRgb,
    DisplayP3,
    DeviceRgb,
}

pub fn to_srgb(space: ColorSpace, rgb: [f64; 3]) -> Result<[f64; 3], String> {
    if !rgb.iter().all(|c| c.is_finite()) {
        return Err("color components must be finite".into());
    }
    let rgb = rgb.map(|c| c.clamp(0., 1.));
    let linear = |v: f64| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let encode = |v: f64| {
        if v <= 0.0031308 {
            12.92 * v.max(0.)
        } else {
            1.055 * v.min(1.).powf(1. / 2.4) - 0.055
        }
    };
    let converted = match space {
        ColorSpace::DisplayP3 => {
            let [r, g, b] = rgb.map(linear);
            [
                1.22494 * r - 0.22494 * g,
                -0.042057 * r + 1.042057 * g,
                -0.019638 * r - 0.078636 * g + 1.098274 * b,
            ]
        }
        // D50 colorants from Generic RGB Profile.icc transformed by the
        // inverse of the sRGB profile's colorants. Its TRC is 0x01cd.
        ColorSpace::GenericRgb => {
            let [r, g, b] = rgb.map(|v| v.powf(461. / 256.));
            [
                1.02525212 * r - 0.02656177 * g + 0.00130063 * b,
                0.01940787 * r + 0.94804288 * g + 0.03259330 * b,
                -0.00176292 * r - 0.00143645 * g + 1.00321492 * b,
            ]
        }
        _ => return Ok(rgb),
    };
    Ok(converted.map(encode))
}
