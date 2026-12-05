//! # Chipone CO5300 AMOLED Display Controller Commands
//!
//! This crate provides a typed map of the CO5300's command set, following the CO5300
//! datasheet V0.01 (Chipone, 24 July 2023).
//!
//! The CO5300 is controlled with 8-bit command codes ("Display Command Set", DCS, plus a few
//! manufacturer commands), each followed by zero or more parameter bytes. The same command
//! codes are used on every host interface (MIPI-DSI, Quad-SPI, SPI); only the framing differs,
//! and framing belongs to the driver.
//!
//! - [`Opcode`] lists the opcodes of the user command set (`CMD1`, datasheet section 7.4).
//! - Commands with parameters ([`Madctl`], [`Colmod`], [`Brightness`], [`ColumnAddress`],
//!   ...) implement [`hardware_commands::Command`] with the write opcode, and
//!   [`ToBits`](prelude::ToBits) for their parameter bytes.
//! - Read commands with a documented layout ([`ReadMadctl`], [`ReadColmod`],
//!   [`ReadBrightness`], ...) implement [`Query`](prelude::Query) and decode their response
//!   into the same value type.
//! - [`AddressRange`] is the four parameter bytes of `CASET` (2Ah) and `RASET` (2Bh).
//! - [`QspiInstruction`] lists the instruction codes of the Quad-SPI framing (section 5.2).
//!
//! ```
//! use co5300_commands::prelude::*;
//! use co5300_commands::{Madctl, ReadMadctl};
//!
//! let madctl = Madctl::new().with_mx(true).with_bgr(true);
//! assert_eq!((Madctl::OPCODE, madctl.to_bits()), (0x36, [0x48]));
//! assert_eq!(ReadMadctl::OPCODE, 0x0B);
//! assert_eq!(ReadMadctl::decode(&[0x48]), Ok(madctl));
//! ```

#![deny(missing_docs)]
#![no_std]
#![forbid(unsafe_code)]
// Enables the `doc_cfg` feature when the `docsrs` configuration attribute is defined.
#![cfg_attr(docsrs, feature(doc_cfg))]

/// Doctests for the code examples in README.md (not part of the API).
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme_doctests {}

pub use hardware_commands;

/// Exports the command traits.
pub mod prelude {
    pub use hardware_commands::{Command, FromBits, Query, ToBits, TryFromBits};
}

/// Implements the decoding of a one-byte response.
macro_rules! response {
    ($type:ident) => {
        impl $crate::prelude::FromBits<[u8; 1]> for $type {
            #[inline]
            fn from_bits_ref(value: &[u8; 1]) -> Self {
                let [byte] = *value;
                Self::from_bits(byte)
            }
        }
    };
}

/// Implements a write command whose parameter is the one byte of `$type`; the type also
/// decodes from that byte, as the response of its query.
macro_rules! parameter_command {
    ($type:ident, $cmd:ident) => {
        impl ::hardware_commands::Command for $type {
            type Opcode = u8;
            const OPCODE: u8 = $crate::Opcode::$cmd.code();
        }

        impl $crate::prelude::ToBits for $type {
            type Target = [u8; 1];

            #[inline]
            fn to_bits(&self) -> [u8; 1] {
                [self.into_bits()]
            }
        }

        response!($type);
    };
}

/// Declares a parameterless read command answered with one byte decoded as `$response`.
macro_rules! query {
    ($(#[$meta:meta])* $name:ident, $cmd:ident, $response:ident) => {
        $(#[$meta])*
        #[derive(Debug, Default, Copy, Clone, PartialEq, Eq, Hash)]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub struct $name;

        impl ::hardware_commands::Command for $name {
            type Opcode = u8;
            const OPCODE: u8 = $crate::Opcode::$cmd.code();
        }

        impl ::hardware_commands::Query for $name {
            type Raw = [u8; 1];
            type Response = $response;
        }
    };
}

mod commands;
mod parameters;
mod types;
#[cfg(kani)]
mod verification;

pub use commands::*;
pub use parameters::*;
pub use types::*;
