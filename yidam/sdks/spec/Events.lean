-- Exploratory, single-parent model of GRAPH.md's node events.
-- One claim slot per node. Links are opaque (relationship, target) pairs.
-- The withdraw verb covers two changes. Retraction keeps the node.
-- Whole-node withdrawal records a successor path or explicit absence.
-- The successor is metadata. No other path is written or checked.
namespace Events

abbrev Links := List (String × String)

structure Node where
  claim : Option String
  links : Links
  deriving DecidableEq, Repr

abbrev Graph := String → Option Node

inductive Change where
  | establish (claim : String) (links : Links)
  | revise (oldClaim newClaim : String) (links : Links)
  | withdrawClaim (oldClaim : String) (replacement : Option String) (links : Links)
  | withdrawNode (old : Node) (replacementPath : Option String)
  deriving DecidableEq, Repr

structure Event where
  id : String  -- stable event key, independent of the parent
  author : String
  reason : String
  path : String
  change : Change
  deriving DecidableEq, Repr

def before (e : Event) : Option Node :=
  match e.change with
  | .establish .. => none
  | .revise old _ links | .withdrawClaim old _ links => some ⟨some old, links⟩
  | .withdrawNode old _ => some old

def after (e : Event) : Option Node :=
  match e.change with
  | .establish text links | .revise _ text links => some ⟨some text, links⟩
  | .withdrawClaim _ replacement links => some ⟨replacement, links⟩
  | .withdrawNode .. => none

-- Replay is total. Only Valid histories license its results as evidence.
def write (g : Graph) (e : Event) : Graph :=
  fun path => if path = e.path then after e else g path

-- Newest first. The tail represents the unchanged parent history.
abbrev History := List Event

def current : History → Graph
  | [] => fun _ => none
  | e :: past => write (current past) e

def Enabled (past : History) (e : Event) : Prop :=
  e.id ∉ past.map Event.id ∧ current past e.path = before e ∧
    before e ≠ after e

-- The two forms have different effects even when both omit a successor.
theorem claim_retraction_keeps_links (past : History) (e : Event)
    (kind : e.change = .withdrawClaim old replacement links) :
    current (e :: past) e.path = some ⟨replacement, links⟩ := by
  simp [current, write, after, kind]

theorem node_withdrawal_removes_path (past : History) (e : Event)
    (kind : e.change = .withdrawNode old replacementPath) :
    current (e :: past) e.path = none := by
  simp [current, write, after, kind]

inductive Valid : History → Prop where
  | start : Valid []
  | record : Valid past → Enabled past e → Valid (e :: past)

-- Look up the actual parent and child values by replay, including the
-- original author and reason. No lookup in the present graph is needed.
def recover (id : String) : History → Option (Event × Option Node × Option Node)
  | [] => none
  | e :: past =>
    if e.id = id then some (e, current past e.path, current (e :: past) e.path)
    else recover id past

theorem provenance_recoverable {h : History} (valid : Valid h) (e : Event) (seen : e ∈ h) :
    recover e.id h = some (e, before e, after e) := by
  induction valid with
  | start => cases seen
  | @record past next _ enabled ih =>
    rcases List.mem_cons.mp seen with rfl | earlier
    · simp [recover, current, write, enabled.2.1]
    · have distinct : next.id ≠ e.id := by
        intro eq
        exact enabled.1 (eq.symm ▸ List.mem_map_of_mem Event.id earlier)
      simpa [recover, distinct] using ih earlier

-- Valid additions keep the old tail intact. This also covers repeated
-- edits at the same path, which need not commute.
theorem retained {past later : History} (valid : Valid (later ++ past))
    (e : Event) (seen : e ∈ past) :
    recover e.id (later ++ past) = some (e, before e, after e) :=
  provenance_recoverable valid e (List.mem_append_right _ seen)

-- No cross-node checks in this projection. Each event consults only its
-- own path and the set of used event ids.
def Independent (a b : Event) := a.path ≠ b.path ∧ a.id ≠ b.id

private theorem still_enabled {h : History} {a b : Event}
    (ind : Independent a b) (ok : Enabled h a) : Enabled (b :: h) a := by
  exact ⟨by simp [ind.2, ok.1], by simp [current, write, ind.1, ok.2.1], ok.2.2⟩

