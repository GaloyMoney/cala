//! The shape of an async service function. Creusot 0.15 does not translate
//! `async` ("async is not yet supported"), so this module is marked `#[trusted]`
//! for Creusot (on the `mod` item in `lib.rs`) and nothing in it is verified.
//! The decision it makes lives in the synchronous `accrue`, which is.

use errlanes::{Fail, Fault, lanes};
use errlanes_money::Money;

use crate::{SettlementRejection, accrue};

/// Stands for a repository read.
pub async fn load_principal(units: u128) -> Result<Money, Fault<lanes!(Transient, Fatal)>> {
    Ok(Money { units, currency: 1 })
}

/// IO in the async shell, then the verified synchronous core.
pub async fn accrue_interest(
    units: u128,
    interest: Money,
) -> Result<Money, Fail<SettlementRejection, lanes!(Transient, Fatal)>> {
    let loaded = load_principal(units).await;
    accrue(loaded, interest)
}

#[cfg(test)]
mod tests {
    use std::{
        future::Future,
        pin::pin,
        task::{Context, Poll, Waker},
    };

    use super::*;

    /// Enough of an executor for futures that never wait.
    fn ready<F: Future>(future: F) -> F::Output {
        let mut cx = Context::from_waker(Waker::noop());
        match pin!(future).poll(&mut cx) {
            Poll::Ready(output) => output,
            Poll::Pending => panic!("future was not ready"),
        }
    }

    #[test]
    fn shell_calls_the_core() {
        let interest = Money {
            units: 2,
            currency: 1,
        };
        assert_eq!(ready(accrue_interest(1, interest)).unwrap().units, 3);
        assert!(matches!(
            ready(accrue_interest(u128::MAX, interest)),
            Err(Fail::Rejected(SettlementRejection::TotalOverflow))
        ));
    }
}
