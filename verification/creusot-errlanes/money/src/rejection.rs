//! The rejection type, in its own module so that the module can be marked
//! `#[trusted]` for Creusot (on the `mod` item in `lib.rs`):
//! `errlanes::Rejection` generates code that Creusot 0.15 cannot translate. See
//! `verification/REPORT.md`.

#[derive(Debug, errlanes::Rejection)]
pub enum MoneyRejection {
    #[rejection(code = "MONEY_OVERFLOW")]
    Overflow,
    #[rejection(code = "MONEY_CURRENCY_MISMATCH")]
    CurrencyMismatch,
}

// The derived `PartialEq` on the generated code enum has to refine Creusot's
// contract for `PartialEq::eq`, which is stated over the deep model.
#[cfg(creusot)]
impl creusot_std::model::DeepModel for MoneyRejectionCode {
    type DeepModelTy = creusot_std::logic::Int;

    #[creusot_std::macros::logic]
    fn deep_model(self) -> creusot_std::logic::Int {
        match self {
            MoneyRejectionCode::Overflow => 0,
            MoneyRejectionCode::CurrencyMismatch => 1,
        }
    }
}