theorem commute {h : History} {a b : Event} (base : Valid h)
    (ha : Enabled h a) (hb : Enabled h b) (ind : Independent a b) :
    Valid (b :: a :: h) ∧ Valid (a :: b :: h) ∧
    current (b :: a :: h) = current (a :: b :: h) ∧ b :: a :: h ≠ a :: b :: h := by
  refine ⟨.record (.record base ha) (still_enabled ⟨Ne.symm ind.1, Ne.symm ind.2⟩ hb),
    .record (.record base hb) (still_enabled ind ha), ?_, ?_⟩
  · funext path
    by_cases atA : path = a.path
    · simp [current, write, atA, ind.1]
    · simp [current, write, atA]
  · intro eq
    exact ind.2 (congrArg Event.id (List.cons.inj eq).1.symm)

namespace Example

def first : Event :=
  ⟨"1", "Ada", "initial survey", "ford", .establish "shallow" []⟩
def correction : Event :=
  ⟨"2", "Bo", "new measurement", "ford", .revise "shallow" "deep" []⟩
def retraction : Event :=
  ⟨"3", "Ada", "instrument recalled", "ford", .withdrawClaim "deep" none []⟩

def trace := [retraction, correction, first]

theorem survey : Valid trace ∧ current trace "ford" = some ⟨none, []⟩ ∧
    recover correction.id trace =
      some (correction, some ⟨some "shallow", []⟩, some ⟨some "deep", []⟩) := by
  have ok : Valid trace := by
    refine .record (.record (.record .start ?_) ?_) ?_ <;>
      simp [Enabled, current, write, first, correction, retraction, before, after]
  exact ⟨ok, rfl, provenance_recoverable ok correction (by simp [trace])⟩

-- A correction needs an existing claim. Only one order is executable.
theorem dependent : Valid [correction, first] ∧ ¬ Valid [first, correction] := by
  constructor
  · refine .record (.record .start ?_) ?_ <;>
      simp [Enabled, current, write, first, correction, before, after]
  · intro invalid
    cases invalid with
    | record prev _ =>
      cases prev with
      | record _ enabled => cases enabled.2.1

-- The same final graph can also arise without any revision. Even the
-- existence of the measurement correction cannot be read off that graph.
def direct : Event :=
  ⟨"4", "Bo", "initial measurement", "ford", .establish "deep" []⟩

theorem snapshot_insufficient :
    Valid trace ∧ Valid [retraction, direct] ∧
    current trace = current [retraction, direct] ∧
    recover correction.id trace ≠ recover correction.id [retraction, direct] := by
  refine ⟨survey.1, .record (.record .start ?_) ?_, ?_, ?_⟩
  · simp [Enabled, current, write, direct, before, after]
  · simp [Enabled, current, write, direct, retraction, before, after]
  · funext path
    by_cases atFord : path = "ford" <;>
      simp [trace, current, write, first, correction, direct, retraction, atFord]
  · rw [survey.2.2]
    simp [recover, correction, retraction, direct]

-- A second history deletes a populated node, then
-- establishes a new node at the same path under a fresh event key.
def crossing : Node := ⟨some "deep", [("near", "bridge")]⟩
def mapped : Event :=
  ⟨"5", "Bo", "survey map", "ford", .establish "deep" crossing.links⟩
def removal : Event :=
  ⟨"6", "Ada", "duplicate crossing", "ford", .withdrawNode crossing (some "east-ford")⟩
def reuse : Event :=
  ⟨"7", "Bo", "new crossing", "ford", .establish "seasonal" []⟩

theorem deletion_and_reuse :
    Valid [reuse, removal, mapped] ∧
    current [removal, mapped] "ford" = none ∧
    current [reuse, removal, mapped] "ford" = some ⟨some "seasonal", []⟩ ∧
    recover mapped.id [reuse, removal, mapped] = some (mapped, none, some crossing) ∧
    recover removal.id [reuse, removal, mapped] = some (removal, some crossing, none) := by
  have ok : Valid [reuse, removal, mapped] := by
    refine .record (.record (.record .start ?_) ?_) ?_ <;>
      simp [Enabled, current, write, mapped, removal, reuse, crossing, before, after]
  exact ⟨ok, rfl, rfl, provenance_recoverable ok mapped (by simp),
    provenance_recoverable ok removal (by simp)⟩

theorem stale_removal_rejected : ¬ Enabled [direct] removal := by
  -- The claim matches, but the prior node lacks the expected link.
  simp [Enabled, current, write, direct, removal, crossing, before, after]

end Example
end Events
