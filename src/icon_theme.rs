// Copyright 2023 System76 <info@system76.com>
// SPDX-License-Identifier: MPL-2.0

//! Select the preferred icon theme.

use std::borrow::Cow;
use std::sync::RwLock;

pub const COSMIC: &str = "Cosmic";

/// Global default icon theme name. Uses `RwLock` for concurrent read access,
/// matching the read-heavy pattern from cosmic-comp's theme integration.
pub(crate) static DEFAULT: RwLock<Cow<'static, str>> = RwLock::new(Cow::Borrowed(COSMIC));

/// The fallback icon theme to search if no icon theme was specified.
#[must_use]
#[allow(clippy::missing_panics_doc)]
#[inline]
pub fn default() -> String {
    DEFAULT.read().unwrap().to_string()
}

/// Set the fallback icon theme to search when loading system icons.
#[allow(clippy::missing_panics_doc)]
#[cold]
pub fn set_default(name: impl Into<Cow<'static, str>>) {
    *DEFAULT.write().unwrap() = name.into();
}
