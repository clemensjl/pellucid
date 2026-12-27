//! PDF lesen und bearbeiten mit PDFium. PDFium läuft nie im Browser selbst, nur in einem abgesicherten Prozess
//! (`worker`), der weder Netz noch Dateien erreicht. `host` startet ihn und redet mit ihm.
//! Nachrichten sind JSON, Bilder gehen durch gemeinsamen Speicher. Beschrieben in `docs/pdf.md`.
pub mod base;
mod engine;
mod ffi;
pub mod host;
pub mod library;
pub mod stream;
pub mod worker;
#[cfg(test)]
mod tests;
