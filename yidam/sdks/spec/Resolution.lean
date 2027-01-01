-- Collective resolution under Articles II, III, V and VI.
-- Inputs are snapshots of committed content. No inference or text matcher
-- can add to a tip. The three standings exclude the historical Implicit tag.
inductive Standing
  | openClaim | inference | verified
  deriving DecidableEq, Repr

def Standing.rank : Standing → Nat
  | .openClaim => 0
  | .inference => 1
  | .verified => 2

structure Statement where
  node : String
  text : String
  deriving DecidableEq, Repr

structure Assertion where
  statement : Statement
  standing : Standing
  deriving DecidableEq, Repr

structure Edge where
  subject : String
  relationship : String
  object : String
  deriving DecidableEq, Repr

-- A synthesizer assigns meaning keys to statements in context. Equal keys
-- express the human judgement of equivalence, independent of standing.
-- A tension names two meanings explicitly. Silence creates none.
structure Tension where
  left : String
  right : String
  deriving DecidableEq, Repr

structure Review where
  meaning : Statement → String
  tensions : List Tension
  reconciles : Tension → String → Prop

-- A required question has its own fresh identity, indexed by the tension.
-- No ordinary ID, edge or assertion can use this exception.
inductive NodeId
  | ordinary (id : String)
  | question (about : Tension)
  deriving DecidableEq, Repr

-- ── Sangha positions as a partial order ──────────────────────────────────────
--
-- A position P is weaker than Q (P ≤ Q) when every claim P holds is also held
-- by Q. Semantically: Q "knows at least as much" as P on every axis where P
-- has taken a stance.

structure SanghaPosition where
  elector : String
  tip     : String
  nodes   : List String
  edges   : List Edge
  claims  : List Assertion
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

-- The ma branch name is derived from the elector. The hash identifies
-- the committed snapshot and is stable under a change of elector names.
def SanghaPosition.branch (p : SanghaPosition) := "ma/" ++ p.elector

structure SanghaEvolution where
  name : String
  nodes : List NodeId
  edges : List Edge
  claims : List Assertion
  sources : List String
  questionLinks : List Tension  -- references from the resolution commit
  settlements : List (Tension × String) -- recorded human synthesis by meaning
  deriving Repr

def Holds (j : Review) (claims : List Assertion) (key : String) : Prop :=
  ∃ c ∈ claims, j.meaning c.statement = key

-- Source snapshots include the nodes referenced by their content.
def Intact (p : SanghaPosition) : Prop :=
  (∀ c ∈ p.claims, c.statement.node ∈ p.nodes) ∧
  (∀ edge ∈ p.edges, edge.subject ∈ p.nodes ∧ edge.object ∈ p.nodes)

-- Each side must have an actual witness, from distinct electors.
def Grounded (j : Review) (ps : List SanghaPosition) : Prop :=
  (∀ p ∈ ps, Intact p) ∧
  ∀ t ∈ j.tensions, t.left ≠ t.right ∧
    ∃ p ∈ ps, ∃ q ∈ ps, p.elector ≠ q.elector ∧
      Holds j p.claims t.left ∧ Holds j q.claims t.right

def TipSupports (j : Review) (ps : List SanghaPosition) (c : Assertion) : Prop :=
  ∃ p ∈ ps, ∃ d ∈ p.claims, j.meaning d.statement = j.meaning c.statement ∧
    c.standing.rank ≤ d.standing.rank

-- As in sangha.dfy, a settlement records a synthesis replacing both
-- sides. Merely selecting a winner cannot discharge protocol step 5.
-- Using an assertion to settle a dispute requires a tip even when the
-- assertion itself was already present in a parent.
def SettlementsValid (j : Review) (ps : List SanghaPosition) (e : SanghaEvolution) : Prop :=
  ∀ s ∈ e.settlements, s.1 ∈ j.tensions ∧ j.reconciles s.1 s.2 ∧
    (∃ c ∈ e.claims, j.meaning c.statement = s.2 ∧ TipSupports j ps c) ∧
    ¬ Holds j e.claims s.1.left ∧ ¬ Holds j e.claims s.1.right

def Unresolved (j : Review) (e : SanghaEvolution) (t : Tension) : Prop :=
  t ∈ j.tensions ∧ ¬ ∃ s ∈ e.settlements, s.1 = t

