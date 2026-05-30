/// Gawain-Script compile-time macro expansion.
///
/// # Usage
///
/// ## Inline script (raw string literal)
/// ```rust,ignore
/// use gawain_macro::gawain_dsp;
///
/// gawain_dsp!(r#"
/// meta
///     name: SpaceEcho
///     author: Gawain Audio
///     version: 1.0.0
/// params
///     time: 500ms [10ms..2000ms step 10ms]
///     feedback: 40% [0%..95% step 1%]
///     cutoff: 2000Hz [200Hz..8000Hz step 100Hz]
/// process_unified(input)
///     wet = input.delay(time, feedback)
///     output = wet.lowpass(cutoff)
///     return output
/// "#);
/// ```
///
/// ## External file
/// ```rust,ignore
/// gawain_dsp!(file = "plugins/space_echo.gawain");
/// ```
///
/// Both forms emit a complete, zero-allocation DSP processor at compile time.
use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{LitStr, Token};

use gawain_compiler::{generate, parse as parse_gawain, CodegenConfig};

// ── `gawain_dsp!(...)` ───────────────────────────────────────────────────────

/// Function-like macro. Accepts either:
/// - A raw/regular string literal containing inline Gawain-Script.
/// - `file = "path/to/plugin.gawain"` to load from disk.
#[proc_macro]
pub fn gawain_dsp(input: TokenStream) -> TokenStream {
    let args = syn::parse_macro_input!(input as GawainMacroInput);

    let source: String = match args.kind {
        InputKind::Inline(s) => s,
        InputKind::File(path) => {
            let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")
                .unwrap_or_else(|_| ".".to_owned());
            let full_path = std::path::Path::new(&manifest_dir).join(&path);
            match std::fs::read_to_string(&full_path) {
                Ok(s)  => s,
                Err(e) => {
                    return error_tokens(&format!(
                        "gawain_dsp: cannot read '{}': {}", full_path.display(), e
                    ));
                }
            }
        }
    };

    compile_gawain_source(&source, &args.config)
}

// ── `#[gawain_dsp(file = "...")]` attribute ───────────────────────────────────

/// Attribute macro that replaces a `mod` declaration's body with the generated
/// code from a Gawain-Script file.
///
/// ```rust,ignore
/// #[gawain_dsp_attr(file = "plugins/space_echo.gawain")]
/// pub mod space_echo {}
/// ```
#[proc_macro_attribute]
pub fn gawain_dsp_attr(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = syn::parse_macro_input!(attr as AttrArgs);

    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")
        .unwrap_or_else(|_| ".".to_owned());
    let full_path = std::path::Path::new(&manifest_dir).join(&args.file_path);

    let source = match std::fs::read_to_string(&full_path) {
        Ok(s)  => s,
        Err(e) => {
            return error_tokens(&format!(
                "gawain_dsp: cannot read '{}': {}", full_path.display(), e
            ));
        }
    };

    // We still parse the item so the user gets a sensible error if the mod
    // is malformed, but we discard it — the generated code replaces it entirely.
    let _mod_item: syn::ItemMod = match syn::parse(item) {
        Ok(m)  => m,
        Err(e) => return e.to_compile_error().into(),
    };

    compile_gawain_source(&source, &args.config)
}

// ── Shared compilation path ───────────────────────────────────────────────────

fn compile_gawain_source(source: &str, config: &CodegenConfig) -> TokenStream {
    let ast = match parse_gawain(source) {
        Ok(a)  => a,
        Err(e) => return error_tokens(&format!("gawain_dsp parse error: {}", e)),
    };

    let rust_source = match generate(&ast, config) {
        Ok(s)  => s,
        Err(e) => return error_tokens(&format!("gawain_dsp codegen error: {}", e)),
    };

    match rust_source.parse::<TokenStream2>() {
        Ok(ts) => ts.into(),
        Err(e) => error_tokens(&format!(
            "gawain_dsp: generated code failed to tokenize: {}\n\n--- generated ---\n{}",
            e, rust_source
        )),
    }
}

// ── Macro input parsing ───────────────────────────────────────────────────────

enum InputKind {
    Inline(String),
    File(String),
}

struct GawainMacroInput {
    kind:   InputKind,
    config: CodegenConfig,
}

impl Parse for GawainMacroInput {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        // Detect `file = "..."` form.
        if input.peek(syn::Ident) && {
            let fork = input.fork();
            let id: syn::Ident = fork.parse().unwrap();
            id == "file"
        } {
            let _key: syn::Ident = input.parse()?;
            let _eq: Token![=]   = input.parse()?;
            let path: LitStr     = input.parse()?;
            return Ok(Self {
                kind:   InputKind::File(path.value()),
                config: CodegenConfig::default(),
            });
        }

        // Otherwise expect a string literal (raw or regular).
        let lit: LitStr = input.parse().map_err(|_| {
            syn::Error::new(
                input.span(),
                "gawain_dsp! expects a string literal containing Gawain-Script, \
                 or `file = \"path/to/plugin.gawain\"`",
            )
        })?;

        Ok(Self {
            kind:   InputKind::Inline(lit.value()),
            config: CodegenConfig::default(),
        })
    }
}

struct AttrArgs {
    file_path: String,
    config:    CodegenConfig,
}

impl Parse for AttrArgs {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let _file_kw: syn::Ident = input.parse()?;
        let _eq:      Token![=]  = input.parse()?;
        let path:     LitStr     = input.parse()?;
        Ok(Self {
            file_path: path.value(),
            config:    CodegenConfig::default(),
        })
    }
}

fn error_tokens(msg: &str) -> TokenStream {
    let msg = msg.to_owned();
    quote! { compile_error!(#msg) }.into()
}
