import Resolution

-- Executable examples for the structural part of Article V. No claim
-- matching or reconstruction of a review from Git is attempted here.
namespace ResolutionFixtures

local instance (j : Review) (ps : List SanghaPosition) (e : SanghaEvolution) (n : NodeId) :
    Decidable (Licensed j ps e n) := by
  cases n <;> simp only [Licensed, Unresolved] <;> infer_instance

local instance (ps : List SanghaPosition) (a : Edge) : Decidable (CompleteWitness ps a) := by
  unfold CompleteWitness
  infer_instance

local instance (j : Review) (ps : List SanghaPosition) (e : SanghaEvolution)
    (bs : List ParentSnapshot) : Decidable (GraphScope j ps e bs) := by
  unfold GraphScope
  infer_instance

local instance (bs : List ParentSnapshot) (n : NodeId) : Decidable (FreshNode bs n) := by
  unfold FreshNode
  infer_instance

local instance (bs : List ParentSnapshot) (a : Edge) : Decidable (FreshEdge bs a) := by
  unfold FreshEdge
  infer_instance

structure Settlement where
  name : String
  parents : List ParentSnapshot
  tips : List ParentSnapshot
  result : ParentSnapshot
  question : Option String := none
  move : Option (String × String) := none

-- Moves are explicit inputs to the model. The Git side sees only trees.
-- In these single-parent move cases both names at a tip mean distinct nodes.
def project (move : Option (String × String)) (g : ParentSnapshot) : ParentSnapshot :=
  match move with
  | none => g
  | some (src, dst) =>
    if dst ∈ g.nodes then g else
    let rename := fun n => if n = src then dst else n
    { g with nodes := g.nodes.map rename
             edges := g.edges.map fun a =>
               { a with subject := rename a.subject, object := rename a.object } }

private def trail : ParentSnapshot := ⟨["trail"], [], []⟩
private def pair : ParentSnapshot := ⟨["map", "trail"], [], []⟩
private def shows : Edge := ⟨"map", "shows", "trail"⟩
private def linked : ParentSnapshot := { pair with edges := [shows] }
private def changed : ParentSnapshot := { pair with edges := [{ shows with relationship := "avoids" }] }
private def dangling : ParentSnapshot := ⟨["map"], [shows], []⟩
private def question : ParentSnapshot := ⟨["trail", "access"], [], []⟩
private def oldTarget : ParentSnapshot := ⟨["map", "path"], [], []⟩
private def oldTargetLink : ParentSnapshot :=
  { oldTarget with edges := [⟨"map", "shows", "path"⟩] }
private def oldMap : ParentSnapshot := ⟨["atlas", "trail"], [], []⟩
private def oldLink : ParentSnapshot := { oldMap with edges := [{ shows with subject := "atlas" }] }

-- Changing either endpoint preserves the triple only for a fresh name.
theorem projected_links :
    (project (some ("atlas", "map")) oldLink).edges = [shows] ∧
    (project (some ("path", "trail")) oldTargetLink).edges = [shows] ∧
    (project (some ("atlas", "map")) { oldLink with nodes := ["atlas", "map", "trail"] }).edges =
      oldLink.edges := by
  decide

