#![no_main]

use cala_ledger::money::SignedDecimal;
use cala_types::{
    balance::BalanceSnapshot,
    primitives::{DebitOrCredit, Layer},
};
use libfuzzer_sys::fuzz_target;

const LAYERS: [Layer; 3] = [Layer::Settled, Layer::Pending, Layer::Encumbrance];
const DIRECTIONS: [DebitOrCredit; 2] = [DebitOrCredit::Debit, DebitOrCredit::Credit];

/// The debit and credit totals of one layer, as they arrive in the input.
#[derive(serde::Deserialize)]
struct LayerTotals {
    dr_balance: SignedDecimal,
    cr_balance: SignedDecimal,
}

// An account balance derives layer/direction math (settled, pending,
// encumbrance and the available rollups) from a BalanceSnapshot. Snapshots
// come from the DB and from API input, so arbitrary decimals must never panic:
// totals whose derived values do not fit are rejected when the snapshot is
// built (an `Overflow` rejection, or a decode error when deserialising), and every
// read of a built snapshot is total (README finding 5).
fuzz_target!(|data: &[u8]| {
    // Three arbitrary layers, built into an account balance and read.
    if let Ok((settled, pending, encumbrance)) =
        serde_json::from_slice::<(LayerTotals, LayerTotals, LayerTotals)>(data)
    {
        for direction in DIRECTIONS {
            cala_ledger::fuzz::account_balance(
                direction,
                [
                    settled.dr_balance,
                    settled.cr_balance,
                    pending.dr_balance,
                    pending.cr_balance,
                    encumbrance.dr_balance,
                    encumbrance.cr_balance,
                ],
            );
        }
    }

    // The stored form: deserialising may reject, reading may not panic.
    let Ok(snapshot) = serde_json::from_slice::<BalanceSnapshot>(data) else {
        return;
    };
    let totals = snapshot.totals();
    for layer in LAYERS {
        let cumulative_dr = totals.cumulative_dr(layer).value();
        let _ = totals.cumulative_cr(layer);
        let _ = snapshot.cumulative_stamp(layer);
        for direction in DIRECTIONS {
            let balances = totals.normalized(direction);
            let _ = balances.net(layer).value();
            let limit = balances.available(layer).value();
            assert!(!balances.exceeds(layer, limit));
            let _ = balances.exceeds(layer, cumulative_dr);
        }
    }
    let _ = totals.try_diff(&totals);

    // The direction may also arrive over the wire; deserialize it too.
    if let Ok(direction) = serde_json::from_slice::<DebitOrCredit>(data) {
        cala_ledger::fuzz::account_balance(
            direction,
            [
                totals.dr(Layer::Settled).value(),
                totals.cr(Layer::Settled).value(),
                totals.dr(Layer::Pending).value(),
                totals.cr(Layer::Pending).value(),
                totals.dr(Layer::Encumbrance).value(),
                totals.cr(Layer::Encumbrance).value(),
            ],
        );
    }
});
