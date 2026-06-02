//! # gawain_compiler
//!
//! Parser and code generator for Gawain-Script.
//!
//! ## Pipeline
//! ```text
//! .gawain source  ──► lexer ──► [Spanned<Token>] ──► parser ──► Script (AST)
//!                                                                    │
//!                              gawain_core Rust source ◄── codegen ─┘
//! ```
//!
//! ## Quick start
//! ```rust,ignore
//! use gawain_compiler::{parse, generate, CodegenConfig};
//!
//! let source = std::fs::read_to_string("plugins/space_echo.gawain")?;
//! let ast    = parse(&source)?;
//! let code   = generate(&ast, &CodegenConfig::default())?;
//! std::fs::write("out/space_echo_plugin.rs", code)?;
//! ```

pub mod ast;
pub mod codegen;
pub mod codegen_emit;
pub mod codegen_helpers;
pub mod codegen_state;
pub mod dsp_state;
pub mod error;
pub mod gui_ast;
pub mod gui_parser;
pub mod interpreter;
pub mod lexer;
pub mod parser;
pub mod registry;

pub use ast::Script;
pub use codegen::{generate, CodegenConfig};
pub use error::{GawainError, Result};
pub use gui_ast::GuiDef;
pub use interpreter::PluginInterpreter;
pub use parser::parse;
