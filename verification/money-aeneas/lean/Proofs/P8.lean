/-
P8 (stretch): the 128-bit `mul_div` with a 256-bit intermediate.
-/
import Proofs.Raw
import Mathlib.Tactic.LinearCombination
open Aeneas Aeneas.Std Result ControlFlow

namespace money_aeneas.proofs
open money_aeneas

theorem LOW_64_val : raw.LOW_64.val = 2 ^ 64 - 1 := by
  unfold raw.LOW_64; rfl

theorem mask_val (x : Std.U128) : (x &&& raw.LOW_64).val = x.val % 2 ^ 64 := by
  rw [UScalar.val_and, LOW_64_val, Nat.and_two_pow_sub_one_eq_mod]

theorem mul_64_le_max (x y : Nat) (hx : x < 2 ^ 64) (hy : y < 2 ^ 64) : x * y ≤ U128.max := by
  have : x * y ≤ (2 ^ 64 - 1) * (2 ^ 64 - 1) := Nat.mul_le_mul (by omega) (by omega)
  rw [U128_max_eq]; omega

/-- The schoolbook identity behind `mul_wide`, over `Nat` with `X = 2^64`. -/
theorem wide_identity (a0 a1 b0 b1 q00 r00 q01 r01 q10 r10 qm rm : Nat)
    (e00 : 2 ^ 64 * q00 + r00 = a0 * b0)
    (e01 : 2 ^ 64 * q01 + r01 = a0 * b1)
    (e10 : 2 ^ 64 * q10 + r10 = a1 * b0)
    (em : 2 ^ 64 * qm + rm = q00 + r01 + r10) :
    (a1 * b1 + q01 + q10 + qm) * 2 ^ 128 + (r00 + rm * 2 ^ 64) =
      (a1 * 2 ^ 64 + a0) * (b1 * 2 ^ 64 + b0) := by
  zify at *
  linear_combination (2 ^ 64 : ℤ) * e01 + (2 ^ 64 : ℤ) * e10 + e00 + (2 ^ 64 : ℤ) * em