-- Article III. Commit links are metadata, separate from corpus edges.
def ArticleIII (j : Review) (ps : List SanghaPosition) (e : SanghaEvolution) : Prop :=
  (∀ p ∈ ps, p.tip ∈ e.sources) ∧
  (∀ tip ∈ e.sources, ∃ p ∈ ps, p.tip = tip) ∧
  (∀ t ∈ j.tensions, Unresolved j e t →
    NodeId.question t ∈ e.nodes ∧ t ∈ e.questionLinks) ∧
  (∀ t ∈ e.questionLinks, Unresolved j e t)

def Licensed (j : Review) (ps : List SanghaPosition) (e : SanghaEvolution) : NodeId → Prop
  | .ordinary n => ∃ p ∈ ps, n ∈ p.nodes
  | .question t => Unresolved j e t

-- Each settlement parent is projected into result identities separately,
-- after resolving links and applying accepted rename correspondences.
-- Earlier questions have ordinary corpus IDs. A question for this review
-- is fresh. A parent records prior assertions without becoming an elector.
structure ParentSnapshot where
  nodes : List String
  edges : List Edge
  claims : List Assertion := []

-- Absence from every parent makes a result item an introduction. Compare
-- whole declarations, including the relationship, independently of nodes.
def FreshNode (parents : List ParentSnapshot) (n : NodeId) : Prop :=
  ∀ b ∈ parents, n ∉ b.nodes.map NodeId.ordinary

def FreshEdge (parents : List ParentSnapshot) (edge : Edge) : Prop :=
  ∀ b ∈ parents, edge ∉ b.edges

-- Compare the exact node and wording within one parent. Lowering the
-- standing introduces no stronger assertion. Meaning alone cannot carry
-- a paraphrase across the baseline.
def InheritedClaim (parents : List ParentSnapshot) (c : Assertion) : Prop :=
  ∃ b ∈ parents, c.statement.node ∈ b.nodes ∧
    ∃ d ∈ b.claims, d.statement = c.statement ∧ c.standing.rank ≤ d.standing.rank

def ClaimsWithinScope (j : Review) (ps : List SanghaPosition) (e : SanghaEvolution)
    (parents : List ParentSnapshot) : Prop :=
  ∀ c ∈ e.claims, NodeId.ordinary c.statement.node ∈ e.nodes ∧
    (InheritedClaim parents c ∨ TipSupports j ps c)

-- With no parents all items need witnesses, as in the snapshot contract.
def ArticleV (j : Review) (ps : List SanghaPosition) (e : SanghaEvolution)
    (parents : List ParentSnapshot := []) : Prop :=
  (∀ n ∈ e.nodes, FreshNode parents n → Licensed j ps e n) ∧
  (∀ edge ∈ e.edges, FreshEdge parents edge → ∃ p ∈ ps, edge ∈ p.edges) ∧
  ClaimsWithinScope j ps e parents

def Uncontested (j : Review) (c : Assertion) : Prop :=
  ∀ t ∈ j.tensions, j.meaning c.statement ≠ t.left ∧ j.meaning c.statement ≠ t.right

-- Article VI. Only claims are subject to conflict judgements. Preserve
-- even the uncontested part of a tip that also holds a contested claim.
def ArticleVI (j : Review) (ps : List SanghaPosition) (e : SanghaEvolution) : Prop :=
  ∀ p ∈ ps, (∀ n ∈ p.nodes, NodeId.ordinary n ∈ e.nodes) ∧
    (∀ edge ∈ p.edges, edge ∈ e.edges) ∧
    (∀ c ∈ p.claims, Uncontested j c → c ∈ e.claims)

def Admissible (j : Review) (ps : List SanghaPosition) (e : SanghaEvolution)
    (parents : List ParentSnapshot := []) : Prop :=
  Grounded j ps ∧ SettlementsValid j ps e ∧ ArticleIII j ps e ∧
  ArticleV j ps e parents ∧ ArticleVI j ps e

