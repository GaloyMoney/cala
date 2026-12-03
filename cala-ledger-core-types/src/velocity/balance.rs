use cala_money::SignedDecimal;

pub use crate::dimension::Window;
use crate::{balance::BalanceSnapshot, primitives::*};

pub struct VelocityBalance {
    pub control_id: VelocityControlId,
    pub limit_id: VelocityLimitId,
    pub spent: SignedDecimal,
    pub remaining: SignedDecimal,
    pub currency: Currency,
    pub balance: BalanceSnapshot,
}