/-- `mul_wide` is exact: `high * 2^128 + low = a * b`. -/
@[step]
theorem mul_wide_spec (a b : Std.U128) :
    raw.mul_wide a b ⦃ r => r.1.val * 2 ^ 128 + r.2.val = a.val * b.val ⦄ := by
  unfold raw.mul_wide
  have ha : a.val < 2 ^ 128 := by scalar_tac
  have hb : b.val < 2 ^ 128 := by scalar_tac
  have h128 := U128_max_eq
  let* ⟨ a0, a0_post, _ ⟩ ← UScalar.and_spec
  let* ⟨ a1, a1_post, _ ⟩ ← U128.ShiftRight_IScalar_spec
  let* ⟨ b0, b0_post, _ ⟩ ← UScalar.and_spec
  let* ⟨ b1, b1_post, _ ⟩ ← U128.ShiftRight_IScalar_spec
  rw [mask_val] at a0_post b0_post
  simp only [Nat.shiftRight_eq_div_pow] at a1_post b1_post
  have ha0 : a0.val < 2 ^ 64 := by rw [a0_post]; exact Nat.mod_lt _ (by positivity)
  have hb0 : b0.val < 2 ^ 64 := by rw [b0_post]; exact Nat.mod_lt _ (by positivity)
  have ha1 : a1.val < 2 ^ 64 := by
    rw [a1_post, Nat.div_lt_iff_lt_mul (by positivity)]; omega
  have hb1 : b1.val < 2 ^ 64 := by
    rw [b1_post, Nat.div_lt_iff_lt_mul (by positivity)]; omega
  have m00 := mul_64_le_max _ _ ha0 hb0
  have m01 := mul_64_le_max _ _ ha0 hb1
  have m10 := mul_64_le_max _ _ ha1 hb0
  have m11 := mul_64_le_max _ _ ha1 hb1
  let* ⟨ p00, p00_post ⟩ ← U128.mul_spec
  let* ⟨ p01, p01_post ⟩ ← U128.mul_spec
  let* ⟨ p10, p10_post ⟩ ← U128.mul_spec
  let* ⟨ p11, p11_post ⟩ ← U128.mul_spec
  -- Name the quotient and remainder of each partial product by 2^64.
  have e00 := Nat.div_add_mod p00.val (2 ^ 64)
  have e01 := Nat.div_add_mod p01.val (2 ^ 64)
  have e10 := Nat.div_add_mod p10.val (2 ^ 64)
  have r00 := Nat.mod_lt p00.val (show 0 < 2 ^ 64 by positivity)
  have r01 := Nat.mod_lt p01.val (show 0 < 2 ^ 64 by positivity)
  have r10 := Nat.mod_lt p10.val (show 0 < 2 ^ 64 by positivity)
  let* ⟨ i, i_post, _ ⟩ ← U128.ShiftRight_IScalar_spec
  let* ⟨ i1, i1_post, _ ⟩ ← UScalar.and_spec
  rw [mask_val] at i1_post
  simp only [Nat.shiftRight_eq_div_pow] at i_post
  have hi : i.val < 2 ^ 64 := by
    rw [i_post, Nat.div_lt_iff_lt_mul (by positivity)]; omega
  let* ⟨ i2, i2_post ⟩ ← U128.add_spec
  let* ⟨ i3, i3_post, _ ⟩ ← UScalar.and_spec
  rw [mask_val] at i3_post
  let* ⟨ mid, mid_post ⟩ ← U128.add_spec
  let* ⟨ i4, i4_post, _ ⟩ ← UScalar.and_spec
  let* ⟨ i5, i5_post, _ ⟩ ← UScalar.and_spec
  rw [mask_val] at i4_post i5_post
  have hi5 : i5.val < 2 ^ 64 := by rw [i5_post]; exact Nat.mod_lt _ (by positivity)
  let* ⟨ i6, i6_post, _ ⟩ ← U128.ShiftLeft_IScalar_spec
  let* ⟨ low, low_post, _ ⟩ ← UScalar.or_spec
  let* ⟨ i7, i7_post, _ ⟩ ← U128.ShiftRight_IScalar_spec
  simp only [Nat.shiftRight_eq_div_pow] at i7_post
  -- `low = i4 + i5 * 2^64`: the shift loses nothing and the `|||` is disjoint.
  have hi6 : i6.val = i5.val * 2 ^ 64 := by
    have hs : U128.size = 2 ^ 128 := by simp [U128.size, U128.numBits]
    rw [i6_post, Nat.shiftLeft_eq, hs]
    exact Nat.mod_eq_of_lt (by omega)
  have hi4 : i4.val < 2 ^ 64 := by rw [i4_post]; exact Nat.mod_lt _ (by positivity)
  have hlow : low.val = i4.val + i5.val * 2 ^ 64 := by
    rw [low_post, UScalar.val_or, hi6, Nat.lor_comm, ← Nat.shiftLeft_eq,
      ← Nat.shiftLeft_add_eq_or_of_lt hi4]
    rw [Nat.shiftLeft_eq]; omega
  -- The schoolbook identity, and from it the bound that makes `high` fit.
  have hid := wide_identity a0.val a1.val b0.val b1.val
    (p00.val / 2 ^ 64) (p00.val % 2 ^ 64) (p01.val / 2 ^ 64) (p01.val % 2 ^ 64)
    (p10.val / 2 ^ 64) (p10.val % 2 ^ 64) (mid.val / 2 ^ 64) (mid.val % 2 ^ 64)
    (by rw [← p00_post]; omega) (by rw [← p01_post]; omega) (by rw [← p10_post]; omega)
    (by have := Nat.div_add_mod mid.val (2 ^ 64); rw [← i_post, ← i1_post, ← i3_post]; omega)
  have hab : (a1.val * 2 ^ 64 + a0.val) * (b1.val * 2 ^ 64 + b0.val) = a.val * b.val := by
    rw [a1_post, a0_post, b1_post, b0_post, Nat.div_add_mod', Nat.div_add_mod']
  have hprod : a.val * b.val < 2 ^ 128 * 2 ^ 128 := Nat.mul_lt_mul'' ha hb
  have hH : a1.val * b1.val + p01.val / 2 ^ 64 + p10.val / 2 ^ 64 + mid.val / 2 ^ 64 < 2 ^ 128 := by
    by_contra hc
    have : 2 ^ 128 * 2 ^ 128 ≤
        (a1.val * b1.val + p01.val / 2 ^ 64 + p10.val / 2 ^ 64 + mid.val / 2 ^ 64) * 2 ^ 128 :=
      Nat.mul_le_mul_right _ (by omega)
    omega
  have hp11 : p11.val = a1.val * b1.val := p11_post
  let* ⟨ i8, i8_post ⟩ ← U128.add_spec
  let* ⟨ i9, i9_post, _ ⟩ ← U128.ShiftRight_IScalar_spec
  simp only [Nat.shiftRight_eq_div_pow] at i9_post
  let* ⟨ i10, i10_post ⟩ ← U128.add_spec
  let* ⟨ i11, i11_post, _ ⟩ ← U128.ShiftRight_IScalar_spec
  simp only [Nat.shiftRight_eq_div_pow] at i11_post
  let* ⟨ high, high_post ⟩ ← U128.add_spec
  rw [hlow, high_post, i10_post, i8_post, i11_post, i9_post, i7_post, hp11, i4_post, i5_post,
    ← hab]
  rw [← hid]

