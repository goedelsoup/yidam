-- Yidam core: type-theoretic corpus and resolution model.
--
-- Modelled here: Article III (tip citations only) and Article V (membership
-- of exact claims only). Articles I, II, IV and VI are not modelled.
-- Classification and acyclicity within declared orders are structural laws.
-- We prove reachability composes, claim sets order positions, and additive
-- extensions preserve claims and paths under the obligations below.
--
-- CorpusNode is the historical Markdown model (RFC-0002, #714). These proofs
-- do not cover the SDKs' YAML CorpusInstance. No SDK implements the sangha types.
--
-- Run: mise run verify   (or `lake build Yidam` from this directory)

-- ── Core types ────────────────────────────────────────────────────────────────

inductive EvidenceTag
  | Verified
  | Inference
  | Open
  | Implicit
  deriving Repr, DecidableEq

inductive CommitKind
  | Epistemic
  | Operational
  deriving Repr, DecidableEq

structure Claim where
  text : String
  tag  : EvidenceTag
  deriving Repr, DecidableEq

structure Link where
  label  : String
  target : String
  anchor : Option String := none
  deriving Repr

-- Historical: the Markdown node model, which no SDK has. See the header.
structure CorpusNode where
  path   : String
  title  : String
  claims : List Claim
  links  : List Link
  deriving Repr

-- ── Corpus graph as a category ────────────────────────────────────────────────
--
-- Objects: CorpusNode (indexed by path)
-- Morphisms: sequences of direct link steps
-- Identity: the empty path (a node linking to itself via zero steps)
-- Composition: concatenation of link paths

abbrev CorpusGraph := List (String × CorpusNode)

def lookupNode (g : CorpusGraph) (path : String) : Option CorpusNode :=
  (g.find? (fun p => p.1 == path)).map (·.2)

-- A morphism from `src` to `dst` is a proof that dst is reachable from src.
inductive Reachable : CorpusGraph → String → String → Prop where
  | refl  : lookupNode g src ≠ none → Reachable g src src
  | step  : Reachable g src mid
          → (∃ node, lookupNode g mid = some node
                   ∧ node.links.any (fun l => l.target == dst))
          → Reachable g src dst

-- Identity morphism: every node reaches itself.
theorem corpus_id (g : CorpusGraph) (src : String) (h : lookupNode g src ≠ none) :
    Reachable g src src :=
  Reachable.refl h

-- Composition: reachability is transitive.
theorem corpus_comp (g : CorpusGraph) (a b c : String)
    (hab : Reachable g a b) (hbc : Reachable g b c) : Reachable g a c := by
  induction hbc with
  | refl _      => exact hab
  | step _ s ih => exact Reachable.step ih s

/-- The empty corpus reaches nothing, so it is vacuously acyclic. -/
theorem not_reachable_in_empty (a b : String) : ¬ Reachable [] a b := by
  intro h
  cases h with
  | refl hsrc      => exact hsrc (by simp [lookupNode])
  | step _ hstep   => obtain ⟨_, hn, _⟩ := hstep; simp [lookupNode] at hn

-- ── Acyclic orders (RFC-0089) ──────────────────────────────────────────────

-- An order groups relationships. Its membership test sees the source path
-- and the link (including its target), so a caller can consult the source
-- class's out declarations and the target class's in declarations.
abbrev LinkOrder := String → Link → Prop

def OrderStep (g : CorpusGraph) (order : LinkOrder) (src dst : String) : Prop :=
  ∃ node, lookupNode g src = some node ∧
    ∃ link ∈ node.links, order src link ∧ link.target = dst

-- Unlike Reachable, the first constructor already consumes a link.
inductive OrderPath (g : CorpusGraph) (order : LinkOrder) : String → String → Prop where
  | one : OrderStep g order a b → OrderPath g order a b
  | step : OrderPath g order a b → OrderStep g order b c → OrderPath g order a c

def IsDAG (g : CorpusGraph) (orders : List LinkOrder) : Prop :=
  ∀ order ∈ orders, ∀ v, ¬ OrderPath g order v v

theorem dag_no_nontrivial_cycle {g : CorpusGraph} {orders : List LinkOrder}
    (hdag : IsDAG g orders) {order : LinkOrder} (declared : order ∈ orders)
    {a b : String} (path : OrderPath g order a b) : a ≠ b := by
  intro h
  subst b
  exact hdag order declared a path

-- ── Sangha positions as a partial order ──────────────────────────────────────
--
-- A position P is weaker than Q (P ≤ Q) when every claim P holds is also held
-- by Q. Semantically: Q "knows at least as much" as P on every axis where P
-- has taken a stance.

structure SanghaPosition where
  elector : String
  branch  : String
  tip     : String
  claims  : List Claim
  deriving Repr

def PositionLE (p q : SanghaPosition) : Prop :=
  ∀ c, c ∈ p.claims → c ∈ q.claims

-- Reflexivity.
theorem pos_le_refl (p : SanghaPosition) : PositionLE p p :=
  fun _ h => h

-- Transitivity.
theorem pos_le_trans (p q r : SanghaPosition)
    (hpq : PositionLE p q) (hqr : PositionLE q r) : PositionLE p r :=
  fun c h => hqr c (hpq c h)

-- Antisymmetry (of the claim-set relation): if p ≤ q and q ≤ p, the positions
-- hold exactly the same claims (though they may differ in elector or hash).
theorem pos_le_antisymm_claims (p q : SanghaPosition)
    (hpq : PositionLE p q) (hqp : PositionLE q p) :
    ∀ c, c ∈ p.claims ↔ c ∈ q.claims :=
  fun c => ⟨hpq c, hqp c⟩

-- ── Rigpa synthesis as join ────────────────────────────────────────────────────
--
-- The join of a set of positions is the smallest evolution that dominates all
-- of them under PositionLE. The union synthesis is the canonical such join.

structure SanghaEvolution where
  name    : String
  claims  : List Claim
  sources : List String   -- contributing elector tip hashes
  deriving Repr

-- Article V: scope fidelity — every claim in the evolution was held by
-- at least one elector. (Resolution is synthesis, not generation.)
def ArticleV (positions : List SanghaPosition) (evo : SanghaEvolution) : Prop :=
  ∀ c, c ∈ evo.claims → ∃ p ∈ positions, c ∈ p.claims

-- Article III: provenance — every elector's tip hash is cited.
def ArticleIII (positions : List SanghaPosition) (evo : SanghaEvolution) : Prop :=
  ∀ p ∈ positions, p.tip ∈ evo.sources

-- The union synthesis: all claims from all positions.
def unionSynthesis (name : String) (positions : List SanghaPosition) : SanghaEvolution :=
  { name    := name
  , claims  := positions.bind (·.claims)
  , sources := positions.map (·.tip)
  }

-- Union synthesis carries only held claims (Article V).
theorem union_satisfies_article_v (name : String) (positions : List SanghaPosition) :
    ArticleV positions (unionSynthesis name positions) := by
  intro c hc
  simp [unionSynthesis, List.mem_bind] at hc
  obtain ⟨p, hp, hcp⟩ := hc
  exact ⟨p, hp, hcp⟩

-- Union synthesis cites every participating tip (Article III).
theorem union_satisfies_article_iii (name : String) (positions : List SanghaPosition) :
    ArticleIII positions (unionSynthesis name positions) := by
  intro p hp
  simp [unionSynthesis, List.mem_map]
  exact ⟨p, hp, rfl⟩

-- ── Structural laws and modelled articles ──────────────────────────────────

-- The verb sets themselves are in `graph.dfy`, which all three SDKs cite as their source; a
-- fourth copy here would be a fourth thing to keep in step, and the drift `graph.dfy` already
-- records (a spec missing "fix" and "regen" that every implementation carried) is what that
-- costs. What Lean adds is the shape: classification is a *total function* into a
-- two-constructor type, so there is no verb it declines and no third outcome to handle.
-- `ClassifyCommitTotal` in graph.dfy is the same claim about the concrete function.
def ClassificationTotal (classify : String → CommitKind) : Prop :=
  ∀ verb, classify verb = CommitKind.Epistemic ∨ classify verb = CommitKind.Operational

theorem classification_is_total (classify : String → CommitKind) :
    ClassificationTotal classify := by
  intro verb
  cases classify verb with
  | Epistemic   => exact Or.inl rfl
  | Operational => exact Or.inr rfl

structure StructuralLaws (g : CorpusGraph) (orders : List LinkOrder)
    (classify : String → CommitKind) : Prop where
  classificationTotal : ClassificationTotal classify
  ordersAcyclic : IsDAG g orders

structure ConstitutionBase (positions : List SanghaPosition)
    (evolutions : List SanghaEvolution) : Prop where
  tipsCited : ∀ evo ∈ evolutions, ArticleIII positions evo
  claimsHeld : ∀ evo ∈ evolutions, ArticleV positions evo

-- ── Purely additive extensions ──────────────────────────────────────────────

/-- `g'` augments `g` when every node `g` holds, `g'` holds **unchanged**. Nodes may be
    added; an existing node's claims and links may be neither modified nor removed. -/
def AugmentsGraph (g g' : CorpusGraph) : Prop :=
  ∀ path node, lookupNode g path = some node → lookupNode g' path = some node

/-- Nothing reachable becomes unreachable: every morphism of the base category is a morphism
    of the augmented one. This is the categorical content of "purely additive", and it is
    where the hypothesis does the work — the previous statement's hypotheses did none. -/
theorem augmentation_preserves_morphisms {g g' : CorpusGraph} (h : AugmentsGraph g g') :
    ∀ a b, Reachable g a b → Reachable g' a b := by
  intro a b hab
  induction hab with
  | refl hsrc =>
      cases hg : lookupNode g a with
      | none   => exact absurd hg hsrc
      | some n => exact Reachable.refl (by rw [h a n hg]; simp)
  | step _ hstep ih =>
      obtain ⟨n, hn, hlinks⟩ := hstep
      exact Reachable.step ih ⟨n, h _ n hn, hlinks⟩

/-- And no claim is retracted: a node the base corpus held is held by the augmented one with
    the same claims on it. -/
theorem augmentation_retracts_no_claim {g g' : CorpusGraph} (h : AugmentsGraph g g') :
    ∀ path node, lookupNode g path = some node →
      ∃ node', lookupNode g' path = some node' ∧ node'.claims = node.claims :=
  fun path node hn => ⟨node, h path node hn, rfl⟩

-- ── Examples of declared orders ─────────────────────────────────────────────

-- The historical Link has no relationship field. In these fixtures its
-- label names the relationship and every endpoint permits the walk.
private def relationships (names : List String) : LinkOrder :=
  fun _ link => link.label ∈ names

private def forward := relationships ["requires"]
private def backward := relationships ["amends"]
private def grouped := relationships ["requires", "amends"]

private def loopNode : CorpusNode :=
  ⟨"a", "A", [], [{ label := "requires", target := "a" }]⟩

theorem declared_self_loop_refused : ¬ IsDAG [("a", loopNode)] [forward] := by
  intro h
  apply h forward (by simp) "a"
  exact .one ⟨loopNode, rfl, _, List.Mem.head _, by simp [forward, relationships], rfl⟩

private def cycleA : CorpusNode :=
  ⟨"a", "A", [], [{ label := "requires", target := "b" }]⟩

private def cycleB : CorpusNode :=
  ⟨"b", "B", [], [{ label := "amends", target := "a" }]⟩

private def cyclicPair : CorpusGraph := [("a", cycleA), ("b", cycleB)]

theorem grouped_cycle_refused : ¬ IsDAG cyclicPair [grouped] := by
  intro h
  apply h grouped (by simp) "a"
  have ab : OrderStep cyclicPair grouped "a" "b" :=
    ⟨cycleA, rfl, _, List.Mem.head _, by simp [grouped, relationships], rfl⟩
  exact .step (.one ab) ⟨cycleB, rfl, _, List.Mem.head _, by simp [grouped, relationships], rfl⟩

theorem undeclared_cycle_accepted : IsDAG cyclicPair [] := by
  simp [IsDAG]

-- Each separate order has just one possible step, which cannot repeat.
private theorem single_step_acyclic {g : CorpusGraph} {order : LinkOrder} {a b : String}
    (distinct : a ≠ b)
    (onlyStep : ∀ x y, OrderStep g order x y → x = a ∧ y = b) :
    ∀ v, ¬ OrderPath g order v v := by
  have endpoints : ∀ x y, OrderPath g order x y → x = a ∧ y = b := by
    intro x y p
    induction p with
    | one e => exact onlyStep _ _ e
    | step _ e ih => exact ⟨ih.1, (onlyStep _ _ e).2⟩
  intro v p
  obtain ⟨ha, hb⟩ := endpoints v v p
  exact distinct (ha.symm.trans hb)

theorem separate_orders_accepted : IsDAG cyclicPair [forward, backward] := by
  intro order ho
  simp only [List.mem_cons, List.not_mem_nil, or_false] at ho
  rcases ho with rfl | rfl
  · apply single_step_acyclic (a := "a") (b := "b") (by decide)
    intro x y
    by_cases ha : "a" = x <;> by_cases hb : "b" = x <;>
      simp [OrderStep, lookupNode, cyclicPair, ha, hb, cycleA, cycleB, forward, relationships] <;>
      exact Eq.symm
  · apply single_step_acyclic (a := "b") (b := "a") (by decide)
    intro x y
    by_cases ha : "a" = x <;> by_cases hb : "b" = x <;>
      simp [OrderStep, lookupNode, cyclicPair, ha, hb, cycleA, cycleB, backward, relationships] <;>
      exact Eq.symm

theorem additivity_does_not_preserve_acyclicity :
    ∃ (g g' : CorpusGraph) (orders : List LinkOrder),
      AugmentsGraph g g' ∧ IsDAG g orders ∧ ¬ IsDAG g' orders := by
  refine ⟨[], cyclicPair, [grouped], ?_, ?_, grouped_cycle_refused⟩
  · simp [AugmentsGraph, lookupNode]
  · intro order _ v p
    cases p with
    | one e | step _ e => simp [OrderStep, lookupNode] at e

-- ── The theorem ──────────────────────────────────────────────────────────────

-- Recheck each declared order on the enlarged graph. Only the new
-- evolutions owe fresh proofs of the modelled parts of Articles III and V.
structure AugmentationObligations (g' : CorpusGraph) (orders : List LinkOrder)
    (positions : List SanghaPosition) (added : List SanghaEvolution) : Prop where
  ordersAcyclic : IsDAG g' orders
  articles : ConstitutionBase positions added

def AugmentationConsistent (g : CorpusGraph) (orders : List LinkOrder)
    (positions : List SanghaPosition) (evolutions : List SanghaEvolution)
    (classify : String → CommitKind) : Prop :=
  StructuralLaws g orders classify ∧ ConstitutionBase positions evolutions

theorem additive_augmentations_do_not_contradict
    {g g' : CorpusGraph} {positions : List SanghaPosition}
    {evolutions added : List SanghaEvolution} {classify : String → CommitKind}
    {orders : List LinkOrder}
    (base : AugmentationConsistent g orders positions evolutions classify)
    (hgraph : AugmentsGraph g g')
    (obligations : AugmentationObligations g' orders positions added) :
    AugmentationConsistent g' orders positions (evolutions ++ added) classify
    ∧ (∀ path node, lookupNode g path = some node →
        ∃ node', lookupNode g' path = some node' ∧ node'.claims = node.claims)
    ∧ (∀ a b, Reachable g a b → Reachable g' a b) := by
  refine ⟨⟨⟨base.1.classificationTotal, obligations.ordersAcyclic⟩, ⟨?_, ?_⟩⟩, ?_, ?_⟩
  · intro evo hevo
    rcases List.mem_append.mp hevo with h | h
    · exact base.2.tipsCited evo h
    · exact obligations.articles.tipsCited evo h
  · intro evo hevo
    rcases List.mem_append.mp hevo with h | h
    · exact base.2.claimsHeld evo h
    · exact obligations.articles.claimsHeld evo h
  · exact augmentation_retracts_no_claim hgraph
  · exact augmentation_preserves_morphisms hgraph

theorem additive_augmentations_are_consistent
    {g g' : CorpusGraph} {positions : List SanghaPosition}
    {evolutions added : List SanghaEvolution} {classify : String → CommitKind}
    {orders : List LinkOrder}
    (base : AugmentationConsistent g orders positions evolutions classify)
    (hgraph : AugmentsGraph g g')
    (obligations : AugmentationObligations g' orders positions added) :
    AugmentationConsistent g' orders positions (evolutions ++ added) classify :=
  (additive_augmentations_do_not_contradict base hgraph obligations).1
