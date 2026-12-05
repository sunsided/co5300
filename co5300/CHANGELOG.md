# Changelog

All notable changes to this project will be documented in this file.
This project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0](https://github.com/sunsided/co5300/compare/v0.1.0...v0.2.0) - 2026-12-05

### Changed

- [**breaking**] `Co5300::write_register` (and its async twin) is replaced by
  `send(&command)`, which takes any `hardware_commands::Command<Opcode = u8>` with `ToBits`
  parameters, such as `Madctl` or `ColumnAddress`.
- [**breaking**] `co5300-registers` is renamed to `co5300-commands` and built on
  `hardware-commands`; see its changelog. The re-export `co5300::registers` is now
  `co5300::commands`.
- [**breaking**] The re-exported opcode enum `co5300::Command` is renamed to
  `co5300::Opcode`.

### Fixed

- `Config::window` (and so `set_window`) no longer overflows when a large `column_offset`
  or `row_offset` moves the window past `u16::MAX`: it panicked in debug builds and
  wrapped in release builds. It now returns `None` (`Error::InvalidWindow`).

## [0.1.0] - 2026-11-15

[0.1.0]: https://github.com/sunsided/co5300/releases/tag/v0.1.0

### Added

- Transport-agnostic blocking driver on an `Interface` trait (`write_command`,
  `write_pixels`), and an async driver on `AsyncInterface` (`async` feature): hardware
  reset, initialization with a panel-specific command list, sleep, display on/off,
  brightness, HBM, ACL, sunlight enhancement, pixel format, `MADCTL`, inversion, tearing
  effect, idle mode, deep standby, memory window and memory writes.
- Interface adapters for 4-wire SPI with a D/C pin (`SpiInterface`) and single-line SPI
  with the datasheet's instruction/address framing (`FramedSpiInterface`).
- A HAL-independent Quad-SPI framing helper (`qspi`).
- An `embedded-graphics` `DrawTarget` that writes to the chip's frame memory without a
  host frame buffer (`embedded-graphics` feature).
- Espressif's default panel command list (`panel::ESPRESSIF_DEFAULT`).
