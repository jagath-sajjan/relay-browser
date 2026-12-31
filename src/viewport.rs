use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    pub fn validate(self) -> Result<Self, &'static str> {
        if (160..=4096).contains(&self.width) && (120..=4096).contains(&self.height) {
            Ok(self)
        } else {
            Err("Viewport range is 160 × 120 to 4096 × 4096")
        }
    }
}

pub const PRESETS: &[(&str, Size)] = &[
    (
        "Phone",
        Size {
            width: 390,
            height: 844,
        },
    ),
    (
        "Tablet",
        Size {
            width: 768,
            height: 1024,
        },
    ),
    (
        "Laptop",
        Size {
            width: 1280,
            height: 800,
        },
    ),
    (
        "Desktop",
        Size {
            width: 1440,
            height: 900,
        },
    ),
];

pub fn parse(input: &str) -> Result<Option<Size>, &'static str> {
    if input.eq_ignore_ascii_case("fit") {
        return Ok(None);
    }
    if let Some((_, size)) = PRESETS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(input))
    {
        return Ok(Some(*size));
    }
    let usage = "Use :viewport fit, phone, tablet, laptop, desktop or 390x844";
    let (width, height) = input
        .split_once(['x', 'X', '×'])
        .or_else(|| input.split_once(char::is_whitespace))
        .ok_or(usage)?;
    let number = |part: &str| {
        let part = part.trim();
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(usage);
        }
        part.parse().map_err(|_| usage)
    };
    Size {
        width: number(width)?,
        height: number(height)?,
    }
    .validate()
    .map(Some)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Area {
    pub fn fit(self, fixed: Option<Size>) -> (Self, f64) {
        let Some(Size { width, height }) = fixed else {
            return (self, 1.0);
        };
        let (w, h) = (f64::from(width), f64::from(height));
        let limit = (f64::from(self.width) / w)
            .min(f64::from(self.height) / h)
            .min(1.0);
        let mut zoom = limit;
        // WebKit truncates and other engines round. Keep both axes in the shared interval.
        if limit < 1.0 {
            let longest = w.max(h);
            let shortest = w.min(h);
            let max_pixels = (limit * longest).floor() as u32;
            for pixels in (max_pixels.saturating_sub(96).max(1)..=max_pixels).rev() {
                let major = f64::from(pixels);
                let scaled = major * shortest / longest;
                for minor in [scaled.floor(), scaled.ceil()] {
                    let upper = (major / longest).min(minor / shortest);
                    let lower = (major / (longest + 0.47)).max(minor / (shortest + 0.47));
                    if upper - lower > 0.000001 && minor <= (shortest * limit).ceil() {
                        zoom = upper - (upper - lower).min(0.00001) / 2.0;
                        break;
                    }
                }
                if zoom != limit {
                    break;
                }
            }
        }
        let width = (w * zoom).round() as u32;
        let height = (h * zoom).round() as u32;
        let rect = Self {
            x: self.x + (self.width - width) / 2,
            y: self.y + (self.height - height) / 2,
            width,
            height,
        };
        (rect, zoom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_limits_and_custom_sizes() {
        for text in ["390x844", "390 × 844", "390 844", "phone"] {
            assert_eq!(parse(text), Ok(Some(PRESETS[0].1)));
        }
        assert_eq!(parse("fit"), Ok(None));
        for input in [
            "90x90",
            "390x",
            "390xx844",
            "x390x844",
            "+390x844",
            "5000x400",
            "500 500 3",
            "-3x4",
            "1920x999999999999999999",
        ] {
            assert!(parse(input).is_err());
        }
    }

    #[test]
    fn placement_is_centered_and_reversible() {
        for (width, height) in [(668, 316), (1202, 600), (925, 718), (2200, 1100)] {
            let area = Area {
                x: 7,
                y: 59,
                width,
                height,
            };
            assert_eq!(area.fit(None), (area, 1.0));
            for requested in PRESETS.iter().map(|p| p.1).chain([Size {
                width: 391,
                height: 845,
            }]) {
                let (placed, zoom) = area.fit(Some(requested));
                assert!(placed.width <= width && placed.height <= height);
                assert!((placed.x - area.x) * 2 + placed.width >= width - 1);
                assert!((placed.y - area.y) * 2 + placed.height >= height - 1);
                assert_eq!(
                    (f64::from(placed.width) / zoom).round() as u32,
                    requested.width
                );
                assert_eq!(
                    (f64::from(placed.height) / zoom).round() as u32,
                    requested.height
                );
            }
        }
    }
}
