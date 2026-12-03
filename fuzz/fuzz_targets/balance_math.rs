#![no_main]

use cala_types::{
    balance::BalanceSnapshot,
    primitives::{DebitOrCredit, Layer},
};
use libfuzzer_sys::fuzz_target;

// An account balance derives layer/direction math (settled, pending,
// encumbrance and the available rollups) from a BalanceSnapshot. Snapshots
// come from the DB and from API input, so arbitrary decimals must never panic:
// a value that does not fit is a `MoneyRejection`, never an overflow panic
// (README finding 5).
fuzz_target!(|data: &[u8]| {
    let Ok(snapshot) = serde_json::from_slice::<BalanceSnapshot>(data) else {
        return;
    };

    for direction in [DebitOrCredit::Debit, DebitOrCredit::Credit] {
        cala_ledger::fuzz::account_balance(direction, snapshot.clone());
        let _ = snapshot.derive(direction);
    }
    let _ = snapshot.check_derivable();

    // BalanceSnapshot::available rolls the debit and credit totals up across
    // layers; that is where finding 5's overflow lived.
    for layer in [Layer::Settled, Layer::Pending, Layer::Encumbrance] {
        let _ = snapshot.available(layer);
    }

    // The direction may also arrive over the wire; deserialize it too.
    if let Ok(direction) = serde_json::from_slice::<DebitOrCredit>(data) {
        cala_ledger::fuzz::account_balance(direction, snapshot);
    }
});
