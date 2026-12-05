# Changelog

All notable changes to this project will be documented in this file.
This project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0](https://github.com/sunsided/co5300/compare/co5300-commands-v0.1.0...co5300-commands-v0.2.0) - 2026-12-05

Renamed from `co5300-registers`; the history below is the history of `co5300-registers`.

### Added

- Query types for the documented read commands, decoding into the value types:
  `ReadDisplayPowerMode` (0Ah), `ReadMadctl` (0Bh), `ReadColmod` (0Ch), `ReadBrightness`
  (52h), `ReadCtrlDisplay` (54h), `ReadAclControl` (56h), `ReadColorEnhance` (59h),
  `ReadHbmBrightness` (65h), `ReadCommandPage` (FFh).
- `ColumnAddress` (`CASET`) and `RowAddress` (`RASET`) commands carrying an `AddressRange`;
  `AddressRange` implements `ToBits` and `FromBits<[u8; 4]>`.

### Changed

- [**breaking**] Built on `hardware-commands` instead of `hardware-registers`: the
  parameter types implement `hardware_commands::Command<Opcode = u8>` (`OPCODE` is the write
  opcode) and `ToBits<Target = [u8; 1]>` / `FromBits<[u8; 1]>` instead of the SPI register
  traits. The `Register`, `ReadableRegister` and `WritableRegister` traits and their
  `COMMAND` constant are removed; use `OPCODE`. The `prelude` now exports `Query`, `ToBits`,
  `FromBits`, `TryFromBits` and the `Command` trait.
- [**breaking**] The crate is renamed from `co5300-registers` to `co5300-commands`
  (`use co5300_commands::...`).
- [**breaking**] The opcode enum `Command` is renamed to `Opcode`, so it no longer shadows
  the `hardware_commands::Command` trait.

## [0.1.0] - 2026-11-15

[0.1.0]: https://github.com/sunsided/co5300/releases/tag/v0.1.0

### Added

- Command map following the CO5300 datasheet V0.01: the user command set (`CMD1`) codes,
  the single-parameter commands as registers (`TEON`, `MADCTL`, `COLMOD`, `DSTBON`,
  `WRDISBV`, `WRCTRLD`, `WRACL`, sunlight enhancement, HBM brightness and enable,
  `SetSPIMode`, command page, `RDDPM`) with their defaults, the `CASET`/`RASET` address
  range with its alignment rule, and the Quad-SPI instruction codes.
