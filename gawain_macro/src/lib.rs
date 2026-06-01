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

// ── `#[gawain_plugin]` ───────────────────────────────────────────────────────

/// Attribute macro for native Rust plugins.
///
/// Applied to a struct, it generates:
/// - Static `ParamMeta` constants for each `#[param(...)]` annotated `pub Param` field
/// - `Default` impl (initialising params with their defaults)
/// - `GawainPlugin<N>` impl (name, version, param_defs, get_param, set_param, create)
/// - `AudioProcessor<N>` impl (delegates to `self.audio_process(ctx, stream)`)
/// - `StereoProcessor<N>` impl (delegates to `self.audio_process_stereo(ctx, l, r)`
///   if the method exists, otherwise falls back to calling audio_process on each channel)
/// - C ABI export block under `#[cfg(feature = "c-abi")]`
///
/// # Required struct members
/// - At least one `pub cutoff: Param` field with `#[param(...)]` attribute
/// - A `sample_rate: f32` field (private)
/// - An `fn audio_process(&mut self, ctx: &ProcessContext, stream: &mut SignalStream<N>)`
///   method in the user's own `impl` block
///
/// # Example
/// ```rust,ignore
/// #[gawain_plugin(block_size = 128, name = "MyFilter", version = "0.1.0")]
/// pub struct MyFilter {
///     #[param(min = 20.0, max = 20000.0, default = 4000.0, unit = "Hz", curve = "log", label = "Cutoff")]
///     pub cutoff: Param,
///
///     #[state]
///     filter: BiquadFilter,
///     sample_rate: f32,
/// }
///
/// impl MyFilter {
///     fn audio_process(&mut self, _ctx: &ProcessContext, stream: &mut SignalStream<128>) {
///         self.filter.update(FilterType::Lowpass, Frequency::new(self.cutoff.get()), 0.7071, self.sample_rate);
///         self.filter.process(stream);
///     }
/// }
/// ```
#[proc_macro_attribute]
pub fn gawain_plugin(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = syn::parse_macro_input!(attr as PluginArgs);
    let mut input = syn::parse_macro_input!(item as syn::ItemStruct);

    match expand_gawain_plugin(args, &mut input) {
        Ok(ts) => ts.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

// ── Macro argument parsing ────────────────────────────────────────────────────

struct PluginArgs {
    block_size: usize,
    name:       Option<String>,
    version:    Option<String>,
}

impl syn::parse::Parse for PluginArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let mut block_size = 128usize;
        let mut name: Option<String> = None;
        let mut version: Option<String> = None;

        while !input.is_empty() {
            let key: syn::Ident = input.parse()?;
            let _: syn::Token![=] = input.parse()?;
            match key.to_string().as_str() {
                "block_size" => {
                    let lit: syn::LitInt = input.parse()?;
                    block_size = lit.base10_parse()?;
                }
                "name" => {
                    let lit: syn::LitStr = input.parse()?;
                    name = Some(lit.value());
                }
                "version" => {
                    let lit: syn::LitStr = input.parse()?;
                    version = Some(lit.value());
                }
                other => {
                    return Err(syn::Error::new(key.span(),
                        format!("unknown gawain_plugin argument '{other}'")
                    ));
                }
            }
            if input.peek(syn::Token![,]) {
                let _: syn::Token![,] = input.parse()?;
            }
        }

        Ok(Self { block_size, name, version })
    }
}

// ── #[param(...)] attribute parsing ──────────────────────────────────────────

struct ParamAttr {
    min:     f32,
    max:     f32,
    default: f32,
    unit:    String,
    curve:   String,
    label:   Option<String>,
    step:    Option<f32>,
}

impl Default for ParamAttr {
    fn default() -> Self {
        Self {
            min: 0.0, max: 1.0, default: 0.0,
            unit: "none".to_owned(), curve: "linear".to_owned(),
            label: None, step: None,
        }
    }
}

