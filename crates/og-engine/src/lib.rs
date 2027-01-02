//! Ographis – the engine.
//!
//! The data model, the expression language, the tools and the execution live here.
//! The engine knows nothing about GDAL: file formats and coordinate systems are reached
//! through [`io::Backend`]. CSV and txt are read and written by the engine itself.

pub mod ar_write;
pub mod arrow_io;
pub mod basemap;
pub mod bcf;
pub mod buffer3d;
pub mod bugreport;
pub mod cad_write;
pub mod chart;
pub mod chunks;
pub mod citygml_write;
pub mod citymodel;
pub mod clip3d;
pub mod cloud;
pub mod colourvision;
pub mod coverage_simplify;
pub mod crash;
pub mod csv_io;
pub mod dms;
pub mod duckdb_io;
pub mod dwg;
mod dwg_curved;
pub mod expr;
pub mod formats;
pub mod geom;
pub mod geomtext;
pub mod globe;
pub mod gltf_io;
pub mod gsheets;
pub mod history;
pub mod icons;
pub mod ids;
pub mod ifc_check;
pub mod ifc_io;
pub mod io;
pub mod json;
pub mod jsonstat;
pub mod landxml;
pub mod lighten;
pub mod live;
pub mod mapdraw;
pub mod memory;
pub mod mesh;
pub mod mesh_write;
pub mod model;
pub mod modeldoc;
pub mod modelpic;
pub mod network;
pub mod nodes;
pub mod obj_io;
pub mod openapi;
pub mod outbound;
pub mod overture;
pub mod parquet_io;
pub mod photos;
pub mod plot;
pub mod pmtiles_write;
pub mod pointcloud;
pub mod portkinds;
pub mod press;
pub mod print_io;
pub mod qgis_project;
pub mod qml;
pub mod rasterlook;
pub mod reference;
pub mod render3d;
pub mod report;
pub mod revit;
pub mod road_rules;
pub mod run;
pub mod schedule;
pub mod session;
pub mod settings;
pub mod sld;
pub mod slides;
pub mod solid;
pub mod splats;
pub mod sun;
pub mod surface_fit;
pub mod tanaka;
pub mod terrain;
pub mod thematic;
pub mod tidy;
pub mod tiles3d;
pub mod tiles3d_write;
pub mod toolmaking;
pub mod typedefs;
pub mod usd_write;
pub mod vector;
pub mod vectorbase;
pub mod video;
pub mod walk_write;
pub mod web;
pub mod xml;

pub use io::{Backend, Notes};
pub use model::{Feature, Field, FieldType, GbError, Result, Table, Value};
pub use nodes::{node_type, NodeType, NODE_TYPES};
pub use run::{
    downstream_of, node_keys, run, run_opts, run_stoppable, run_with, upstream_of, Edge, GroupBox, Level, Node, NodeResult, Note, Progress, RunOptions,
    RunResult, Status, Variable, Workspace,
};