-- Article II. A permutation changes no membership fact used above.
theorem admissible_permutation (j : Review) {ps qs : List SanghaPosition}
    (h : ps.Perm qs) (e : SanghaEvolution) (parents : List ParentSnapshot := []) :
    Admissible j ps e parents ↔ Admissible j qs e parents := by
  have mem : ∀ p, p ∈ ps ↔ p ∈ qs := fun _ => h.mem_iff
  have license : ∀ n, Licensed j ps e n ↔ Licensed j qs e n := by
    intro n
    cases n <;> simp only [Licensed, mem]
  simp only [Admissible, Grounded, SettlementsValid, ArticleIII, ArticleV, ClaimsWithinScope,
    TipSupports, ArticleVI, license, mem]

def renameElector (f : String → String) (p : SanghaPosition) :=
  { p with elector := f p.elector }

private theorem exists_map_iff {α β : Type} (f : α → β) (xs : List α) (P : β → Prop) :
    (∃ y ∈ xs.map f, P y) ↔ ∃ x ∈ xs, P (f x) := by
  constructor
  · rintro ⟨y, hy, h⟩
    obtain ⟨x, hx, rfl⟩ := List.mem_map.mp hy
    exact ⟨x, hx, h⟩
  · rintro ⟨x, hx, h⟩
    exact ⟨f x, List.mem_map.mpr ⟨x, hx, rfl⟩, h⟩

-- An injective renaming (in particular any bijection) cannot merge the
-- distinct voices witnessing a tension. Review and commit references
-- contain no elector identities to rename.
theorem admissible_renaming (j : Review) (ps : List SanghaPosition)
    (e : SanghaEvolution) (f : String → String)
    (inj : ∀ a b, f a = f b → a = b) (parents : List ParentSnapshot := []) :
    Admissible j (ps.map (renameElector f)) e parents ↔ Admissible j ps e parents := by
  have different : ∀ a b, f a ≠ f b ↔ a ≠ b :=
    fun a b => ⟨fun h eq => h (congrArg f eq), fun h eq => h (inj a b eq)⟩
  have license : ∀ n, Licensed j (ps.map (renameElector f)) e n ↔ Licensed j ps e n := by
    intro n
    cases n <;> simp only [Licensed, exists_map_iff, renameElector]
  simp only [Admissible, Grounded, SettlementsValid, ArticleIII, ArticleV, ClaimsWithinScope,
    TipSupports, ArticleVI, license,
    List.forall_mem_map, exists_map_iff, renameElector, different, Intact]

-- The maximum ranges only over matched assertions. No match yields
-- none, even for a claim at the lowest standing.
def matchedRanks (j : Review) (ps : List SanghaPosition) (c : Assertion) : List Nat :=
  let matchesClaim := fun d : Assertion => j.meaning d.statement == j.meaning c.statement
  ((ps.bind (·.claims)).filter matchesClaim).map (·.standing.rank)

variable {parents : List ParentSnapshot} {j : Review} {ps : List SanghaPosition} {e : SanghaEvolution}

-- The empty comparison recovers the original full-snapshot obligation.
theorem snapshot_scope_iff :
    ArticleV j ps e [] ↔
      (∀ n ∈ e.nodes, Licensed j ps e n) ∧
      (∀ edge ∈ e.edges, ∃ p ∈ ps, edge ∈ p.edges) ∧
      (∀ c ∈ e.claims, NodeId.ordinary c.statement.node ∈ e.nodes ∧ TipSupports j ps c) := by
  simp [ArticleV, FreshNode, FreshEdge, ClaimsWithinScope, InheritedClaim]

-- The structural audit can also receive a dangling declaration at a tip.
-- Require a complete witness explicitly, even before checking grounding.
def CompleteWitness (ps : List SanghaPosition) (edge : Edge) : Prop :=
  ∃ p ∈ ps, edge ∈ p.edges ∧ edge.subject ∈ p.nodes ∧ edge.object ∈ p.nodes

def GraphScope (j : Review) (ps : List SanghaPosition) (e : SanghaEvolution)
    (parents : List ParentSnapshot) : Prop :=
  (∀ n ∈ e.nodes, (∃ b ∈ parents, n ∈ b.nodes.map NodeId.ordinary) ∨ Licensed j ps e n) ∧
  (∀ edge ∈ e.edges, (∃ b ∈ parents, edge ∈ b.edges) ∨ CompleteWitness ps edge)

