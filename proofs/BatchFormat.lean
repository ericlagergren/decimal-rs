import Std

/- Each scalar renderer emits a list of bytes. Treat the remaining
   destination as the original bytes after committed rows. -/
namespace Decimal.BatchFormat

def commit (row dst : List UInt8) :=
  if row.length ≤ dst.length then row ++ dst.drop row.length else dst

theorem failure (row dst : List UInt8) (h : dst.length < row.length) :
    commit row dst = dst := by
  simp [commit, Nat.not_le.mpr h]

theorem complete (row dst : List UInt8) (h : row.length ≤ dst.length) :
    (commit row dst).take row.length = row ∧
    (commit row dst).drop row.length = dst.drop row.length ∧
    (commit row dst).length = dst.length := by
  simp [commit, h]

-- An accepted field cannot overflow the next offset or exceed capacity.
theorem advance (written count capacity max : Nat)
    (hw : written ≤ capacity) (hc : count ≤ capacity - written)
    (hm : capacity ≤ max) :
    written ≤ written + count ∧ written + count ≤ capacity ∧
    written + count ≤ max ∧ (written + count) - written = count := by
  omega

-- Concatenation plus cumulative offsets recovers every original row.
theorem recover (before row after : List UInt8) :
    ((before ++ row ++ after).drop before.length).take
      ((before.length + row.length) - before.length) = row := by
  rw [show before.length + row.length - before.length = row.length by omega]
  simp [List.append_assoc]

end Decimal.BatchFormat