fn parse_param_attr(attr: &syn::Attribute) -> syn::Result<ParamAttr> {
    let mut p = ParamAttr::default();

    attr.parse_nested_meta(|meta| {
        let key = meta.path.get_ident()
            .ok_or_else(|| meta.error("expected identifier"))?
            .to_string();
        match key.as_str() {
            "min"     => { let v: syn::LitFloat = meta.value()?.parse()?; p.min     = v.base10_parse()?; }
            "max"     => { let v: syn::LitFloat = meta.value()?.parse()?; p.max     = v.base10_parse()?; }
            "default" => { let v: syn::LitFloat = meta.value()?.parse()?; p.default = v.base10_parse()?; }
            "unit"    => { let v: syn::LitStr   = meta.value()?.parse()?; p.unit    = v.value(); }
            "curve"   => { let v: syn::LitStr   = meta.value()?.parse()?; p.curve   = v.value(); }
            "label"   => { let v: syn::LitStr   = meta.value()?.parse()?; p.label   = Some(v.value()); }
            "step"    => { let v: syn::LitFloat = meta.value()?.parse()?; p.step    = Some(v.base10_parse()?); }
            other => return Err(meta.error(format!("unknown param attribute '{other}'"))),
        }
        Ok(())
    })?;

    Ok(p)
}

// ── Code expansion ────────────────────────────────────────────────────────────

struct ParamField {
    ident:  proc_macro2::Ident,
    label:  String,
    attr:   ParamAttr,
}

struct StateField {
    ident: proc_macro2::Ident,
}