-- Equivalent positive account of the audit on projected snapshots.
theorem scope_iff_inherited_or_witnessed (ground : Grounded j ps) :
    ArticleV j ps e parents ↔ GraphScope j ps e parents ∧ ClaimsWithinScope j ps e parents := by
  unfold GraphScope
  rw [and_assoc]
  constructor
  · rintro ⟨nodes, edges, claims⟩
    refine ⟨?_, ?_, claims⟩
    · intro n hn
      by_cases h : ∃ b ∈ parents, n ∈ b.nodes.map NodeId.ordinary
      · exact .inl h
      · exact .inr (nodes n hn fun b hb mem => h ⟨b, hb, mem⟩)
    · intro edge he
      by_cases h : ∃ b ∈ parents, edge ∈ b.edges
      · exact .inl h
      · obtain ⟨p, hp, held⟩ := edges edge he fun b hb mem => h ⟨b, hb, mem⟩
        exact .inr ⟨p, hp, held, (ground.1 p hp).2 edge held⟩
  · rintro ⟨nodes, edges, claims⟩
    refine ⟨?_, ?_, claims⟩
    · intro n hn fresh
      rcases nodes n hn with ⟨b, hb, mem⟩ | license
      · exact (fresh b hb mem).elim
      · exact license
    · intro edge he fresh
      rcases edges edge he with ⟨b, hb, mem⟩ | ⟨p, hp, held, _⟩
      · exact (fresh b hb mem).elim
      · exact ⟨p, hp, held⟩

theorem snapshot_implies_relative (h : Admissible j ps e) :
    Admissible j ps e parents := by
  obtain ⟨g, s, provenance, scope, keep⟩ := h
  obtain ⟨nodes, edges, claims⟩ := snapshot_scope_iff.mp scope
  refine ⟨g, s, provenance, ⟨fun n hn _ => nodes n hn, fun a ha _ => edges a ha, ?_⟩, keep⟩
  exact fun c hc => ⟨(claims c hc).1, .inr (claims c hc).2⟩

theorem standing_bounded (h : Admissible j ps e parents) (c : Assertion) (hc : c ∈ e.claims)
    (introduced : ¬ InheritedClaim parents c) :
    ∃ highest, (matchedRanks j ps c).max? = some highest ∧ c.standing.rank ≤ highest := by
  obtain ⟨_, _, _, scope, _⟩ := h
  obtain ⟨p, hp, d, hd, same, le⟩ := (scope.2.2 c hc).2.resolve_left introduced
  have mem : d.standing.rank ∈ matchedRanks j ps c :=
    List.mem_map.mpr ⟨d, List.mem_filter.mpr
      ⟨List.mem_bind.mpr ⟨p, hp, hd⟩, by simp [same]⟩, rfl⟩
  cases hm : (matchedRanks j ps c).max? with
  | none => simp [List.max?_eq_none_iff.mp hm] at mem
  | some top =>
    have max_choice : ∀ a b : Nat, max a b = a ∨ max a b = b := by
      intro a b
      rcases Nat.le_total a b with ab | ba
      · exact .inr (Nat.max_eq_right ab)
      · exact .inl (Nat.max_eq_left ba)
    have upper := (List.max?_eq_some_iff Nat.le_refl max_choice
      (fun _ _ _ => Nat.max_le)).mp hm
    exact ⟨top, rfl, Nat.le_trans le (upper.2 _ mem)⟩

-- Without a sufficiently strong tip, one parent must supply this exact
-- statement on its own node at an equal or higher standing.
theorem inherited_standing_bounded (h : Admissible j ps e parents)
    (c : Assertion) (hc : c ∈ e.claims) (unsupported : ¬ TipSupports j ps c) :
    ∃ b ∈ parents, c.statement.node ∈ b.nodes ∧
      ∃ d ∈ b.claims, d.statement = c.statement ∧ c.standing.rank ≤ d.standing.rank :=
  (h.2.2.2.1.2.2 c hc).2.resolve_right unsupported

theorem uncontested_position_survives (h : Admissible j ps e parents)
    (p : SanghaPosition) (hp : p ∈ ps) (quiet : ∀ c ∈ p.claims, Uncontested j c) :
    (∀ n ∈ p.nodes, NodeId.ordinary n ∈ e.nodes) ∧
    (∀ edge ∈ p.edges, edge ∈ e.edges) ∧ (∀ c ∈ p.claims, c ∈ e.claims) := by
  obtain ⟨_, _, _, _, inheritAll⟩ := h
  obtain ⟨nodes, edges, claims⟩ := inheritAll p hp
  exact ⟨nodes, edges, fun c hc => claims c hc (quiet c hc)⟩

