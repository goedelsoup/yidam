-- One fixed relationship projection after resolution and declaration lookup.
namespace Projection

abbrev Relation := String → String → Prop

inductive Path (r : Relation) : String → String → Prop where
  | one : r a b → Path r a b
  | step : Path r a b → r b c → Path r a c

def Reaches (r : Relation) (x y : String) := x = y ∨ Path r x y
def Acyclic (r : Relation) := ∀ v, ¬ Path r v v
def Insert (r : Relation) (a b : String) : Relation :=
  fun x y => r x y ∨ (x = a ∧ y = b)

variable {r s : Relation} {a b x y : String}

private theorem extend (p : Reaches r x a) (e : r a y) : Path r x y := by
  rcases p with rfl | p
  · exact .one e
  · exact .step p e

-- Cut at the first and last uses of the new edge, even if a walk repeats it.
private theorem cut (p : Path (Insert r a b) x y) :
    Path r x y ∨ (Reaches r x a ∧ Reaches r b y) := by
  induction p with
  | one e =>
    rcases e with e | ⟨rfl, rfl⟩
    · exact .inl (.one e)
    · exact .inr ⟨.inl rfl, .inl rfl⟩
  | step _ e ih =>
    rcases e with e | ⟨rfl, rfl⟩
    · rcases ih with p | ⟨l, h⟩
      · exact .inl (.step p e)
      · exact .inr ⟨l, .inr (extend h e)⟩
    · exact .inr ⟨ih.elim Or.inr And.left, .inl rfl⟩

private theorem liftPath (p : Path r x y) : Path (Insert r a b) x y := by
  induction p with
  | one e => exact .one (.inl e)
  | step _ e ih => exact .step ih (.inl e)

private theorem join (p : Reaches r x a) (q : Path r a y) : Path r x y := by
  induction q with
  | one e => exact extend p e
  | step _ e ih => exact .step ih e

theorem insertion_safe_iff (base : Acyclic r) :
    Acyclic (Insert r a b) ↔ ¬ Reaches r b a := by
  constructor
  · intro safe back
    apply safe b
    apply extend _ (Or.inr ⟨rfl, rfl⟩ : Insert r a b a b)
    rcases back with eq | p
    · exact .inl eq
    · exact .inr (liftPath p)
  · intro noBack v cycle
    rcases cut cycle with old | ⟨left, right⟩
    · exact base v old
    apply noBack
    rcases left with rfl | p
    · exact right
    · exact .inr (join right p)

def Union (r s : Relation) : Relation := fun x y => r x y ∨ s x y

theorem safe_separately :
    ∃ base : Relation, Acyclic base ∧
      Acyclic (Insert base "a" "b") ∧ Acyclic (Insert base "b" "a") ∧
      ¬ Acyclic (Union (Insert base "a" "b") (Insert base "b" "a")) := by
  let empty : Relation := fun _ _ => False
  have absent : ∀ x y, ¬ Path empty x y := by
    intro x y p
    cases p with
    | one e | step _ e => exact e
  have dag : Acyclic empty := fun v => absent v v
  refine ⟨empty, dag, (insertion_safe_iff dag).2 ?_, (insertion_safe_iff dag).2 ?_, ?_⟩
  · exact fun h => h.elim (by decide) (absent _ _)
  · exact fun h => h.elim (by decide) (absent _ _)
  · intro h
    apply h "a"
    exact .step (.one (b := "b") (.inl (.inr ⟨rfl, rfl⟩))) (.inr (.inr ⟨rfl, rfl⟩))

theorem common_order_suffices (lt : Relation)
    (irrefl : ∀ x, ¬ lt x x) (trans : ∀ {u v w}, lt u v → lt v w → lt u w)
    (first : ∀ {u v}, r u v → lt u v) (second : ∀ {u v}, s u v → lt u v) :
    Acyclic (Union r s) := by
  have edge : ∀ {u v}, Union r s u v → lt u v := fun h => h.elim first second
  have grows : ∀ {u v}, Path (Union r s) u v → lt u v := by
    intro u v p
    induction p with
    | one e => exact edge e
    | step _ e ih => exact trans ih (edge e)
  exact fun v p => irrefl v (grows p)

-- Extend a fresh rename to all names by swapping the old and unused ids.
-- On the old vertex set this agrees with Migration.Move.
def swap (oldId dest p : String) :=
  if p = oldId then dest else if p = dest then oldId else p

theorem swap_twice (oldId dest p : String) :
    swap oldId dest (swap oldId dest p) = p := by
  by_cases h : oldId = dest
  · subst dest
    by_cases hp : p = oldId <;> simp [swap, hp]
  by_cases hp : p = oldId <;> by_cases hd : p = dest <;>
    simp_all [swap, Ne.symm h]

-- The edge equivalence is the resolved-image contract, instantiated once
-- per order with stable endpoint classes, declarations and grouping.
structure Iso (r s : Relation) (f : String → String) : Prop where
  inverse : ∀ x, f (f x) = x
  edges : ∀ x y, r x y ↔ s (f x) (f y)

def Image (r : Relation) (f : String → String) : Relation :=
  fun u v => ∃ x y, r x y ∧ f x = u ∧ f y = v

def move (oldId dest p : String) := if p = oldId then dest else p

theorem rename_iso (r : Relation) (oldId dest : String)
    (fresh : ∀ {x y}, r x y → x ≠ dest ∧ y ≠ dest) :
    Iso r (Image r (move oldId dest)) (swap oldId dest) := by
  have agrees : ∀ p, p ≠ dest → move oldId dest p = swap oldId dest p :=
    fun p hp => by simp [move, swap, hp]
  refine ⟨swap_twice oldId dest, fun x y => ⟨fun e =>
    ⟨x, y, e, agrees x (fresh e).1, agrees y (fresh e).2⟩, ?_⟩⟩
  rintro ⟨u, v, e, hu, hv⟩
  rw [agrees u (fresh e).1] at hu
  rw [agrees v (fresh e).2] at hv
  have inj : ∀ {a b}, swap oldId dest a = swap oldId dest b → a = b :=
    fun h => by simpa only [swap_twice] using congrArg (swap oldId dest) h
  rwa [inj hu, inj hv] at e

variable {f : String → String}

private theorem transport (h : Iso r s f) (p : Path r x y) : Path s (f x) (f y) := by
  induction p with
  | one e => exact .one ((h.edges _ _).mp e)
  | step _ e ih => exact .step ih ((h.edges _ _).mp e)

theorem paths_iff (h : Iso r s f) : Path r x y ↔ Path s (f x) (f y) := by
  refine ⟨transport h, fun p => ?_⟩
  have rev : Iso s r f := ⟨h.inverse, fun u v => by
    rw [h.edges, h.inverse, h.inverse]⟩
  simpa only [h.inverse] using transport rev p

theorem reaches_iff (h : Iso r s f) : Reaches r x y ↔ Reaches s (f x) (f y) := by
  have eq : x = y ↔ f x = f y :=
    ⟨congrArg f, fun e => by simpa only [h.inverse] using congrArg f e⟩
  exact or_congr eq (paths_iff h)

theorem cycles_iff (h : Iso r s f) : Path r x x ↔ Path s (f x) (f x) :=
  paths_iff h

theorem acyclic_iff (h : Iso r s f) : Acyclic r ↔ Acyclic s := by
  constructor
  · intro dag v p
    apply dag (f v)
    exact (cycles_iff h).mpr (by simpa only [h.inverse] using p)
  · exact fun dag v p => dag (f v) ((cycles_iff h).mp p)

end Projection
