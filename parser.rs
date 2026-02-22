use core::result::Result;
use embedded_io::Read;

use crate::types::{DigitsValue, Flags, Measurement, ParseError, Unit};

/// FS9721 protocol packet length in bytes.
pub const FS9721_PACKET_SIZE: usize = 14;

/// FS9721 measurement stream that wraps an `embedded_io::blocking::Read`.
pub struct Stream<R: Read> {
    reader: R,
    buf: [u8; FS9721_PACKET_SIZE],
    raw_flags: RawFlags,
}

impl<R: Read> Stream<R> {
    /// Wraps a reader of the serial Rx (connected to FS9721, 2400,8,n,1) into a measurement stream.
    ///
    /// Please use crate `embedded-io-adapters` with feature `std` for use with `std::io::Read`.
    pub fn new(reader: R) -> Self {
        Self {
            reader,
            buf: [0; FS9721_PACKET_SIZE],
            raw_flags: RawFlags::default(),
        }
    }

    /// Gets a mutable reference to the underlying reader.
    pub fn inner_mut(&mut self) -> &mut R {
        &mut self.reader
    }

    /// Gets a reference to the underlying reader.
    pub fn inner(&self) -> &R {
        &self.reader
    }

    /// Unwraps this `Stream<R>`, returning the underlying reader.
    pub fn into_inner(self) -> R {
        self.reader
    }

    /// Reads the next FS9721 packet and then parses them.
    ///
    /// This method is not responsible for clearing the buffered data
    /// which may contain multiple packets of outdated measurements.
    pub fn read_packet(&mut self) -> Result<Measurement, ParseError> {
        use embedded_io::Error;
        let mut offset = 0usize;
        let mut cnt_err = 0;
        while offset < FS9721_PACKET_SIZE {
            match self.reader.read(&mut self.buf[offset..offset + 1]) {
                Ok(0) => return Err(ParseError::InvalidLength),
                Err(err) => return Err(ParseError::Io(err.kind())),
                _ => (),
            }
            let cur_pos = self.buf[offset] >> 4;
            if cur_pos as usize != offset + 1 {
                if cnt_err > FS9721_PACKET_SIZE {
                    return Err(ParseError::InvalidSyncNibble);
                }
                cnt_err += 1;
                offset = 0;
                continue;
            } else {
                cnt_err = 0;
            }
            offset += 1;
        }
        self.parse_packet()
    }

    /// Parse a 14-byte FS9721 packet buffer into a Measurement.
    fn parse_packet(&mut self) -> Result<Measurement, ParseError> {
        // parse flags
        self.raw_flags.parse(&self.buf)?;

        // parse numeric value (digits, sign, decimal point)
        let digit_val = self.parse_value()?;

        let raw_flags = &self.raw_flags;

        // Apply multipliers
        let unit_exponent = if raw_flags.is_nano {
            -9
        } else if raw_flags.is_micro {
            -6
        } else if raw_flags.is_milli {
            -3
        } else if raw_flags.is_kilo {
            3
        } else if raw_flags.is_mega {
            6
        } else {
            0
        };

        // Measurement modes and units
        let unit = if raw_flags.is_volt {
            Unit::Volt
        } else if raw_flags.is_ampere {
            Unit::Ampere
        } else if raw_flags.is_ohm {
            Unit::Ohm
        } else if raw_flags.is_hz {
            Unit::Hertz
        } else if raw_flags.is_farad {
            Unit::Farad
        } else if raw_flags.is_percent {
            Unit::Percentage
        } else if raw_flags.is_diode {
            Unit::Volt
        } else {
            Unit::Unknown
        };

        let flags = Flags {
            ac: raw_flags.is_ac,
            dc: raw_flags.is_dc,
            is_minus: raw_flags.is_sign,
            autorange: raw_flags.is_auto,
            diode: raw_flags.is_diode,
            hold: raw_flags.is_hold,
            relative: raw_flags.is_rel,
            continuity_mode: raw_flags.is_beep,
            bat_low: raw_flags.is_bat,
        };

        Ok(Measurement {
            digit_val,
            unit,
            unit_exponent,
            flags,
        })
    }