theorem unresolved_question_linked (h : Admissible j ps e parents)
    (t : Tension) (ht : Unresolved j e t) :
    NodeId.question t ∈ e.nodes ∧ t ∈ e.questionLinks := by
  obtain ⟨_, _, ⟨_, _, questions, _⟩, _, _⟩ := h
  exact questions t ht.1 ht

-- A new node absent from every tip must itself be the linked question.
theorem introduced_node_is_question (h : Admissible j ps e parents) (n : NodeId)
    (hn : n ∈ e.nodes) (introduced : FreshNode parents n)
    (fresh : ∀ p ∈ ps, ∀ id ∈ p.nodes, n ≠ .ordinary id) :
    ∃ t, n = .question t ∧ Unresolved j e t ∧ t ∈ e.questionLinks := by
  have scope := h.2.2.2.1
  have license := scope.1 n hn introduced
  cases n with
  | ordinary id =>
    obtain ⟨p, hp, held⟩ := license
    exact (fresh p hp id held rfl).elim
  | question t =>
    exact ⟨t, rfl, license, (unresolved_question_linked h t license).2⟩

-- One tip must witness an introduced triple and both endpoints.
theorem edge_witnessed (h : Admissible j ps e parents) (edge : Edge) (he : edge ∈ e.edges)
    (introduced : FreshEdge parents edge) :
    ∃ p ∈ ps, edge ∈ p.edges ∧ edge.subject ∈ p.nodes ∧ edge.object ∈ p.nodes := by
  obtain ⟨ground, _, _, scope, _⟩ := h
  obtain ⟨p, hp, held⟩ := scope.2.1 edge he introduced
  exact ⟨p, hp, held, (ground.1 p hp).2 edge held⟩

-- Union makes no settlement. It carries every tip, every assertion and
-- exactly one question identity per supplied conflict.
def unionSynthesis (name : String) (j : Review) (ps : List SanghaPosition) : SanghaEvolution :=
  { name := name
    nodes := (ps.bind (·.nodes)).map NodeId.ordinary ++ j.tensions.map NodeId.question
    edges := ps.bind (·.edges)
    claims := ps.bind (·.claims)
    sources := ps.map (·.tip)
    questionLinks := j.tensions
    settlements := [] }

theorem union_satisfies_article_iii (name : String) (j : Review) (ps : List SanghaPosition) :
    ArticleIII j ps (unionSynthesis name j ps) := by
  simp [ArticleIII, Unresolved, unionSynthesis, List.mem_map]
  exact fun p hp => ⟨p, hp, rfl⟩

theorem union_satisfies_article_v (name : String) (ground : Grounded j ps) :
    ArticleV j ps (unionSynthesis name j ps) := by
  refine ⟨?_, ?_, ?_⟩
  · intro n hn _
    cases n <;> simpa [unionSynthesis, Licensed, Unresolved, List.mem_map, List.mem_bind] using hn
  · intro edge he _
    exact List.mem_bind.mp he
  · intro c hc
    obtain ⟨p, hp, hc⟩ := List.mem_bind.mp (show c ∈ ps.bind (·.claims) from hc)
    have hn := (ground.1 p hp).1 c hc
    exact ⟨List.mem_append.mpr (.inl (List.mem_map.mpr
      ⟨_, List.mem_bind.mpr ⟨p, hp, hn⟩, rfl⟩)), .inr ⟨p, hp, c, hc, rfl, Nat.le_refl _⟩⟩

theorem union_admissible (name : String) (ground : Grounded j ps) :
    Admissible j ps (unionSynthesis name j ps) := by
  refine ⟨ground, by simp [SettlementsValid, unionSynthesis],
    union_satisfies_article_iii .., union_satisfies_article_v name ground, ?_⟩
  intro p hp
  refine ⟨?_, ?_, ?_⟩
  · intro n hn
    exact List.mem_append.mpr (.inl (List.mem_map.mpr
      ⟨n, List.mem_bind.mpr ⟨p, hp, hn⟩, rfl⟩))
  · exact fun edge he => List.mem_bind.mpr ⟨p, hp, he⟩
  · exact fun c hc _ => List.mem_bind.mpr ⟨p, hp, hc⟩

