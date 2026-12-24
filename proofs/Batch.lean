import Std

/- Model one scalar result per row. The scalar arithmetic and its flags
   are abstract. This proof covers only the traversal and commit contract. -/
namespace Decimal.Batch
variable {α ε : Type}

def run : List (Except ε α) → List α → Nat × List α
  | .ok x :: xs, _ :: ys =>
    let r := run xs ys
    (r.1 + 1, x :: r.2)
  | _, ys => (0, ys)

def checked (xs : List (Except ε α)) (ys : List α) :=
  if xs.length = ys.length then run xs ys else (0, ys)

theorem mismatch (xs : List (Except ε α)) (ys : List α)
    (h : xs.length ≠ ys.length) : checked xs ys = (0, ys) := by
  simp [checked, h]

theorem success (xs ys : List α) (h : xs.length = ys.length) :
    checked (ε := ε) (xs.map Except.ok) ys = (xs.length, xs) := by
  simp only [checked, List.length_map, h, if_true]
  induction xs generalizing ys with
  | nil => cases ys <;> simp_all [run]
  | cons x xs ih =>
    cases ys with
    | nil => simp at h
    | cons y ys =>
      simp only [List.length_cons, Nat.succ.injEq] at h
      simp [run, ih ys h]

-- The first error determines the index regardless of the remaining results.
-- The old destination from that position onward is untouched.
theorem first_error (xs ys : List α) (err : ε) (tail : List (Except ε α))
    (h : xs.length + (tail.length + 1) = ys.length) :
    checked (xs.map Except.ok ++ .error err :: tail) ys =
      (xs.length, xs ++ ys.drop xs.length) := by
  simp only [checked, List.length_append, List.length_map, List.length_cons, h, if_true]
  induction xs generalizing ys with
  | nil => simp [run]
  | cons x xs ih =>
    cases ys with
    | nil => simp at h
    | cons y ys =>
      have eq : xs.length + (tail.length + 1) = ys.length := by
        simp only [List.length_cons] at h
        omega
      simp [run, ih ys eq]

end Decimal.Batch

namespace Decimal.Batch
variable {α ε : Type}

-- A scalar parser may return a decimal or a (decimal, status) pair.
-- Successful borrowed fields preserve order and every component of the
-- result. Following a malformed field, no suffix can affect the output.
theorem parse_success (parse : String → Except ε α) (fields : List String)
    (values old : List α) (ok : fields.map parse = values.map Except.ok)
    (h : values.length = old.length) :
    checked (fields.map parse) old = (values.length, values) := by
  rw [ok]
  exact success values old h

theorem parse_failure (parse : String → Except ε α) (fields rest : List String)
    (bad : String) (err : ε) (values old : List α)
    (ok : fields.map parse = values.map Except.ok) (reject : parse bad = .error err)
    (h : (fields ++ bad :: rest).length = old.length) :
    checked ((fields ++ bad :: rest).map parse) old =
      (fields.length, values ++ old.drop fields.length) := by
  have len : fields.length = values.length := by
    simpa using congrArg List.length ok
  rw [List.map_append, List.map_cons, ok, reject, len]
  apply first_error
  simpa [len] using h

end Decimal.Batch
