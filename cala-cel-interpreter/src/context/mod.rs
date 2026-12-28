use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

use cel::{Context, Env};
use es_entity::clock::{Clock, ClockHandle};

use crate::{builtins, value::CelValue};

fn stdlib_env() -> &'static Arc<Env> {
    static ENV: OnceLock<Arc<Env>> = OnceLock::new();
    ENV.get_or_init(|| Arc::new(Env::stdlib()))
}

pub struct CelContext {
    inner: Context<'static, 'static>,
    clock: ClockHandle,
    debug_vars: Vec<(String, CelValue)>,
}

impl CelContext {
    pub fn add_variable(&mut self, name: impl Into<Cow<'static, str>>, value: impl Into<CelValue>) {
        let name = name.into();
        let name_string = name.to_string();
        let value = value.into();
        self.inner
            .add_variable_from_value(name_string.clone(), value.clone().into_cel_value());
        self.debug_vars.push((name_string, value));
    }

    pub(crate) fn inner(&self) -> &Context<'static, 'static> {
        &self.inner
    }

    pub fn debug_context(&self) -> String {
        if self.debug_vars.is_empty() {
            String::new()
        } else {
            self.debug_vars
                .iter()
                .map(|(name, value)| format!("{name}={value:?}"))
                .collect::<Vec<_>>()
                .join(", ")
        }
    }

    pub fn new() -> Self {
        Self::new_with_clock(Clock::handle().clone())
    }

    /// The names and functions registered are literals, and `add_function`
    /// fails only for a name the cel environment declares as a built-in
    /// overload, which none of them is: a failure cannot depend on run-time
    /// input, and `every_function_registers` fails on one. Should one happen
    /// all the same, it is logged as an error and the context is returned
    /// without that function; an expression calling it is then rejected.
    pub fn new_with_clock(clock: ClockHandle) -> Self {
        let (context, unregistered) = Self::build(clock);
        for function in unregistered {
            tracing::error!(function, "a CEL function could not be registered");
        }
        context
    }

    /// The context, and the names of the functions that failed to register.
    fn build(clock: ClockHandle) -> (Self, Vec<&'static str>) {
        let mut inner = Context::with_env(Arc::clone(stdlib_env()));
        let mut unregistered = Vec::new();

        macro_rules! register {
            ($name:literal, $function:expr) => {
                if inner.add_function($name, $function).is_err() {
                    unregistered.push($name);
                }
            };
        }

        let date_clock = clock.clone();
        register!("date", move |args| builtins::date(date_clock.clone(), args));
        register!("uuid", builtins::uuid);
        register!("decimal", builtins::decimal);
        register!("decimal.Add", builtins::decimal_add);
        register!("decimal.Sub", builtins::decimal_sub);
        register!("decimal.Mul", builtins::decimal_mul);
        register!("decimal.Cmp", builtins::decimal_cmp);
        register!("format", builtins::timestamp_format);

        let context = Self {
            inner,
            clock,
            debug_vars: Vec::new(),
        };
        (context, unregistered)
    }
}

impl Default for CelContext {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for CelContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CelContext")
            .field("debug_vars", &self.debug_vars)
            .field("clock", &self.clock)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CelExpression;

    #[test]
    fn every_function_registers() {
        let (_, unregistered) = CelContext::build(Clock::handle().clone());
        assert!(unregistered.is_empty(), "unregistered: {unregistered:?}");
    }

    #[test]
    fn shared_stdlib_env_keeps_per_context_clock_and_variables_isolated() {
        let t1 = chrono::DateTime::parse_from_rfc3339("2025-01-15T12:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let t2 = chrono::DateTime::parse_from_rfc3339("2026-06-20T12:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let (clock1, _) = ClockHandle::manual_at(t1);
        let (clock2, _) = ClockHandle::manual_at(t2);

        let mut ctx1 = CelContext::new_with_clock(clock1);
        ctx1.add_variable("tag", "first");
        let mut ctx2 = CelContext::new_with_clock(clock2);
        ctx2.add_variable("tag", "second");

        let date_expr: CelExpression = "date().format('%Y-%m-%d')".parse().unwrap();
        let tag_expr: CelExpression = "tag".parse().unwrap();

        assert_eq!(
            date_expr.try_evaluate::<String>(&ctx1).unwrap(),
            "2025-01-15"
        );
        assert_eq!(
            date_expr.try_evaluate::<String>(&ctx2).unwrap(),
            "2026-06-20"
        );
        assert_eq!(tag_expr.try_evaluate::<String>(&ctx1).unwrap(), "first");
        assert_eq!(tag_expr.try_evaluate::<String>(&ctx2).unwrap(), "second");
    }
}