-- A trail review. The status remains disputed, so the commit links a
-- question. The fee disagreement is settled by a third, already held
-- statement. The map, trail and their edge survive unchanged.
namespace TrailExample

private def status : Tension := ⟨"open", "closed"⟩
private def fee : Tension := ⟨"free", "paid"⟩
private def review : Review where
  meaning s := if s.text = "Passage is possible" then "open" else s.text
  tensions := [status, fee]
  reconciles t key := t = fee ∧ key = "free on weekdays"

private def trail (text : String) (standing : Standing) : Assertion :=
  ⟨⟨"trail", text⟩, standing⟩
private def marks : Edge := ⟨"map", "shows", "trail"⟩
private def quiet : Assertion := ⟨⟨"map", "north is up"⟩, .verified⟩
private def synthesis := trail "free on weekdays" .verified

private def cartographer : SanghaPosition :=
  ⟨"c", "h3", ["trail", "map"], [marks], [quiet, synthesis]⟩

private def tips : List SanghaPosition :=
  [⟨"a", "h1", ["trail"], [], [trail "open" .inference, trail "free" .verified]⟩,
   ⟨"b", "h2", ["trail"], [], [trail "closed" .verified, trail "paid" .verified]⟩,
   cartographer]

private def result : SanghaEvolution where
  name := "trail"
  nodes := [.ordinary "map", .ordinary "trail", .question status]
  edges := [marks]
  claims := [trail "Passage is possible" .openClaim, quiet, synthesis]
  sources := ["h1", "h2", "h3"]
  questionLinks := [status]
  settlements := [(fee, "free on weekdays")]

theorem valid_resolution : Admissible review tips result := by
  simp [Admissible, ArticleIII, ArticleV, ClaimsWithinScope, TipSupports, InheritedClaim,
    FreshNode, FreshEdge, ArticleVI, Licensed, Unresolved, Grounded,
    Intact, Holds, SettlementsValid, Uncontested, result, review, tips, cartographer, quiet, marks,
    trail, synthesis, status, fee, Standing.rank]

theorem invented_source_rejected :
    ¬ Admissible review tips { result with sources := "invented" :: result.sources } := by
  rintro ⟨_, _, ⟨_, cited, _⟩, _, _⟩
  have witness := cited _ (List.Mem.head _)
  simp [tips, cartographer] at witness

-- The other side is verified, but that is not a match for "open".
theorem promotion_rejected :
    ¬ Admissible review tips { result with
      claims := [trail "Passage is possible" .verified, quiet, synthesis] } := by
  rintro ⟨_, _, _, ⟨_, _, claims⟩, _⟩
  have witness := (claims _ (List.Mem.head _)).2
  simp [InheritedClaim, TipSupports, tips, cartographer, review, trail, synthesis, quiet,
    Standing.rank] at witness

theorem invented_claim_rejected :
    ¬ Admissible review tips { result with claims := trail "paved" .openClaim :: result.claims } := by
  rintro ⟨_, _, _, ⟨_, _, claims⟩, _⟩
  have witness := (claims _ (List.Mem.head _)).2
  simp [InheritedClaim, TipSupports, tips, cartographer, review, trail, synthesis, quiet] at witness

theorem invented_node_rejected :
    ¬ Admissible review tips { result with nodes := .ordinary "lake" :: result.nodes } := by
  rintro ⟨_, _, _, ⟨nodes, _, _⟩, _⟩
  have witness := nodes _ (List.Mem.head _) (by simp [FreshNode])
  simp [Licensed, tips, cartographer] at witness

theorem invented_edge_rejected :
    ¬ Admissible review tips { result with edges := ⟨"trail", "shows", "map"⟩ :: result.edges } := by
  rintro ⟨_, _, _, ⟨_, edges, _⟩, _⟩
  have witness := edges _ (List.Mem.head _) (by simp [FreshEdge])
  simp [tips, cartographer, marks] at witness

