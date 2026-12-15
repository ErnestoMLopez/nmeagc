/// Formatting style for latitude and longitude values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AngleStyle {
    /// Decimal degrees.
    Decimal,
    /// Degrees and decimal minutes.
    DegreesMinutes,
    /// Degrees, minutes, and decimal seconds.
    DegreesMinutesSeconds,
}

/// Formatting configuration for latitude and longitude values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LatLonFormat {
    style: AngleStyle,
    decimals: u8,
    hemispheres: bool,
}

impl LatLonFormat {
    /// Creates a formatter for the given style and number of decimal places.
    pub const fn new(style: AngleStyle, decimals: u8) -> Self {
        Self {
            style,
            decimals,
            hemispheres: true,
        }
    }

    /// Formats as degrees, minutes, and seconds with the given decimal places.
    pub const fn dms(seconds_decimals: u8) -> Self {
        Self::new(AngleStyle::DegreesMinutesSeconds, seconds_decimals)
    }

    /// Formats as degrees and decimal minutes with the given decimal places.
    pub const fn dm(minutes_decimals: u8) -> Self {
        Self::new(AngleStyle::DegreesMinutes, minutes_decimals)
    }

    /// Formats as decimal degrees with the given decimal places.
    pub const fn decimal(degrees_decimals: u8) -> Self {
        Self::new(AngleStyle::Decimal, degrees_decimals)
    }

    /// Selects whether to append `N`/`S` or `E`/`W` instead of a sign.
    pub const fn with_hemispheres(mut self, hemispheres: bool) -> Self {
        self.hemispheres = hemispheres;
        self
    }

    /// Formats a latitude [degrees].
    pub fn latitude(self, degrees: f64) -> String {
        self.format(degrees, 'N', 'S')
    }

    /// Formats a longitude [degrees].
    pub fn longitude(self, degrees: f64) -> String {
        self.format(degrees, 'E', 'W')
    }

    fn format(self, degrees: f64, positive: char, negative: char) -> String {
        let hemisphere = if degrees < 0.0 { negative } else { positive };
        let degrees = degrees.abs();
        let decimals = usize::from(self.decimals);

        let value = match self.style {
            AngleStyle::Decimal => format!("{degrees:.decimals$}°"),
            AngleStyle::DegreesMinutes => {
                let scale = 10_f64.powi(i32::from(self.decimals));
                let total_minutes = (degrees * 60.0 * scale).round() / scale;
                let whole_degrees = (total_minutes / 60.0).floor();
                let minutes = total_minutes - whole_degrees * 60.0;
                let whole_degrees = whole_degrees as i64;

                format!("{whole_degrees}° {minutes:.decimals$}'")
            }
            AngleStyle::DegreesMinutesSeconds => {
                let scale = 10_f64.powi(i32::from(self.decimals));
                let total_seconds = (degrees * 3600.0 * scale).round() / scale;
                let whole_degrees = (total_seconds / 3600.0).floor();
                let remainder = total_seconds - whole_degrees * 3600.0;
                let minutes = (remainder / 60.0).floor();
                let seconds = remainder - minutes * 60.0;
                let whole_degrees = whole_degrees as i64;
                let minutes = minutes as i64;

                format!("{whole_degrees}° {minutes}' {seconds:.decimals$}\"")
            }
        };

        if self.hemispheres {
            format!("{value} {hemisphere}")
        } else if hemisphere == negative {
            format!("-{value}")
        } else {
            value
        }
    }
}

impl Default for LatLonFormat {
    fn default() -> Self {
        Self::dms(2)
    }
}

/// Formats a latitude [degrees] using the default DMS style.
pub fn format_latitude(degrees: f64) -> String {
    LatLonFormat::default().latitude(degrees)
}

/// Formats a longitude [degrees] using the default DMS style.
pub fn format_longitude(degrees: f64) -> String {
    LatLonFormat::default().longitude(degrees)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_format_matches_the_previous_ui_output() {
        assert_eq!(
            LatLonFormat::default().latitude(53.361_336_666_7),
            "53° 21' 40.81\" N"
        );
        assert_eq!(
            LatLonFormat::default().longitude(-6.505_62),
            "6° 30' 20.23\" W"
        );
    }

    #[test]
    fn dms_rounding_carries_into_the_next_degree() {
        assert_eq!(LatLonFormat::dms(2).latitude(12.999_999), "13° 0' 0.00\" N");
    }

    #[test]
    fn decimal_format_can_use_hemispheres_or_signs() {
        assert_eq!(LatLonFormat::decimal(6).longitude(-6.505_62), "6.505620° W");
        assert_eq!(
            LatLonFormat::decimal(6)
                .with_hemispheres(false)
                .longitude(-6.505_62),
            "-6.505620°"
        );
    }

    #[test]
    fn dm_format_uses_decimal_minutes() {
        assert_eq!(
            LatLonFormat::dm(3).latitude(53.361_336_666_7),
            "53° 21.680' N"
        );
    }

    #[test]
    fn zero_uses_the_positive_hemisphere() {
        assert_eq!(LatLonFormat::default().latitude(0.0), "0° 0' 0.00\" N");
        assert_eq!(LatLonFormat::default().longitude(0.0), "0° 0' 0.00\" E");
    }
}
