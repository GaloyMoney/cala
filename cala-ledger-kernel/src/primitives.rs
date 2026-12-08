//! The direction of an entry and the layer it is posted on.
//!
//! Under Creusot, `PartialEq` is written by hand against a `DeepModel`, as
//! `cala-money` does for `CurrencyCode`; a normal build uses the standard
//! derive. Kernel code branches on these enums with `match`, so no proof
//! depends on `PartialEq`. The serde, sqlx, strum and schemars derives are
//! behind the cargo features of the same name and are outside the Creusot run.

#[cfg(creusot)]
use creusot_std::{logic::Int, macros::*, model::DeepModel};

// Whether an entry debits or credits its account. Not a doc comment: the
// JSON schema derive would add it to the event schemas.
#[derive(Default, Debug, Clone, Copy, Eq)]
#[cfg_attr(not(creusot), derive(PartialEq))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "sqlx", derive(sqlx::Type))]
#[cfg_attr(feature = "strum", derive(strum::Display, strum::EnumString))]
#[cfg_attr(
    feature = "sqlx",
    sqlx(type_name = "DebitOrCredit", rename_all = "snake_case")
)]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum DebitOrCredit {
    Debit,
    #[default]
    Credit,
}

// The layer of a balance an entry is posted on. Not a doc comment, as above.
#[derive(Default, Debug, Clone, Copy, Eq)]
#[cfg_attr(not(creusot), derive(PartialEq, Hash))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "sqlx", derive(sqlx::Type))]
#[cfg_attr(feature = "sqlx", sqlx(type_name = "Layer", rename_all = "snake_case"))]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum Layer {
    #[default]
    Settled,
    Pending,
    Encumbrance,
}

#[cfg(creusot)]
impl DeepModel for DebitOrCredit {
    type DeepModelTy = Int;

    #[logic(open)]
    fn deep_model(self) -> Int {
        match self {
            DebitOrCredit::Debit => 0,
            DebitOrCredit::Credit => 1,
        }
    }
}

#[cfg(creusot)]
impl PartialEq for DebitOrCredit {
    #[ensures(result == (self.deep_model() == other.deep_model()))]
    fn eq(&self, other: &Self) -> bool {
        matches!(
            (*self, *other),
            (DebitOrCredit::Debit, DebitOrCredit::Debit)
                | (DebitOrCredit::Credit, DebitOrCredit::Credit)
        )
    }
}

#[cfg(creusot)]
impl DeepModel for Layer {
    type DeepModelTy = Int;

    #[logic(open)]
    fn deep_model(self) -> Int {
        match self {
            Layer::Settled => 0,
            Layer::Pending => 1,
            Layer::Encumbrance => 2,
        }
    }
}

#[cfg(creusot)]
impl PartialEq for Layer {
    #[ensures(result == (self.deep_model() == other.deep_model()))]
    fn eq(&self, other: &Self) -> bool {
        matches!(
            (*self, *other),
            (Layer::Settled, Layer::Settled)
                | (Layer::Pending, Layer::Pending)
                | (Layer::Encumbrance, Layer::Encumbrance)
        )
    }
}
