import Std

namespace Decimal.ElementaryPower

set_option exponentiation.threshold 512

-- Domain of the exact-power path. Native successes always fit the
-- decimal bound, which is strictly inside the 512-bit range.
theorem limits : 2^128 < 10^153 ∧ 2^508 < 10^153 ∧ 10^153 < 2^509 ∧
    2^509 < 2^512 := by decide +kernel

-- If b is the index of the leading bit, m^n has at least b*n+1 bits.
theorem reject (m b n : Nat) (h : 2^b ≤ m) (large : 509 ≤ b*n) :
    10^153 ≤ m^n := by
  calc
    10^153 ≤ 2^509 := Nat.le_of_lt limits.2.2.1
    _ ≤ 2^(b*n) := Nat.pow_le_pow_right (by decide) large
    _ = (2^b)^n := by rw [Nat.pow_mul]
    _ ≤ m^n := Nat.pow_le_pow_left h n

-- The leading one initializes the accumulator to m. For either next
-- bit, squaring and conditionally multiplying appends it to the prefix.
theorem appendBit (m p : Nat) :
    (m^p)*(m^p) = m^(2*p) ∧ (m^p)*(m^p)*m = m^(2*p+1) := by
  rw [Nat.two_mul, Nat.pow_succ, Nat.pow_add]
  exact ⟨rfl, rfl⟩

-- At a step with k suffix bits still to come the prefix is n / 2^k.
-- Neither its square nor its product may overflow on an admissible result.
theorem prefixFits (m n k : Nat) (hm : 0 < m) (fits : m^n < 10^153) :
    m^(n / 2^k) < 2^512 ∧ m^(2*(n / 2^(k+1))) < 2^512 := by
  have cap : m^n < 2^512 := Nat.lt_trans fits (Nat.lt_trans limits.2.2.1 limits.2.2.2)
  have h := Nat.div_le_self n (2^k)
  refine ⟨Nat.lt_of_le_of_lt (Nat.pow_le_pow_right hm h) cap, ?_⟩
  rw [Nat.pow_succ, ← Nat.div_div_eq_div_mul]
  exact Nat.lt_of_le_of_lt (Nat.pow_le_pow_right hm (by omega)) cap

-- The nearby-base path in elementary::moved. Use decimal digit counts,
-- with size = digits(d) + digits(y.coeff). The guard bounds y*q.
-- These bounds justify the power-of-ten indices, including the branch
-- where y.exp is negative enough to require lower instead of ten.
theorem movedScales (width size len e : Int)
    (hw : 2 ≤ width ∧ width ≤ 78) (hs : 2 ≤ size ∧ size ≤ 138)
    (hl : 1 ≤ len ∧ len ≤ 153) (guard : size + e - width + 1 ≤ -16) :
    let zeros := 300 - len - size
    let cut := 300 - width - 150
    let room := 153 - len
    0 ≤ zeros ∧ zeros ≤ 308 ∧ 0 ≤ cut ∧ cut ≤ 165 ∧
    0 ≤ room ∧ room ≤ 152 ∧ 0 ≤ zeros - e - room ∧
    165 + e ≤ 308 ∧ size + (165 + e) ≤ 226 := by
  dsimp
  omega

-- Exact oracles for const_powers.rs. Work in destination units and
-- clear every denominator. The strict inequalities establish inexactness
-- as well as the side of the midpoint, without evaluating log or exp.
theorem eighthBelowThree :
    let a := (3 * 10^65 - 4)^8 * 10^66
    let b := (10^65)^8
    let lo := 6561 * 10^66 - 699840
    10^69 ≤ lo ∧ lo + 1 < 10^70 ∧ lo % 10 = 0 ∧
      lo * b < a ∧ 2 * a < (2 * lo + 1) * b := by decide +kernel

theorem fifthAboveMidpoint :
    let a := (3 * 10^68 + 5)^5 * 10^67
    let b := (10^68)^5
    let lo := 243 * 10^67 + 202
    10^69 ≤ lo ∧ lo + 1 < 10^70 ∧ lo % 2 = 0 ∧
      (2 * lo + 1) * b < 2 * a ∧ a < (lo + 1) * b := by decide +kernel