fn expand_gawain_plugin(
    args:  PluginArgs,
    input: &mut syn::ItemStruct,
) -> syn::Result<proc_macro2::TokenStream> {
    let struct_ident = &input.ident;
    let struct_name  = args.name.as_deref().unwrap_or(&struct_ident.to_string()).to_owned();
    let version_str  = args.version.as_deref().unwrap_or("0.1.0").to_owned();
    let block_size   = args.block_size;
    let block_n      = proc_macro2::Literal::usize_unsuffixed(block_size);

    // Parse version string into (major, minor, patch)
    let (ver_maj, ver_min, ver_patch) = parse_version(&version_str)?;

    let fields = match &mut input.fields {
        syn::Fields::Named(f) => &mut f.named,
        _ => return Err(syn::Error::new_spanned(
            &input.ident, "#[gawain_plugin] requires a struct with named fields",
        )),
    };

    // Track all field idents in declaration order for Default impl
    let mut all_non_param_fields: Vec<proc_macro2::Ident> = Vec::new();
    let mut param_fields: Vec<ParamField>  = Vec::new();
    let mut state_fields: Vec<StateField>  = Vec::new();

    for field in fields.iter_mut() {
        let ident = field.ident.clone().expect("named field");

        // Collect #[param(...)] fields that are pub Param
        if let Some(param_idx) = field.attrs.iter().position(|a| a.path().is_ident("param")) {
            let param_attr = parse_param_attr(&field.attrs[param_idx])?;
            let label = param_attr.label.clone()
                .unwrap_or_else(|| to_title_case(&ident.to_string()));
            param_fields.push(ParamField { ident, label, attr: param_attr });
            field.attrs.remove(param_idx);
            continue;
        }

        // Collect #[state] fields (and strip the attribute)
        if let Some(state_idx) = field.attrs.iter().position(|a| a.path().is_ident("state")) {
            state_fields.push(StateField { ident: ident.clone() });
            field.attrs.remove(state_idx);
        }

        all_non_param_fields.push(ident);
    }

    // ── Static ParamMeta constants ────────────────────────────────────────────

    let struct_upper = struct_ident.to_string().to_uppercase();
    let meta_consts: Vec<proc_macro2::TokenStream> = param_fields.iter().map(|pf| {
        let const_name = format!("_{}_{}_META", struct_upper, pf.ident.to_string().to_uppercase());
        let const_ident = proc_macro2::Ident::new(&const_name, proc_macro2::Span::call_site());
        let id       = &pf.ident.to_string();
        let label    = &pf.label;
        let min      = pf.attr.min;
        let max      = pf.attr.max;
        let default  = pf.attr.default;
        let unit_tok = unit_token(&pf.attr.unit);
        let curve_tok = curve_token(&pf.attr.curve, pf.attr.curve.contains('{'));
        let step_tok = match pf.attr.step {
            Some(s) => quote! { Some(#s) },
            None    => quote! { None },
        };
        quote! {
            #[doc(hidden)]
            static #const_ident: ::gawain_core::ParamMeta = ::gawain_core::ParamMeta {
                id:      #id,
                label:   #label,
                min:     #min,
                max:     #max,
                default: #default,
                unit:    #unit_tok,
                curve:   #curve_tok,
                step:    #step_tok,
            };
        }
    }).collect();

    // Static param defs array
    let meta_refs: Vec<proc_macro2::TokenStream> = param_fields.iter().map(|pf| {
        let const_name = format!("_{}_{}_META", struct_upper, pf.ident.to_string().to_uppercase());
        let const_ident = proc_macro2::Ident::new(&const_name, proc_macro2::Span::call_site());
        quote! { &#const_ident }
    }).collect();

    let param_count = param_fields.len();
    let param_defs_array_name = format!("_{}_PARAM_DEFS", struct_upper);
    let param_defs_ident = proc_macro2::Ident::new(&param_defs_array_name, proc_macro2::Span::call_site());

    // ── Default init arms ─────────────────────────────────────────────────────

    let default_param_inits: Vec<proc_macro2::TokenStream> = param_fields.iter().map(|pf| {
        let field_ident = &pf.ident;
        let default_val  = pf.attr.default;
        let const_name = format!("_{}_{}_META", struct_upper, pf.ident.to_string().to_uppercase());
        let const_ident = proc_macro2::Ident::new(&const_name, proc_macro2::Span::call_site());
        quote! { #field_ident: ::gawain_core::Param::new(#default_val, &#const_ident), }
    }).collect();

    // ── get_param / set_param match arms ─────────────────────────────────────

    let get_arms: Vec<proc_macro2::TokenStream> = param_fields.iter().map(|pf| {
        let id = &pf.ident.to_string();
        let fi = &pf.ident;
        quote! { #id => Some(self.#fi.get()), }
    }).collect();

    let set_arms: Vec<proc_macro2::TokenStream> = param_fields.iter().map(|pf| {
        let id = &pf.ident.to_string();
        let fi = &pf.ident;
        quote! { #id => { self.#fi.set(value); true } }
    }).collect();

    // ── reset() arms for #[state] fields ─────────────────────────────────────

    let reset_stmts: Vec<proc_macro2::TokenStream> = state_fields.iter().map(|sf| {
        let fi = &sf.ident;
        quote! { self.#fi.reset(); }
    }).collect();

    // ── C ABI exports ─────────────────────────────────────────────────────────

    let c_abi_mod_name = format!("_gawain_c_abi_{}", struct_ident.to_string().to_lowercase());
    let c_abi_mod_ident = proc_macro2::Ident::new(&c_abi_mod_name, proc_macro2::Span::call_site());

    let set_param_c_arms: Vec<proc_macro2::TokenStream> = param_fields.iter().map(|pf| {
        let id = &pf.ident.to_string();
        let fi = &pf.ident;
        quote! { #id => { (*h).#fi.set(value); 1 } }
    }).collect();

    // ── Final output ──────────────────────────────────────────────────────────

    Ok(quote! {
        // The (possibly modified) struct definition (with #[param] and #[state] attrs removed)
        #input

        // Static metadata
        #(#meta_consts)*

        #[doc(hidden)]
        static #param_defs_ident: [&'static ::gawain_core::ParamMeta; #param_count] = [
            #(#meta_refs),*
        ];

        impl Default for #struct_ident {
            fn default() -> Self {
                Self {
                    #(#default_param_inits)*
                    // All other fields must implement Default
                    #(#all_non_param_fields: Default::default(),)*
                }
            }
        }

        impl ::gawain_core::GawainPlugin<#block_n> for #struct_ident {
            fn name() -> &'static str { #struct_name }
            fn version() -> (u16, u16, u16) { (#ver_maj, #ver_min, #ver_patch) }

            fn param_defs() -> &'static [&'static ::gawain_core::ParamMeta] {
                &#param_defs_ident
            }

            fn get_param(&self, id: &str) -> Option<f32> {
                match id {
                    #(#get_arms)*
                    _ => None,
                }
            }

            fn set_param(&mut self, id: &str, value: f32) -> bool {
                match id {
                    #(#set_arms)*
                    _ => false,
                }
            }

            fn create(sample_rate: f32) -> Self {
                let mut p = Self::default();
                p.sample_rate = sample_rate;
                p
            }
        }

        impl ::gawain_core::AudioProcessor<#block_n> for #struct_ident {
            fn process(
                &mut self,
                ctx:    &::gawain_core::ProcessContext,
                stream: &mut ::gawain_core::SignalStream<#block_n>,
            ) {
                self.audio_process(ctx, stream);
            }

            fn reset(&mut self) {
                #(#reset_stmts)*
            }
        }

        #[cfg(feature = "c-abi")]
        #[allow(non_snake_case, unused_unsafe)]
        mod #c_abi_mod_ident {
            use super::*;
            use ::std::ffi::CStr;
            use ::std::os::raw::{c_char, c_float, c_uint};
            use ::gawain_core::{AudioProcessor, GawainPlugin, ProcessContext, SignalStream};

            const BLOCK_SIZE: usize = #block_n;

            #[no_mangle]
            pub extern "C" fn gawain_create(sample_rate: c_float) -> *mut #struct_ident {
                Box::into_raw(Box::new(<#struct_ident as GawainPlugin<BLOCK_SIZE>>::create(sample_rate)))
            }

            #[no_mangle]
            pub unsafe extern "C" fn gawain_destroy(h: *mut #struct_ident) {
                if !h.is_null() { drop(Box::from_raw(h)); }
            }

            #[no_mangle]
            pub unsafe extern "C" fn gawain_process(
                h:      *mut #struct_ident,
                input:  *const c_float,
                output: *mut c_float,
                frames: c_uint,
            ) {
                if h.is_null() || input.is_null() || output.is_null() { return; }
                let h      = &mut *h;
                let frames = frames as usize;
                let ctx    = ProcessContext::new(h.sample_rate, BLOCK_SIZE);
                let input  = ::std::slice::from_raw_parts(input, frames);
                let out    = ::std::slice::from_raw_parts_mut(output, frames);
                let mut offset = 0usize;
                while offset < frames {
                    let chunk = (frames - offset).min(BLOCK_SIZE);
                    let mut block = SignalStream::<BLOCK_SIZE>::silence();
                    block.as_mut_slice()[..chunk].copy_from_slice(&input[offset..offset + chunk]);
                    <#struct_ident as AudioProcessor<BLOCK_SIZE>>::process(h, &ctx, &mut block);
                    out[offset..offset + chunk].copy_from_slice(&block.as_slice()[..chunk]);
                    offset += chunk;
                }
            }

            #[no_mangle]
            pub unsafe extern "C" fn gawain_set_param(
                h:     *mut #struct_ident,
                name:  *const c_char,
                value: c_float,
            ) -> c_uint {
                if h.is_null() || name.is_null() { return 0; }
                let key = CStr::from_ptr(name).to_str().unwrap_or("");
                match key {
                    #(#set_param_c_arms)*
                    _ => 0,
                }
            }

            #[no_mangle]
            pub unsafe extern "C" fn gawain_param_count(_h: *const #struct_ident) -> c_uint {
                #param_count as c_uint
            }
        }
    })
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn parse_version(s: &str) -> syn::Result<(u16, u16, u16)> {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 3 {
        return Err(syn::Error::new(proc_macro2::Span::call_site(),
            format!("version must be 'major.minor.patch', got '{s}'")));
    }
    let parse = |p: &str| p.parse::<u16>().map_err(|_|
        syn::Error::new(proc_macro2::Span::call_site(), format!("invalid version part '{p}'")));
    Ok((parse(parts[0])?, parse(parts[1])?, parse(parts[2])?))
}

fn unit_token(unit: &str) -> proc_macro2::TokenStream {
    match unit {
        "Hz" | "hz"  => quote! { ::gawain_core::ParamUnit::Hz },
        "ms" | "Ms"  => quote! { ::gawain_core::ParamUnit::Ms },
        "s"  | "sec" => quote! { ::gawain_core::ParamUnit::Seconds },
        "%"  | "pct" | "percent" => quote! { ::gawain_core::ParamUnit::Percent },
        "dB" | "db"  => quote! { ::gawain_core::ParamUnit::Db },
        "st" | "semitones" => quote! { ::gawain_core::ParamUnit::Semitones },
        _    => quote! { ::gawain_core::ParamUnit::None },
    }
}

fn curve_token(curve: &str, _has_braces: bool) -> proc_macro2::TokenStream {
    match curve {
        "log" | "logarithmic"   => quote! { ::gawain_core::CurveKind::Logarithmic },
        "sqrt" | "square_root"  => quote! { ::gawain_core::CurveKind::SquareRoot },
        _                       => quote! { ::gawain_core::CurveKind::Linear },
    }
}

fn to_title_case(s: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if c == '_' {
            out.push(' ');
        } else if i == 0 {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
    }
    out
}
