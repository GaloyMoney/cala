#![cfg_attr(feature = "fail-on-warnings", deny(warnings))]
#![cfg_attr(feature = "fail-on-warnings", deny(clippy::all))]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::unimplemented,
        clippy::todo,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
    )
)]

pub mod account;
pub mod account_set;
pub mod balance;
pub mod calculation;
pub mod dimension;
pub mod entry;
pub mod journal;
pub mod outbox;
pub mod param;
pub mod primitives;
pub mod transaction;
pub mod tx_template;
pub mod velocity;
