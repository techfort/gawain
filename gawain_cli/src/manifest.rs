use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Manifest {
    pub plugin: PluginMeta,
    #[serde(default)]
    pub bundle: BundleConfig,
}

#[derive(Debug, Deserialize)]
pub struct PluginMeta {
    pub name:    String,
    pub author:  String,
    pub version: String,
    #[serde(default = "default_entry")]
    pub entry:   String,
}

#[derive(Debug, Deserialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PluginType {
    #[default]
    Gawain,
    Rust,
}

#[derive(Debug, Deserialize)]
pub struct BundleConfig {
    #[serde(default)]
    pub plugin_type:       PluginType,
    #[serde(default = "default_block_size")]
    pub block_size:        usize,
    #[serde(default = "default_max_delay")]
    pub max_delay_samples: usize,
    #[serde(default = "default_true")]
    pub serde:             bool,
    /// Path to a .gawain file whose `gui` block defines the plugin's GUI layout.
    /// For GawainScript plugins this is normally `plugin.gawain` (the entry file).
    /// For Rust plugins a separate `gui.gawain` file carries only the gui block.
    #[serde(default)]
    pub gui:               Option<String>,
}

impl Default for BundleConfig {
    fn default() -> Self {
        Self {
            plugin_type:       PluginType::Gawain,
            block_size:        default_block_size(),
            max_delay_samples: default_max_delay(),
            serde:             true,
            gui:               None,
        }
    }
}

fn default_entry()      -> String { "plugin.gawain".to_owned() }
fn default_block_size() -> usize  { 128 }
fn default_max_delay()  -> usize  { 192_000 }
fn default_true()       -> bool   { true }
