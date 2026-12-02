// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! The **request-log FILE sink as a droppable busbar plugin**: the `cdylib` a signed tarball of the sink
//! carries (`kind: export`, alias `request-log-file`). The logic crate holds the plugin
//! (`busbar_export_file::PLUGIN`); this crate exports it as the image's one symbol, `busbar_plugin`
//! (`export!`). A build that links the logic crate registers `PLUGIN` and carries no symbol.
#![forbid(unsafe_code)]
#![doc(test(attr(forbid(unsafe_code))))]

pub use busbar_export_file::PLUGIN;

// The exported entry, behind `dropped-in` (the cdylib build only): a build that links this crate as a row,
// alone or beside others, must carry no `busbar_plugin` symbol.
#[cfg(feature = "dropped-in")]
busbar_plugin_sdk::export!(busbar_export_file::PLUGIN);