/-! ### `div_wide`: shift-subtract long division -/

theorem TOP_BIT_val : raw.TOP_BIT.val = 2 ^ 127 := by
  unfold raw.TOP_BIT; rfl

theorem U128_size_eq : U128.size = 2 ^ 128 := by simp [U128.size, U128.numBits]

/-- Shifting `y < 2^127` left by one and or-ing in a bit is `2 * y + bit`. -/
theorem shl1_or (y bit : Nat) (hy : y < 2 ^ 127) (hb : bit < 2) :
    ((y <<< 1) % 2 ^ 128) ||| bit = 2 * y + bit := by
  have h1 : y <<< 1 = 2 * y := by rw [Nat.shiftLeft_eq]; omega
  rw [Nat.mod_eq_of_lt (by omega), ← Nat.shiftLeft_add_eq_or_of_lt (by omega), h1]

/-- The top `i` bits of `low`, for `i ≤ 128`. -/
def topBits (low i : Nat) : Nat := low / 2 ^ (128 - i)

theorem topBits_succ (low i : Nat) (hi : i < 128) :
    topBits low (i + 1) = 2 * topBits low i + (low / 2 ^ (127 - i)) % 2 := by
  unfold topBits
  have h : 128 - i = (127 - i) + 1 := by omega
  rw [h, Nat.pow_succ, ← Nat.div_div_eq_div_mul]
  have : 128 - (i + 1) = 127 - i := by omega
  rw [this]
  have := Nat.div_add_mod (low / 2 ^ (127 - i)) 2
  omega

/-- The loop invariant of `div_wide` after `i` rounds. -/
def divInv (high low den : Nat) (s : Std.U128 × Std.U128 × Std.U32) : Prop :=
  s.2.2.val ≤ 128 ∧ s.1.val < den ∧ s.2.1.val < 2 ^ s.2.2.val ∧
  s.2.1.val * den + s.1.val = high * 2 ^ s.2.2.val + topBits low s.2.2.val

