# tinyMediaManager Rust

This is the Rust implementation of tinyMediaManager.

## Current Status

This project is in active development.

## Project Structure

tmm-rust/
├── Cargo.toml              # Workspace configuration
├── build.rs               # Build scripts
├── crates/
│   ├── core/              # Core domain models and logic
│   ├── ui/                # UI layer (egui)
│   ├── scraper/           # Metadata scrapers
│   ├── storage/           # Data persistence layer
│   ├── cli/               # CLI
│   └── migration/         # Migration tools
├── native/                # JNI bindings
└── scripts/               # Build scripts

## Building

cd tmm-rust
cargo build --release

## Features

- Movie and TV show management
- Metadata scraping
- Media file analysis
- Artwork management
- File renaming

## Migration from Java

- Compatible with existing data format
- Uses same H2 MVStore database
- Supports bidirectional migration

## Contributing

Contributions welcome!

## License

MIT

## Todo

rearrange the project into a clean rust workspace with a crates directory. Copy the crates that we use into the new structure and adjust the Cargo.toml for each crate.

In Options panel the following problems exist:

- The "Allow adult metadata (TMDB)" does not store it's state
- Optimally both Movie library and TvShow libraries should be a list where the user can add multiple directories that will all be searched with the movies and tvshows parser respectively.
- The Folder list for movies and TvShows needs to be stored somewhere.

The Main window list of Movies / TvShows / MovieSets does not react to clicks. Neither in selecting an item of the list nor in clicking the triangle to open the sublists of TvShows / MovieSets. The detail view tabs did work as long as a selection is active. But don't when nothing is selected.

The update sources button -> Refresh movies does start a scan for media files. And it finds the media files. But the parser result does not get stored. Connect the parser output to the permanent storage for the internal database. Then display the real contents of the configures libraries in the main window and the details for the first / selected movie in the list on in the details panel.

The Search & Scrape button operations should have entries for "Selected <something>" that allows multiple selections. The same is valid for Rename & Cleanup operations.