-- Square both positive endpoints to compare the power with exponent 3/2.
theorem fractionalAboveFour :
    let a := (4 * 10^68 + 1)^3 * (10^69)^2
    let b := (10^68)^3
    let lo := 8 * 10^69 + 30
    10^69 ≤ lo ∧ lo + 1 < 10^70 ∧
      lo^2 * b < a ∧ 4 * a < (2 * lo + 1)^2 * b := by decide +kernel

theorem inverseCubeBelowSixTenths :
    let a := (10^68)^3 * 10^69
    let b := (6 * 10^67 - 7)^3
    let lo := 4629629629629629629629629629629629629629629629629629629629629629631250
    10^69 ≤ lo ∧ lo + 1 < 10^70 ∧ lo % 10 = 0 ∧
      lo * b < a ∧ 2 * a < (2 * lo + 1) * b := by decide +kernel

-- Clear denominators in the Bernoulli bounds for (1+1/b)^n.
-- The upper bound 1/(1-n/(b+1)) requires n < b+1.
private theorem bracket (b n : Nat) :
    (b + n) * b^n ≤ b * (b+1)^n ∧
    (b+1) * (b+1)^n ≤ (b+1) * b^n + n * (b+1)^n := by
  induction n with
  | zero => simp
  | succ n ih =>
    have h := Nat.pow_le_pow_left (Nat.le_succ b) n
    constructor
    · have a := Nat.mul_le_mul_right b ih.1
      have c := Nat.mul_le_mul_left b h
      rw [Nat.pow_succ, Nat.pow_succ]
      simp only [Nat.add_mul, Nat.mul_add, Nat.mul_one, Nat.one_mul] at *
      simp only [Nat.mul_assoc, Nat.mul_left_comm, Nat.mul_comm] at *
      omega
    · have a := Nat.mul_le_mul_right b ih.2
      rw [Nat.pow_succ, Nat.pow_succ]
      simp only [Nat.add_mul, Nat.mul_add, Nat.mul_one, Nat.one_mul] at *
      simp only [Nat.mul_assoc, Nat.mul_left_comm, Nat.mul_comm] at *
      omega

-- Let n = 10^76, x = 1+1/n and z = x^(2-1/n) = x² / x^(1/n).
-- Compare the positive nth root with 1+1/b using each half of bracket.
-- The first comparison gives z < x²/(1+1/(n*(n+2))) = 1+2/n.
-- The second gives z > x²/(1+1/(n²-1)) > 1+3/(2*n).
private def straddles (n p q : Nat) : Prop :=
  n*(p+1)^n < (n+1)*p^n ∧ (n+1)*q^n < n*(q+1)^n

private theorem rootBounds (n p q : Nat)
    (hp : n * (p+1) < (n+1) * (p+1-n)) (hq : (n+1)*q < n*(q+n))
    (hq' : 0 < q) :
    straddles n p q := by
  constructor
  · apply Nat.lt_of_mul_lt_mul_left (a := p+1)
    have pos : 0 < (p+1)^n := Nat.pow_pos (Nat.succ_pos p)
    have a := Nat.mul_lt_mul_of_pos_right hp pos
    have c := Nat.mul_le_mul_left (n+1) (bracket p n).2
    rw [Nat.mul_sub, Nat.sub_mul] at a
    simp only [Nat.mul_add, Nat.add_mul, Nat.mul_one, Nat.one_mul] at *
    simp only [Nat.mul_assoc, Nat.mul_left_comm, Nat.mul_comm] at *
    omega
  · apply Nat.lt_of_mul_lt_mul_left (a := q)
    have a := Nat.mul_lt_mul_of_pos_right hq (Nat.pow_pos hq' (n := n))
    have c := Nat.mul_le_mul_left n (bracket q n).1
    simp only [Nat.mul_assoc, Nat.mul_left_comm, Nat.mul_comm] at *
    omega

theorem scaledCancellation :
    let n := 10^76
    let p := n*(n+2)
    let q := n^2-1
    straddles n p q ∧
    (n+1)^2*p = n*(n+2)*(p+1) ∧
    (2*n+3)*n*(q+1) < 2*(n+1)^2*q := by
  exact ⟨rootBounds _ _ _ (by decide +kernel) (by decide +kernel)
    (by decide +kernel), by decide +kernel⟩

end Decimal.ElementaryPower
