use std::{fs::File, io::Read, sync::atomic::Ordering};

use crate::{contexts::ScoopContext, packages::reference::package};
use clap::Parser;

use crate::{COLOR_ENABLED, abandon};
use cat_highlight::{default_theme_name, highlight_json};

#[derive(Debug, Clone, Parser)]
/// Show content of specified manifest
pub struct Args {
    #[clap(help = "The manifest to display")]
    package: package::Reference,

    #[clap(
        long,
        help = "Syntax theme to use (e.g. 'Catppuccin Latte', 'Catppuccin Mocha'). Auto-detected from terminal background when omitted.",
        env = "SFSU_THEME"
    )]
    theme: Option<String>,
}

impl super::Command for Args {
    fn runner_sync(self, ctx: &impl ScoopContext) -> Result<(), anyhow::Error> {
        let manifests = self.package.list_manifest_paths(ctx);

        if manifests.is_empty() {
            abandon!("No manifests found for {}", self.package);
        }

        let manifest = &manifests[0];

        let manifest_content = {
            let mut buf = String::new();

            let mut file = File::open(manifest)?;
            file.read_to_string(&mut buf)?;

            buf
        };

        if COLOR_ENABLED.load(Ordering::Relaxed) {
            let theme_name = self
                .theme
                .as_deref()
                .unwrap_or_else(|| default_theme_name());

            // Single tokenizer pass over static, build-time-derived palettes;
            // no syntect deserialization or regex compilation at runtime.
            let highlighted = highlight_json(&manifest_content, theme_name)
                .map_err(|err| anyhow::anyhow!("{err}"))?;

            print!("{highlighted}");

            // Clear the formatting
            println!("\x1b[0m");
        } else {
            print!("{manifest_content}");
        }

        Ok(())
    }
}