def cases : List Settlement := [
  { name := "inherited", parents := [linked], tips := [trail], result := linked },
  { name := "unheld-node-and-link", parents := [trail], tips := [trail], result := linked },
  { name := "held-node-only", parents := [trail], tips := [pair], result := linked },
  { name := "complete-tip", parents := [trail], tips := [trail, linked], result := linked },
  { name := "split-tip", parents := [pair], tips := [dangling, trail], result := linked },
  { name := "changed-verb", parents := [linked], tips := [linked], result := changed },
  { name := "held-revision", parents := [linked], tips := [changed], result := changed },
  { name := "second-parent", parents := [trail, linked], tips := [trail], result := linked },
  { name := "first-parent", parents := [linked, trail], tips := [trail], result := linked },
  { name := "merge-introduction", parents := [trail, linked], tips := [linked], result := changed },
  { name := "open-question", parents := [trail], tips := [trail], result := question,
    question := some "access" },
  { name := "unnamed-question", parents := [trail], tips := [trail], result := question },
  { name := "question-edge", parents := [trail], tips := [trail],
    result := { question with edges := [⟨"access", "asks", "trail"⟩] }, question := some "access" },
  { name := "moved-subject", parents := [oldMap], tips := [oldLink], result := linked,
    move := some ("atlas", "map") },
  { name := "occupied-subject", parents := [oldMap],
    tips := [{ oldLink with nodes := ["atlas", "map", "trail"] }], result := linked,
    move := some ("atlas", "map") },
  -- The second parent distinguishes atlas and map, so there is no move.
  { name := "coexisting-subjects", parents := [oldLink,
      { oldLink with nodes := ["atlas", "map", "trail"] }], tips := [oldLink], result := linked },
  { name := "moved-target", parents := [oldTargetLink], tips := [trail], result := linked,
    move := some ("path", "trail") },
  { name := "old-target-witness", parents := [oldTarget], tips := [oldTargetLink], result := linked,
    move := some ("path", "trail") },
  { name := "occupied-target", parents := [oldTarget],
    tips := [{ oldTargetLink with nodes := ["map", "path", "trail"] }], result := linked,
    move := some ("path", "trail") }
]

-- The closed fixture vocabulary uses ASCII slugs. Render one JSON object
-- per case using only the pinned Lean core library.
private def array (xs : List String) := "[" ++ String.intercalate "," xs ++ "]"
private def edge (a : Edge) := array ([a.subject, a.relationship, a.object].map reprStr)
private def graph (g : ParentSnapshot) :=
  "{\"nodes\":" ++ array (g.nodes.map reprStr) ++ ",\"edges\":" ++ array (g.edges.map edge) ++ "}"

def render (s : Settlement) : String :=
  let bs := s.parents.map (project s.move)
  let ps : List SanghaPosition := (s.tips.map (project s.move)).enum.map fun (i, g) =>
    ⟨toString i, toString i, g.nodes, g.edges, []⟩
  let t : Tension := ⟨"open", "closed"⟩
  let questions := s.question.toList.map fun _ => t
  let j : Review := ⟨Statement.text, questions, fun _ _ => False⟩
  let id := fun n => if some n = s.question then NodeId.question t else NodeId.ordinary n
  let e : SanghaEvolution :=
    ⟨s.name, s.result.nodes.map id, s.result.edges, [], ps.map (·.tip), questions, []⟩
  let nodes := s.result.nodes.filterMap fun n =>
    if FreshNode bs (id n) then
      some (array [reprStr n, "null", toString (decide (Licensed j ps e (.ordinary n)))])
    else none
  let edges := e.edges.filterMap fun a =>
    if FreshEdge bs a then
      some (array [reprStr a.subject, array [reprStr a.relationship, reprStr a.object],
                   toString (decide (CompleteWitness ps a))])
    else none
  "{\"name\":" ++ reprStr s.name ++ ",\"parents\":" ++ array (s.parents.map graph) ++
    ",\"tips\":" ++ array (s.tips.map graph) ++ ",\"result\":" ++ graph s.result ++
    ",\"question\":" ++ reprStr (s.question.getD "") ++ ",\"introduced\":" ++ array (nodes ++ edges) ++
    ",\"accepted\":" ++ toString (decide (GraphScope j ps e bs)) ++ "}"

end ResolutionFixtures

def main (args : List String) : IO Unit := do
  let file := "../parity/resolutions.json"
  let text := "[\n" ++ String.intercalate ",\n" (ResolutionFixtures.cases.map ResolutionFixtures.render) ++ "\n]\n"
  if args == ["write"] then IO.FS.writeFile file text
  else if (← IO.FS.readFile file) != text then
    throw (IO.userError "stale resolutions.json: run lake env lean --run ResolutionFixtures.lean write")
