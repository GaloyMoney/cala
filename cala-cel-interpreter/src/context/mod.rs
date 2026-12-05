use std::borrow::Cow;

use cel::Context;
use es_entity::clock::{Clock, ClockHandle};

use crate::{builtins, value::CelValue};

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
        let mut inner = Context::default();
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

    #[test]
    fn every_function_registers() {
        let (_, unregistered) = CelContext::build(Clock::handle().clone());
        assert!(unregistered.is_empty(), "unregistered: {unregistered:?}");
    }
}
