# Tmm-rust

This is the Rust implementation of tinyMediaManager.

## Current Status

This project is in active development.

## Project Structure

    tmm-rust/
    ├── Cargo.toml              # Workspace configuration
    ├── crates/
    │   ├── app/               # UI layer (egui)
    │   ├── core/              # Core domain models and logic
    │   ├── parsers/           # File data parsers
    │   ├── scraper/           # Metadata scrapers
    │   ├── storage/           # Data persistence layer

## Building

cd tmm-rust
cargo build --release

## Features

- Movie and TV show management
- Metadata scraping
- Media file analysis
- Artwork management
- File renaming and organization

## Migration from Java

- Compatible with existing data format
- Uses same H2 MVStore database

## Contributing

Contributions welcome!

## License

Apache License 2.0