theorem div_wide_loop_spec (high low den rem quot : Std.U128) (i : Std.U32)
    (hden : 0 < den.val)
    (hinv : divInv high.val low.val den.val (rem, quot, i)) :
    raw.div_wide_loop low den rem quot i ⦃ r =>
      r.1.val < den.val ∧ r.2.val * den.val + r.1.val = high.val * 2 ^ 128 + low.val ⦄ := by
  unfold raw.div_wide_loop
  apply loop.spec_decr_nat (fun s => 128 - s.2.2.val) (divInv high.val low.val den.val)
  · rintro ⟨r, q, j⟩ ⟨hj, hr, hq, he⟩
    simp only at hj hr hq he
    unfold raw.div_wide_loop.body
    have hden128 : den.val < 2 ^ 128 := by scalar_tac
    have hlow128 : low.val < 2 ^ 128 := by scalar_tac
    simp only [step_simps]
    spec_split
    · rename_i hlt
      have hj' : j.val < 128 := by scalar_tac
      let* ⟨ i1, i1_post, _ ⟩ ← U32.sub_spec
      let* ⟨ i2, i2_post, _ ⟩ ← U128.ShiftRight_spec
      let* ⟨ bit, bit_post, _ ⟩ ← UScalar.and_spec
      let* ⟨ i3, i3_post, _ ⟩ ← U128.ShiftRight_IScalar_spec
      let* ⟨ i4, i4_post, _ ⟩ ← UScalar.and_spec
      let* ⟨ i5, i5_post, _ ⟩ ← U128.ShiftLeft_IScalar_spec
      let* ⟨ rem1, rem1_post, _ ⟩ ← UScalar.or_spec
      let* ⟨ i6, i6_post, _ ⟩ ← UScalar.and_spec
      let* ⟨ quot1, quot1_post, _ ⟩ ← U128.ShiftLeft_IScalar_spec
      -- Turn the bit operations into arithmetic.
      have hmax1 : i3.val = 2 ^ 127 - 1 := by
        rw [i3_post]; simp [U128.rMax, Nat.shiftRight_eq_div_pow]
      have hbit : bit.val = (low.val / 2 ^ (127 - j.val)) % 2 := by
        rw [bit_post, UScalar.val_and, i2_post, i1_post, Nat.shiftRight_eq_div_pow]
        simp [Nat.and_one_is_mod]
      have hbit2 : bit.val < 2 := by rw [hbit]; omega
      have hr127 : r.val % 2 ^ 127 < 2 ^ 127 := Nat.mod_lt _ (by positivity)
      have hrem1 : rem1.val = 2 * (r.val % 2 ^ 127) + bit.val := by
        rw [rem1_post, UScalar.val_or, i5_post, i4_post, UScalar.val_and, hmax1,
          Nat.and_two_pow_sub_one_eq_mod, U128_size_eq]
        exact shl1_or _ _ hr127 hbit2
      have hq127 : q.val < 2 ^ 127 := by
        have : 2 ^ j.val ≤ 2 ^ 127 := Nat.pow_le_pow_right (by decide) (by omega)
        omega
      have hquot1 : quot1.val = 2 * q.val := by
        rw [quot1_post, i6_post, UScalar.val_and, hmax1, Nat.and_two_pow_sub_one_eq_mod,
          Nat.mod_eq_of_lt hq127, Nat.shiftLeft_eq, U128_size_eq]
        rw [Nat.mod_eq_of_lt (by omega)]; omega
      have hor1 : (quot1 ||| 1#u128).val = 2 * q.val + 1 := by
        rw [UScalar.val_or, hquot1]
        have := shl1_or q.val 1 hq127 (by decide)
        rw [Nat.shiftLeft_eq, Nat.mod_eq_of_lt (by omega)] at this
        simpa [Nat.mul_comm] using this
      -- Linear facts for omega.
      have hts := topBits_succ low.val j.val hj'
      have hpow : high.val * 2 ^ (j.val + 1) = 2 * (high.val * 2 ^ j.val) := by
        rw [Nat.pow_succ]; ring
      have hq0 : (2 * q.val) * den.val = 2 * (q.val * den.val) := by ring
      have hq1 : (2 * q.val + 1) * den.val = 2 * (q.val * den.val) + den.val := by ring
      have hpj : 2 ^ (j.val + 1) = 2 * 2 ^ j.val := by rw [Nat.pow_succ]; ring
      have htop := TOP_BIT_val
      have hdiv : r.val % 2 ^ 127 + (if 2 ^ 127 ≤ r.val then 2 ^ 127 else 0) = r.val := by
        split <;> omega
      rw [← hbit] at hts
      have hM : core.num.U128.MAX.val = 2 ^ 128 - 1 := by simp [core.num.U128.MAX, U128.rMax]
      by_cases hc : r ≥ raw.TOP_BIT
      · -- Carry: the true remainder is rem1 + 2^128, which is below 2 * den.
        have hc' : 2 ^ 127 ≤ r.val := by scalar_tac
        have hr128 : r.val < 2 ^ 128 := by scalar_tac
        have hmod : r.val % 2 ^ 127 = r.val - 2 ^ 127 := by
          rw [Nat.mod_eq_sub_mod hc', Nat.mod_eq_of_lt (by omega)]
        have hrm : U128.rMax = 2 ^ 128 - 1 := rfl
        rw [if_pos hc]
        let* ⟨ k1, k1_post, _ ⟩ ← U128.sub_spec
        let* ⟨ k2, k2_post ⟩ ← U128.add_spec
        let* ⟨ rem3, rem3_post ⟩ ← U128.add_spec
        let* ⟨ quot3, quot3_post, _ ⟩ ← UScalar.or_spec
        let* ⟨ j1, j1_post ⟩ ← U32.add_spec
        rw [hor1] at quot3_post
        simp only [divInv]
        refine ⟨⟨by scalar_tac, by scalar_tac, ?_, ?_⟩, by scalar_tac⟩
        · rw [j1_post, quot3_post, hpj]; omega
        · rw [j1_post, quot3_post, hq1, hpow, hts]; omega
      · have hc' : r.val < 2 ^ 127 := by scalar_tac
        rw [if_neg hc]
        have hrem1' : rem1.val = 2 * r.val + bit.val := by
          rw [hrem1, Nat.mod_eq_of_lt hc']
        by_cases hd : rem1 ≥ den
        · rw [if_pos hd]
          let* ⟨ rem3, rem3_post ⟩ ← U128.sub_spec
          let* ⟨ quot3, quot3_post, _ ⟩ ← UScalar.or_spec
          let* ⟨ j1, j1_post ⟩ ← U32.add_spec
          rw [hor1] at quot3_post
          simp only [divInv]
          refine ⟨⟨by scalar_tac, by scalar_tac, ?_, ?_⟩, by scalar_tac⟩
          · rw [j1_post, quot3_post, hpj]; omega
          · rw [j1_post, quot3_post, hq1, hpow, hts]; omega
        · rw [if_neg hd]
          let* ⟨ j1, j1_post ⟩ ← U32.add_spec
          simp only [divInv]
          refine ⟨⟨by scalar_tac, by scalar_tac, ?_, ?_⟩, by scalar_tac⟩
          · rw [j1_post, hquot1, hpj]; omega
          · rw [j1_post, hquot1, hq0, hpow, hts]; omega
    · rename_i hgeq
      have hj' : j.val = 128 := by scalar_tac
      simp only [topBits, hj', Nat.sub_self, pow_zero, Nat.div_one] at he
      exact (WP.spec_ok _).mpr ⟨hr, he⟩
  · exact hinv

/-- `div_wide` divides the 256-bit value `high * 2^128 + low` by `den`; `None`
exactly when `den = 0` or the quotient does not fit (`den ≤ high`). -/
@[step]
theorem div_wide_spec (high low den : Std.U128) :
    raw.div_wide high low den ⦃ r =>
      match r with
      | some (q, rem) => high.val < den.val ∧
          q.val * den.val + rem.val = high.val * 2 ^ 128 + low.val ∧ rem.val < den.val
      | none => den.val = 0 ∨ den.val ≤ high.val ⦄ := by
  unfold raw.div_wide
  have hlow : low.val < 2 ^ 128 := by scalar_tac
  split
  · rename_i h; simp only [WP.spec_ok]; left; scalar_tac
  · rename_i h0
    split
    · rename_i h1; simp only [WP.spec_ok]; right; scalar_tac
    · rename_i h1
      have hden : 0 < den.val := by scalar_tac
      have hhd : high.val < den.val := by scalar_tac
      have hinv0 : divInv high.val low.val den.val (high, 0#u128, 0#u32) := by
        simp only [divInv, topBits]
        refine ⟨by simp, hhd, by simp, ?_⟩
        simpa using hlow
      let* ⟨ rem, quot, hr, he ⟩ ← div_wide_loop_spec high low den high 0#u128 0#u32 hden hinv0
      exact ⟨hhd, he, hr⟩

/-- P8: `mul_div` satisfies the contract of `mul_div_64` on `u128`: for `den ≠ 0`,
`Down` is the floor and `Up` the ceiling of `v * n / den`, or `None` when that does
not fit in a `u128`; `den = 0` gives `None`. -/
theorem mul_div_spec (v n den : Std.U128) (rounding : raw.Rounding) :
    raw.mul_div v n den rounding ⦃ r =>
      (den.val = 0 → r = none) ∧
      (den.val ≠ 0 →
        match rounding with
        | .Down =>
          match r with
          | some q => q.val = v.val * n.val / den.val
          | none => U128.max < v.val * n.val / den.val
        | .Up =>
          match r with
          | some q => q.val = ceilDiv (v.val * n.val) den.val
          | none => U128.max < ceilDiv (v.val * n.val) den.val) ⦄ := by
  unfold raw.mul_div
  have h128 := U128_max_eq
  split
  · rename_i h
    simp only [WP.spec_ok]
    refine ⟨fun _ => ?_, fun h' => ?_⟩ <;> simp_all
  · rename_i h0
    have hden : 0 < den.val := by scalar_tac
    let* ⟨ high, low, hl_post ⟩ ← mul_wide_spec
    have hlow : low.val < 2 ^ 128 := by scalar_tac
    let* ⟨ o, o_post ⟩ ← div_wide_spec
    rcases o with _ | ⟨q, rem⟩
    · -- The quotient does not fit: v * n / den ≥ 2^128.
      have hnd : den.val ≤ high.val := by omega
      have hmul : den.val * 2 ^ 128 ≤ high.val * 2 ^ 128 := Nat.mul_le_mul_right _ hnd
      have hgeq : den.val * 2 ^ 128 ≤ v.val * n.val := by
        rw [← hl_post]; exact Nat.le_add_right_of_le hmul
      have hbig : 2 ^ 128 ≤ v.val * n.val / den.val :=
        (Nat.le_div_iff_mul_le hden).mpr (by rw [Nat.mul_comm]; exact hgeq)
      have hceil : v.val * n.val / den.val ≤ ceilDiv (v.val * n.val) den.val := by
        unfold ceilDiv; omega
      cases rounding <;> step*
    · obtain ⟨_, he, hr⟩ := o_post
      rw [hl_post] at he
      -- Uniqueness of division: q and rem are the quotient and remainder.
      have hq : q.val = v.val * n.val / den.val := by
        rw [← he, Nat.mul_comm, Nat.mul_add_div hden, Nat.div_eq_of_lt hr]; simp
      have hrem : rem.val = v.val * n.val % den.val := by
        rw [← he, Nat.mul_comm, Nat.mul_add_mod, Nat.mod_eq_of_lt hr]
      have hc0 : rem.val = 0 → ceilDiv (v.val * n.val) den.val = q.val := by
        intro h; unfold ceilDiv; rw [← hrem, h, hq]; simp
      have hc1 : rem.val ≠ 0 → ceilDiv (v.val * n.val) den.val = q.val + 1 := by
        intro h; unfold ceilDiv; rw [← hrem, hq]; simp [h]
      cases rounding <;> step*
      -- Rounding up with a nonzero remainder: `checked_add q 1`.
      refine ⟨fun h => absurd h (by omega), fun _ => ?_⟩
      rw [hc1 (by scalar_tac)]
      rcases r with _ | s
      · exact r_post
      · exact r_post.2

end money_aeneas.proofs
