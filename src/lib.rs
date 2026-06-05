// DSL-Lang — A programming language for Data Science and Machine Learning
// Copyright (C) 2026 DSL-Lang Contributors
// SPDX-License-Identifier: Apache-2.0

// DSL-Lang public library interface
// Exposes the compiler pipeline for use by dsl-jupyter and other tools.

pub mod lexer;
pub mod ast;
pub mod parser;
pub mod sema;
pub mod types;
pub mod codegen;
pub mod fmt;
pub mod lint;
pub mod dap;
