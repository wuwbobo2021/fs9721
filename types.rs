use core::fmt::{self};

/// Parsing result of the packet.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Measurement {
    pub(crate) digit_val: DigitsValue,
    pub(crate) unit_exponent: i8, // the exponent that should be applied to `digit_val`
    pub(crate) unit: Unit,        // measurement type
    pub(crate) flags: Flags,      // extra status flags
}

/// Represents the numeric value as shown on the DMM display, not including units like 'm', 'k', 'M'.
/// This may be `None` ("O.L.").
///
/// - i16: Signed value of the 4 digits without the decimal point
/// - i8:  the negative exponent, also locating the decimal point
pub(crate) type DigitsValue = Option<(i16, i8)>;

impl Measurement {
    /// The numeric value after applying sign and multipliers.
    ///
    /// NOTE: currently "O.L." is represented by +/-`f32::INFINITY`.
    pub fn value(&self) -> f32 {
        let Some((signed_digits, decimal_exponent)) = self.digit_val else {
            let sign = if self.flags().is_minus { -1f32 } else { 1f32 };
            return sign * f32::INFINITY;
        };

        let mut value: f32 = signed_digits as f32;
        let exponent = decimal_exponent + self.unit_exponent;

        // Apply exponent: 10^exponent * value
        if exponent > 0 {
            for _ in 0..exponent {
                value *= 10f32;
            }
        } else if exponent < 0 {
            for _ in 0..exponent.abs() {
                value /= 10f32;
            }
        }
        value
    }

    /// Unit of the measurement.
    pub fn unit(&self) -> Unit {
        self.unit
    }

    /// Additional status flags.
    pub fn flags(&self) -> &Flags {
        &self.flags
    }
}

/// This is formatted according to the multimeter's display,
/// but status flags (except AC/DC) are not shown.
impl core::fmt::Display for Measurement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some((signed_digits, decimal_exponent)) = self.digit_val {
            if signed_digits >= 0 {
                write!(f, " ")?;
            } else {
                write!(f, "-")?;
            }

            let mut digits = [0u8; 4];
            let mut digits_val = signed_digits.unsigned_abs();
            for i in 0..4 {
                let (rem_digits, last_digit) = (digits_val / 10, digits_val % 10);
                digits[3 - i] = last_digit as u8;
                digits_val = rem_digits;
            }

            assert!((-3..=0).contains(&decimal_exponent));
            let i_before_dot = 3 + decimal_exponent;
            for (i, digit) in digits.iter().enumerate() {
                write!(f, "{digit}")?;
                if i == i_before_dot as usize {
                    write!(f, ".")?;
                }
            }
        } else {
            if !self.flags.is_minus {
                write!(f, " ")?;
            } else {
                write!(f, "-")?;
            }
            write!(f, "O.L. ")?;
        }
        let exponent_unit = match self.unit_exponent {
            -9 => " n",
            -6 => " u",
            -3 => " m",
            0 => "  ",
            3 => " k",
            6 => " M",
            _ => " ?",
        };
        let str_ac_dc = if self.flags.ac {
            " AC"
        } else if self.flags.dc {
            " DC"
        } else {
            ""
        };
        write!(f, "{exponent_unit}{}{str_ac_dc}", self.unit)
    }
}

/// Measurement quantity units supported by the parser.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Unit {
    Volt,
    Ampere,
    Ohm,
    Hertz,
    Farad,
    Percentage,
    Unknown,
}

impl core::fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let str_symbol = match self {
            Self::Volt => "V",
            Self::Ampere => "A",
            Self::Farad => "F",
            Self::Hertz => "Hz",
            Self::Percentage => "%",
            Self::Unknown => "?",
            Self::Ohm => "Ω",
        };
        write!(f, "{str_symbol}")
    }
}

/// Flags describing measurement metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Flags {
    pub ac: bool,
    pub dc: bool,
    pub is_minus: bool,
    pub autorange: bool,
    pub diode: bool,
    pub hold: bool,
    pub relative: bool,
    pub continuity_mode: bool,
    pub bat_low: bool,
}

/// Error returned by the parser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    Io(embedded_io::ErrorKind),
    InvalidLength,
    InvalidSyncNibble,
    InvalidDigit { index: usize, byte: u8 },
    Other(&'static str),
}

impl core::error::Error for ParseError {}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ParseError::*;
        match self {
            Io(kind) => write!(f, "I/O error: {kind:?}"),
            InvalidLength => write!(f, "Invalid packet length"),
            InvalidSyncNibble => write!(f, "Invalid sync nibble"),
            InvalidDigit { index, byte } => {
                write!(f, "Invalid digit byte at index {} (0x{:02x})", index, byte)
            }
            Other(msg) => write!(f, "{msg}"),
        }
    }
}
