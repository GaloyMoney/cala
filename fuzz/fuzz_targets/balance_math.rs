#![no_main]

use cala_types::{
    balance::{BalanceAmount, BalanceSnapshot},
    primitives::{DebitOrCredit, Layer},
};
use libfuzzer_sys::fuzz_target;

const LAYERS: [Layer; 3] = [Layer::Settled, Layer::Pending, Layer::Encumbrance];
const DIRECTIONS: [DebitOrCredit; 2] = [DebitOrCredit::Debit, DebitOrCredit::Credit];

// An account balance derives layer/direction math (settled, pending,
// encumbrance and the available rollups) from a BalanceSnapshot. Snapshots
// come from the DB and from API input, so arbitrary decimals must never panic:
// totals whose derived values do not fit are rejected when the snapshot is
// built (a `MoneyRejection`, or a decode error when deserialising), and every
// read of a built snapshot is total (README finding 5).
fuzz_target!(|data: &[u8]| {
    // Three arbitrary layers, built into an account balance and read.
    if let Ok((settled, pending, encumbrance)) =
        serde_json::from_slice::<(BalanceAmount, BalanceAmount, BalanceAmount)>(data)
    {
        for direction in DIRECTIONS {
            cala_ledger::fuzz::account_balance(
                direction,
                settled.clone(),
                pending.clone(),
                encumbrance.clone(),
            );
        }
    }

    // The stored form: deserialising may reject, reading may not panic.
    let Ok(snapshot) = serde_json::from_slice::<BalanceSnapshot>(data) else {
        return;
    };
    for layer in LAYERS {
        let available = snapshot.available(layer);
        for direction in DIRECTIONS {
            let _ = snapshot.net(layer, direction);
            let limit = snapshot.net_available(layer, direction);
            assert!(!snapshot.exceeds(layer, direction, limit));
            let _ = snapshot.exceeds(layer, direction, available.dr_balance);
        }
    }
    let _ = snapshot.clone().try_diff(&snapshot);

    // The direction may also arrive over the wire; deserialize it too.
    if let Ok(direction) = serde_json::from_slice::<DebitOrCredit>(data) {
        cala_ledger::fuzz::account_balance(
            direction,
            snapshot.settled(),
            snapshot.pending(),
            snapshot.encumbrance(),
        );
    }
});