theorem dropped_uncontested_rejected :
    ¬ Admissible review tips { result with claims := [trail "Passage is possible" .openClaim, synthesis] } := by
  rintro ⟨_, _, _, _, inherited⟩
  have keep := (inherited cartographer (by simp [tips])).2.2
    quiet (List.Mem.head _) (by simp [Uncontested, review, quiet, status, fee])
  simp [quiet, trail, synthesis] at keep

theorem unlinked_question_rejected :
    ¬ Admissible review tips { result with questionLinks := [] } := by
  intro h
  have link := (unresolved_question_linked h status
    (by simp [Unresolved, review, result, status, fee])).2
  simp at link

theorem missing_question_node_rejected :
    ¬ Admissible review tips { result with nodes := [.ordinary "map", .ordinary "trail"] } := by
  intro h
  have node := (unresolved_question_linked h status
    (by simp [Unresolved, review, result, status, fee])).1
  simp at node

theorem extra_question_rejected :
    ¬ Admissible review tips { result with nodes := .question fee :: result.nodes } := by
  rintro ⟨_, _, _, ⟨nodes, _, _⟩, _⟩
  have license := nodes _ (List.Mem.head _) (by simp [FreshNode])
  simp [Licensed, Unresolved, result] at license

theorem choosing_side_rejected :
    ¬ Admissible review tips { result with
      nodes := [.ordinary "map", .ordinary "trail"]
      questionLinks := []
      settlements := (status, "open") :: result.settlements } := by
  rintro ⟨_, settlements, _, _, _⟩
  obtain ⟨_, _, _, absent, _⟩ := settlements _ (List.Mem.head _)
  simp [Holds, result, review, trail, status] at absent

-- A parent-only assertion cannot be used to settle the fee disagreement.
theorem parent_only_settlement_rejected :
    ¬ Admissible review (tips.take 2) { result with sources := ["h1", "h2"] }
      [⟨["map", "trail"], [marks], [quiet, synthesis]⟩] := by
  intro h
  obtain ⟨c, _, key, held⟩ := (h.2.1 _ (List.Mem.head _)).2.2.1
  unfold TipSupports at held
  rw [key] at held
  simp [TipSupports, tips, review, trail] at held

end TrailExample

namespace BaselineExample

private def review : Review := ⟨Statement.text, [], fun _ _ => False⟩
private def route : Edge := ⟨"map", "shows", "trail"⟩
private def other : Edge := ⟨"map", "avoids", "trail"⟩
private def first : ParentSnapshot := ⟨["trail"], [], []⟩
private def second : ParentSnapshot := ⟨["map", "trail"], [route], []⟩
private def tips : List SanghaPosition := [⟨"a", "h1", ["trail"], [], []⟩]
private def result : SanghaEvolution :=
  ⟨"atlas", [.ordinary "map", .ordinary "trail"], [route], [], ["h1"], [], []⟩

-- Only the second parent has the map and its edge. Neither needs a new
-- witness, and neither becomes evidence that the elector held it.
theorem inherited_only :
    Admissible review tips result [first, second] ∧
    Admissible review tips result [second, first] ∧
    ¬ Admissible review tips result [first] ∧
    ¬ Admissible review tips result := by
  simp [Admissible, Grounded, Intact, SettlementsValid, ArticleIII, ArticleV,
    FreshNode, FreshEdge, Licensed, ClaimsWithinScope, TipSupports, InheritedClaim,
    ArticleVI, review, tips,
    result, first, second]

-- Both endpoints are inherited. A different relationship is a new edge.
theorem changed_relationship_rejected :
    ¬ Admissible review tips { result with edges := [other] } [second] := by
  intro h
  have witness := edge_witnessed h other (by simp) (by simp [FreshEdge, second, other, route])
  simp [tips] at witness

-- A tip can supply a genuinely new edge on existing endpoints.
theorem new_edge_held :
    Admissible review [⟨"a", "h1", ["map", "trail"], [other], []⟩]
      { result with edges := [other] } [second] := by
  simp [Admissible, Grounded, Intact, SettlementsValid, ArticleIII, ArticleV,
    FreshNode, FreshEdge, Licensed, ClaimsWithinScope, TipSupports, InheritedClaim,
    ArticleVI, review, result,
    second, other]

