//! Núcleo do ArtApp: documento com camadas raster, traços de pincel, histórico (desfazer/refazer),
//! composição e exportação. Não depende de nenhuma biblioteca de interface, então roda igual no
//! Android, no desktop e nos testes.
//!
//! Os pincéis e as superfícies em tiles vêm do PhotoCraft (`photocraft-paint`,
//! `photocraft-raster`). As superfícies são copy-on-write: clonar uma camada só copia ponteiros
//! para os tiles, e é isso que deixa o histórico barato (cada passo guarda a pilha de camadas
//! inteira).
#![forbid(unsafe_code)]

pub mod abr;
pub mod animation;
pub mod balloon;
pub mod border;
pub mod brush_sort;
pub mod brushes;
pub mod canvas_size;
pub mod composite;
pub mod decoration;
pub mod document;
pub mod edit;
pub mod effects;
#[cfg(test)]
mod engine_tests;
pub mod export;
pub mod file_thumb;
pub mod fill;
pub mod folders;
pub mod frames;
pub mod fsx;
pub mod heal;
pub mod history;
pub mod layer_batch;
pub mod layer_mask;
pub mod line_fix;
pub mod line_width;
pub mod liquify;
pub mod manga_lines;
pub mod mask;
pub mod materials;
pub mod mix;
pub mod model3d;
pub mod palette;
pub mod pdf;
pub mod pose;
pub mod pressure;
pub mod project;
pub mod psd;
pub mod quickshape;
pub mod ruler;
pub mod selection;
pub mod sqlite_lite;
pub mod stroke;
pub mod subject;
pub mod sut;
pub mod symmetry;
pub mod timelapse;
pub mod tone;
pub mod trace;
pub mod transform;
pub mod vector;
pub mod vectorkit;
pub mod warp;
pub mod zip_lite;

pub use document::{Document, Layer};
pub use photocraft_algo::FilterParams;
pub use photocraft_color::BlendMode;
pub use photocraft_geom::Rect;
/// O motor de pincéis do PhotoCraft (o editor de pincel mexe em todos os ajustes dele).
pub use photocraft_paint as paint;
pub use photocraft_paint::{BrushSettings, StrokePoint};
pub use selection::Selection;
pub use stroke::{PaintSession, StrokeOptions, Taper};
pub use vectorcraft_doc::NodeId;
pub use vectorcraft_geom::path::{Anchor, SubPath};
pub use vectorcraft_geom::{BezPath, Point as VPoint};
