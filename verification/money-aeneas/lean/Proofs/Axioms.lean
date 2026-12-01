/-
Prints the axioms every main theorem depends on. Expected: only Lean's standard
axioms (`propext`, `Classical.choice`, `Quot.sound`); `sorryAx` would mean an
unfinished proof.
-/
import Proofs.Raw
import Proofs.P8
open money_aeneas.proofs

#print axioms pow10_spec
#print axioms checked_add_spec
#print axioms checked_sub_spec
#print axioms x1_checked_add_std_spec
#print axioms p2_add_then_sub
#print axioms net_spec
#print axioms widen_spec
#print axioms narrow_spec
#print axioms p4_narrow_reconstructs
#print axioms p4_widen_then_narrow
#print axioms narrow_exact_spec
#print axioms totals_spec
#print axioms is_balanced_spec
#print axioms mul_div_64_spec
#print axioms split_conserves
#print axioms p7_split_conserves
#print axioms mul_wide_spec
#print axioms div_wide_spec
#print axioms mul_div_spec