-- The parent and a second tip both hold the missing endpoint. Neither
-- can complete the first tip's dangling declaration.
theorem split_witness_rejected :
    ¬ Admissible review [⟨"a", "h1", ["map"], [other], []⟩, ⟨"b", "h2", ["trail"], [], []⟩]
      { result with edges := [other], sources := ["h1", "h2"] } [second] := by
  intro h
  have witness := edge_witnessed h other (by simp) (by simp [FreshEdge, second, other, route])
  simp [other] at witness

theorem new_node_rejected :
    ¬ Admissible review tips { result with nodes := .ordinary "lake" :: result.nodes }
      [first, second] := by
  intro h
  have license := h.2.2.2.1.1 _ (List.Mem.head _) (by simp [FreshNode, first, second])
  simp [Licensed, tips] at license

-- Inheriting the map does not authorize an assertion about it.
theorem new_claim_rejected :
    ¬ Admissible review tips { result with claims := [⟨⟨"map", "accurate"⟩, .verified⟩] }
      [second] := by
  intro h
  have held := (h.2.2.2.1.2.2 _ (List.Mem.head _)).2
  simp [InheritedClaim, TipSupports, second, tips] at held

private def note (level : Standing) : Assertion := ⟨⟨"map", "old text"⟩, level⟩
private def recorded (level : Standing) : ParentSnapshot :=
  { second with claims := [note level] }
private def carrying (c : Assertion) := { result with claims := [c] }

-- Only one merge parent has the assertion. The elector holds just the trail.
theorem carried_claim :
    Admissible review tips (carrying (note .openClaim)) [first, recorded .openClaim] ∧
    Admissible review tips (carrying (note .openClaim)) [recorded .openClaim, first] ∧
    Admissible review tips (carrying (note .inference)) [recorded .verified] := by
  simp [Admissible, Grounded, Intact, SettlementsValid, ArticleIII, ArticleV,
    FreshNode, FreshEdge, Licensed, ClaimsWithinScope, TipSupports, InheritedClaim,
    ArticleVI, review, tips, carrying, result, recorded, first, second, note, Standing.rank]

-- Even a reviewer who equates the two wordings cannot turn the parent's
-- wording into a tip witness for the paraphrase.
private def equivalent : Review :=
  { review with meaning := fun s => if s.text = "rephrased" then "old text" else s.text }
private def paraphrase : Assertion := ⟨⟨"map", "rephrased"⟩, .openClaim⟩

theorem parent_limits :
    ¬ Admissible review tips (carrying (note .verified)) [recorded .openClaim] ∧
    ¬ Admissible equivalent tips (carrying paraphrase) [recorded .verified] ∧
    ¬ Admissible review tips (carrying ⟨⟨"trail", "old text"⟩, .openClaim⟩) [recorded .verified] ∧
    ¬ Admissible review tips (carrying (note .openClaim))
      [second, { first with claims := [note .verified] }] := by
  simp [Admissible, Grounded, Intact, SettlementsValid, ArticleIII, ArticleV,
    FreshNode, FreshEdge, Licensed, ClaimsWithinScope, TipSupports, InheritedClaim,
    ArticleVI, review, tips, carrying, result, recorded, first, second, note, Standing.rank,
    equivalent, paraphrase]

-- A stronger participating assertion licenses both the higher standing
-- and the paraphrase. Article VI keeps the elector's original wording.
theorem tip_supports_revision :
    Admissible equivalent [⟨"a", "h1", ["map", "trail"], [], [note .verified]⟩]
      { result with claims := [note .verified, paraphrase] } [recorded .openClaim] := by
  simp [Admissible, Grounded, Intact, SettlementsValid, ArticleIII, ArticleV,
    FreshNode, FreshEdge, Licensed, ClaimsWithinScope, TipSupports, InheritedClaim,
    ArticleVI, Uncontested, review, result, recorded, second, note, Standing.rank,
    equivalent, paraphrase]

-- A carried assertion still needs its node in the resulting graph.
theorem missing_claim_node_rejected :
    ¬ Admissible review tips { result with
      nodes := [.ordinary "trail"], edges := []
      claims := [note .openClaim] } [recorded .openClaim] := by
  intro h
  have present := (h.2.2.2.1.2.2 _ (List.Mem.head _)).1
  simp [note] at present

end BaselineExample