    /// Parse the numeric value (4 decimal digits) and determine sign and exponent
    /// relative to the combined integer (decimal point position).
    fn parse_value(&self) -> Result<DigitsValue, ParseError> {
        fn parse_digit(b: u8) -> Option<u8> {
            match b {
                0x7d => Some(0),
                0x05 => Some(1),
                0x5b => Some(2),
                0x1f => Some(3),
                0x27 => Some(4),
                0x3e => Some(5),
                0x7e => Some(6),
                0x15 => Some(7),
                0x7f => Some(8),
                0x3f => Some(9),
                _ => None,
            }
        }

        // Bytes 1..=8 contain 4 digits, each digit is made from two nibbles.
        let mut digit_bytes = [0u8; 4];
        for (i, digit_byte) in digit_bytes.iter_mut().enumerate() {
            let hi = self.buf[1 + (i * 2)] & 0x0f;
            let lo = self.buf[1 + (i * 2) + 1] & 0x0f;
            *digit_byte = (hi << 4) | lo;
            *digit_byte &= !(1 << 7); // bit7 is not part of digit, clear it
        }

        if digit_bytes == [0x00, 0x7d, 0x68, 0x00] {
            return Ok(None); // OL
        }

        // Parse digits into integer
        let mut intval: i16 = 0;
        for (i, &digit_byte) in digit_bytes.iter().enumerate() {
            let d = parse_digit(digit_byte).ok_or(ParseError::InvalidDigit {
                index: i,
                byte: digit_byte,
            })?;
            intval = intval * 10 + d as i16;
        }

        // Sign: Byte 1 bit 3
        if (self.buf[1] & (1 << 3)) != 0 {
            intval *= -1;
        }

        // Decimal point: check bit 3 in bytes 3,5,7
        let exponent: i8 = if (self.buf[3] & (1 << 3)) != 0 {
            -3 // '.' after first digit
        } else if (self.buf[5] & (1 << 3)) != 0 {
            -2 // '.' after second digit
        } else if (self.buf[7] & (1 << 3)) != 0 {
            -1 // '.' after third digit
        } else {
            0 // no decimal point
        };

        Ok(Some((intval, exponent)))
    }
}

/// Internal representation of parsed flag bits.
#[derive(Default)]
struct RawFlags {
    is_ac: bool,
    is_dc: bool,
    is_auto: bool,
    is_rs232: bool,
    is_sign: bool,

    is_micro: bool,
    is_nano: bool,
    is_kilo: bool,
    is_diode: bool,

    is_milli: bool,
    is_percent: bool,
    is_mega: bool,
    is_beep: bool,

    is_farad: bool,
    is_ohm: bool,
    is_rel: bool,
    is_hold: bool,

    is_ampere: bool,
    is_volt: bool,
    is_hz: bool,
    is_bat: bool,
}

impl RawFlags {
    fn parse(&mut self, buf: &[u8; FS9721_PACKET_SIZE]) -> Result<(), ParseError> {
        let f = self;
        *f = Self::default();

        // Byte 0: LCD SEG1
        f.is_ac = (buf[0] & (1 << 3)) != 0;
        f.is_dc = (buf[0] & (1 << 2)) != 0;
        f.is_auto = (buf[0] & (1 << 1)) != 0;
        f.is_rs232 = (buf[0] & (1 << 0)) != 0;

        // Byte 1: LCD SEG2
        f.is_sign = (buf[1] & (1 << 3)) != 0;

        // Byte 9: LCD SEG10
        f.is_micro = (buf[9] & (1 << 3)) != 0;
        f.is_nano = (buf[9] & (1 << 2)) != 0;
        f.is_kilo = (buf[9] & (1 << 1)) != 0;
        f.is_diode = (buf[9] & (1 << 0)) != 0;

        // Byte 10: LCD SEG11
        f.is_milli = (buf[10] & (1 << 3)) != 0;
        f.is_percent = (buf[10] & (1 << 2)) != 0;
        f.is_mega = (buf[10] & (1 << 1)) != 0;
        f.is_beep = (buf[10] & (1 << 0)) != 0;

        // Byte 11: LCD SEG12
        f.is_farad = (buf[11] & (1 << 3)) != 0;
        f.is_ohm = (buf[11] & (1 << 2)) != 0;
        f.is_rel = (buf[11] & (1 << 1)) != 0;
        f.is_hold = (buf[11] & (1 << 0)) != 0;

        // Byte 12: LCD SEG13
        f.is_ampere = (buf[12] & (1 << 3)) != 0;
        f.is_volt = (buf[12] & (1 << 2)) != 0;
        f.is_hz = (buf[12] & (1 << 1)) != 0;
        f.is_bat = (buf[12] & (1 << 0)) != 0;

        if let Err(e) = f.check_valid() {
            *f = Self::default();
            Err(e)
        } else {
            Ok(())
        }
    }

    fn check_valid(&self) -> Result<(), ParseError> {
        let f = self;

        // More than one multiplier?
        let mut count = 0;
        count += if f.is_nano { 1 } else { 0 };
        count += if f.is_micro { 1 } else { 0 };
        count += if f.is_milli { 1 } else { 0 };
        count += if f.is_kilo { 1 } else { 0 };
        count += if f.is_mega { 1 } else { 0 };
        if count > 1 {
            return Err(ParseError::Other("More than one multiplier set"));
        }

        // More than one measurement type?
        let mut count2 = 0;
        count2 += if f.is_hz { 1 } else { 0 };
        count2 += if f.is_ohm { 1 } else { 0 };
        count2 += if f.is_farad { 1 } else { 0 };
        count2 += if f.is_ampere { 1 } else { 0 };
        count2 += if f.is_volt { 1 } else { 0 };
        count2 += if f.is_percent { 1 } else { 0 };
        if count2 > 1 {
            return Err(ParseError::Other("More than one measurement type set"));
        }

        if f.is_ac && f.is_dc {
            return Err(ParseError::Other("Both AC and DC flags set"));
        }

        Ok(())
    }
}
