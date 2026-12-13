//! Shared Tera engine + context builders.
//!
//! Both contexts expose `system.*` and `yui.*`; `template_context` also
//! includes the user-defined `vars.*`.

use serde::Serialize;
use teravars::{Context, Engine as TeraEngine, Kwargs, State, TeraError, TeraResult, Value};

use crate::Result;
use crate::vars::YuiVars;

pub struct Engine {
    tera: TeraEngine,
}

impl Engine {
    pub fn new() -> Self {
        // Keep yui's empty-string fallback for unset env vars.
        let mut tera = TeraEngine::new();
        tera.register_function("env", env_fn);
        Self { tera }
    }

    pub fn render(&mut self, src: &str, ctx: &Context) -> Result<String> {
        // teravars::Engine::render already flattens Tera's nested error chain
        // into its message (the reason — `variable '…' not found in context`,
        // etc. — reaches the user), so no manual source-walk is needed here.
        self.tera
            .render(src, ctx)
            .map_err(|e| crate::Error::Template(e.to_string()))
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

/// `env(name="VAR", default="…")` — read an env var, return `default` (or empty
/// string) when unset. Returning a string (rather than null) keeps `default`
/// arg simple; callers can also chain Tera's `default` filter.
fn env_fn(kwargs: Kwargs, _state: &State) -> TeraResult<Value> {
    let name = kwargs
        .get::<&str>("name")?
        .ok_or_else(|| TeraError::message("env(name=…): missing or non-string 'name'"))?;
    let default = kwargs.get::<Value>("default")?;
    match std::env::var(name) {
        Ok(v) => Ok(Value::from(v)),
        Err(_) => Ok(default.unwrap_or_else(|| Value::from(""))),
    }
}

pub fn config_context(yui: &YuiVars) -> Context {
    let mut ctx = teravars::system_context();
    ctx.insert("yui", yui);
    ctx
}

pub fn template_context<V: Serialize>(yui: &YuiVars, vars: &V) -> Context {
    let mut ctx = config_context(yui);
    ctx.insert("vars", vars);
    ctx
}

/// `template_context` plus self-referencing placeholders for the
/// hook script vars (`script_path` / `script_dir` / `script_name` /
/// `script_stem` / `script_ext`). Use this *only* for the
/// config-load Tera pass, where those tokens haven't been bound
/// yet but should survive verbatim so the hook executor can
/// resolve them at run time.
///
/// Why a separate builder rather than seeding the placeholders in
/// `template_context` itself: dotfile (`*.tera`) rendering uses
/// `template_context` too, and a typo'd `{{ script_path }}` in a
/// dotfile should surface as "Variable not found in context"
/// rather than silently rendering to the literal `{{ script_path }}`.
/// Keeping the placeholders carve-out config-only preserves that
/// loud failure for dotfiles.
pub fn config_render_context<V: Serialize>(yui: &YuiVars, vars: &V) -> Context {
    let mut ctx = template_context(yui, vars);
    for placeholder in [
        "script_path",
        "script_dir",
        "script_name",
        "script_stem",
        "script_ext",
    ] {
        ctx.insert(placeholder, &format!("{{{{ {placeholder} }}}}"));
    }
    ctx
}

/// Evaluate a Tera expression as a truthy/falsy boolean. Accepts either a
/// bare expression (`yui.os == 'linux'`) or a pre-wrapped one
/// (`{{ yui.os == 'linux' }}`); used wherever the user writes a `when`
/// condition (mount entry, render rule, marker link, file-header).
pub fn eval_truthy(expr: &str, engine: &mut Engine, ctx: &Context) -> Result<bool> {
    let trimmed = expr.trim_start();
    let to_render = if trimmed.starts_with("{{") || trimmed.starts_with("{%") {
        expr.to_string()
    } else {
        format!("{{{{ {expr} }}}}")
    };
    let out = engine.render(&to_render, ctx)?;
    let s = out.trim();
    Ok(s.eq_ignore_ascii_case("true") || s == "1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use camino::Utf8Path;

    fn vars() -> YuiVars {
        YuiVars {
            os: "linux".into(),
            arch: "x86_64".into(),
            host: "test".into(),
            user: "u".into(),
            source: "/dotfiles".into(),
        }
    }

    #[test]
    fn renders_yui_vars() {
        let mut e = Engine::new();
        let ctx = config_context(&vars());
        let out = e
            .render("os={{ yui.os }}, arch={{ yui.arch }}", &ctx)
            .unwrap();
        assert_eq!(out, "os=linux, arch=x86_64");
    }

    #[test]
    fn env_function_with_default() {
        // SAFETY: single-threaded test, no other env access in this case.
        unsafe { std::env::remove_var("YUI_TEST_UNSET_VAR") };
        let mut e = Engine::new();
        let ctx = config_context(&vars());
        let out = e
            .render(
                "{{ env(name='YUI_TEST_UNSET_VAR', default='fallback') }}",
                &ctx,
            )
            .unwrap();
        assert_eq!(out, "fallback");
    }

    #[test]
    fn env_function_unset_without_default_is_empty() {
        // The load-bearing reason yui keeps a custom `env` instead of teravars'
        // built-in (which errors on an unset var): no `default` + unset must
        // render to an empty string, so cross-platform configs referencing a
        // var that only exists on another OS — e.g. `env(name='LOCALAPPDATA')`
        // on Linux — don't fail the whole render.
        // SAFETY: single-threaded test, no other env access in this case.
        unsafe { std::env::remove_var("YUI_TEST_UNSET_NO_DEFAULT") };
        let mut e = Engine::new();
        let ctx = config_context(&vars());
        let out = e
            .render("[{{ env(name='YUI_TEST_UNSET_NO_DEFAULT') }}]", &ctx)
            .unwrap();
        assert_eq!(out, "[]");
    }

    #[test]
    fn standard_os_predicates_match_the_host() {
        let mut e = Engine::new();
        let ctx = config_context(&vars());
        for (predicate, os) in [
            ("is_windows()", "windows"),
            ("is_linux()", "linux"),
            ("is_mac()", "macos"),
        ] {
            assert_eq!(
                eval_truthy(predicate, &mut e, &ctx).unwrap(),
                std::env::consts::OS == os,
                "{predicate}"
            );
        }
    }

    #[test]
    fn boolean_expression_renders_to_true_or_false() {
        let mut e = Engine::new();
        let ctx = config_context(&vars());
        let out = e.render("{{ yui.os == 'linux' }}", &ctx).unwrap();
        assert_eq!(out, "true");
        let out = e.render("{{ yui.os == 'windows' }}", &ctx).unwrap();
        assert_eq!(out, "false");
    }

    #[test]
    fn template_context_exposes_user_vars() {
        let mut e = Engine::new();
        let mut user_vars = toml::Table::new();
        user_vars.insert("greet".into(), toml::Value::String("hi".into()));
        let ctx = template_context(&vars(), &user_vars);
        let out = e.render("{{ vars.greet }} {{ yui.user }}", &ctx).unwrap();
        assert_eq!(out, "hi u");
        // ensure the camino import isn't unused
        let _: &Utf8Path = Utf8Path::new(".");
    }

    /// Bare `template_context` (used by dotfile / status / list /
    /// apply rendering) deliberately does NOT seed the hook
    /// `script_*` placeholders — a typo'd `{{ script_path }}` in a
    /// `*.tera` dotfile must error loudly so the user catches the
    /// mistake instead of silently emitting a literal `{{ script_path }}`
    /// into the rendered output.
    #[test]
    fn dotfile_render_errors_on_undefined_script_path() {
        let mut e = Engine::new();
        let user_vars = toml::Table::new();
        let ctx = template_context(&vars(), &user_vars);
        let err = e
            .render("hello {{ script_path }}", &ctx)
            .expect_err("dotfile render must reject undefined script_path");
        assert!(format!("{err}").contains("script_path"), "{err}");
    }

    /// `config_render_context`, on the other hand, is used by the
    /// config-load pass and seeds `script_*` as self-references so
    /// `[[hook]] args = ["{{ script_path }}"]` survives Tera intact.
    #[test]
    fn config_render_context_preserves_script_path_placeholder() {
        let mut e = Engine::new();
        let user_vars = toml::Table::new();
        let ctx = config_render_context(&vars(), &user_vars);
        let out = e.render("hello {{ script_path }}", &ctx).unwrap();
        assert_eq!(out, "hello {{ script_path }}");
    }
}
