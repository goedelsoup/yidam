// Dafny specification: sangha resolution soundness.
//
// Two key theorems:
//   Article V — Resolution scope fidelity:
//     No claim appears in the evolution unless at least one elector position held it.
//     ("Resolution is synthesis, not generation.")
//
//   Article III — Tip hashes and open questions:
//     The cited hashes are exactly the participating tip hashes.
//     Every unresolved tension becomes an open question.
//
// Run: dafny verify yidam/sdks/spec/sangha.dfy

module YidamSangha {

  // ── Types ─────────────────────────────────────────────────────────────────────

  datatype Option<T> = None | Some(value: T)

  // A claim held by a sangha position (simplified — full claim type in graph.dfy).
  //
  // `text` is the whole of a claim's identity here, so `ArticleV` below is decided by string
  // equality. That is a modelling choice, not a rule a checker may inherit: measured against a
  // derived repository's 29 resolutions, no claim a resolution introduced appears byte-identically
  // at any participating tip, and the corpus's own extractor returns a different string for one
  // claim depending on where the source line-wraps. The theorems still hold — they are about a
  // sequence of values with decidable equality — but `Claim(text)` is not a claim identity for
  // real commits. CONSTITUTION.md Article V ("On identity") puts that judgement with the
  // synthesizer and leaves the gatable half to nodes and edges; see docs/rfcs/0008-emergent-claims.md.
  datatype Claim = Claim(text: string)

  // A sangha position: one elector's current branch-tip view.
  datatype SanghaPosition = SanghaPosition(
    elector: string,
    branch: string,
    tip_hash: string,
    claims: seq<Claim>
  )

  // Article V, "On identity": the synthesizer supplies pairs of conflicting
  // claims from the participating tips. Silence supplies no such judgement.
  // Each pair also identifies its question, separate from asserted claims.
  datatype Tension = Tension(left: Claim, right: Claim)

  // The synthesizer judges conflict. The participating tips must still
  // witness two distinct claims held by different electors.
  predicate JudgementsGrounded(ps: seq<SanghaPosition>, judged: set<Tension>) {
    forall t :: t in judged ==>
      t.left != t.right &&
      exists i, j :: 0 <= i < |ps| && 0 <= j < |ps| &&
        ps[i].elector != ps[j].elector &&
        t.left in ps[i].claims && t.right in ps[j].claims
  }

  // A rigpa evolution: the synthesis of all positions.
  datatype SanghaEvolution = SanghaEvolution(
    name: string,
    branch: string,
    tip_hash: string,
    claims: seq<Claim>,          // synthesized claims
    source_hashes: seq<string>,  // contributing elector tip hashes
    open_questions: set<Tension>,
    settlements: map<Tension, Claim>  // pair to the claim synthesizing it
  )

  // Protocol step 5 forbids settling a disagreement by choosing a side.
  // Record a synthesis replacing both sides. Article V requires that claim
  // to be held. Whether it reconciles the pair is the synthesizer's judgement.
  predicate Resolved(t: Tension, evo: SanghaEvolution) {
    t in evo.settlements && evo.settlements[t] in evo.claims &&
    t.left !in evo.claims && t.right !in evo.claims
  }

  // ── Article V — Resolution scope fidelity ─────────────────────────────────────
  //
  // Every claim in the evolution was held by at least one elector.
  // This is the formal statement that resolution is synthesis, not generation.
  //
  // The predicate is stated over claims because that is what this module models. The
  // *gatable* instance of the same predicate is over nodes and edges, and it lives in
  // `yidam/cli/src/cmd/lint/scope.rs` (`resolution-scope-unheld`): the shape is identical —
  // membership of an introduced item in the union of what the recorded tips held — and only
  // the identity differs, which is the whole of why one of them can gate and the other
  // cannot. See `Claim` above.

  predicate ArticleV(positions: seq<SanghaPosition>, evo: SanghaEvolution) {
    forall c :: c in evo.claims ==>
      exists i :: 0 <= i < |positions| && c in positions[i].claims
  }

  // Union makes no choice between conflicting claims. Keep the supplied
  // judgements as questions, outside the claims constrained by Article V.
  function UnionSynthesis(name: string, positions: seq<SanghaPosition>, judged: set<Tension>): SanghaEvolution {
    SanghaEvolution(
      name := name,
      branch := "refs/heads/rigpa/" + name,
      tip_hash := "",     // set at commit time
      claims := CollectClaims(positions),
      source_hashes := CollectHashes(positions),
      open_questions := judged,
      settlements := map[]
    )
  }

  function CollectClaims(positions: seq<SanghaPosition>): seq<Claim>
    decreases |positions|
  {
    if |positions| == 0 then []
    else positions[0].claims + CollectClaims(positions[1..])
  }

  function CollectHashes(positions: seq<SanghaPosition>): seq<string>
    decreases |positions|
  {
    if |positions| == 0 then []
    else [positions[0].tip_hash] + CollectHashes(positions[1..])
  }

  lemma CollectClaimsCovers(positions: seq<SanghaPosition>, c: Claim)
    requires exists i :: 0 <= i < |positions| && c in positions[i].claims
    ensures c in CollectClaims(positions)
    decreases |positions|
  {
    if |positions| > 0 {
      var i :| 0 <= i < |positions| && c in positions[i].claims;
      if i == 0 {
        assert c in positions[0].claims;
      } else {
        CollectClaimsCovers(positions[1..], c);
      }
    }
  }

  lemma CollectClaimsSound(positions: seq<SanghaPosition>, c: Claim)
    requires c in CollectClaims(positions)
    ensures exists i :: 0 <= i < |positions| && c in positions[i].claims
    decreases |positions|
  {
    if |positions| > 0 {
      if c in positions[0].claims {
        assert 0 < |positions| && c in positions[0].claims;
      } else {
        CollectClaimsSound(positions[1..], c);
        var j :| 0 <= j < |positions[1..]| && c in positions[1..][j].claims;
        assert 0 <= j + 1 < |positions| && c in positions[j + 1].claims;
      }
    }
  }

  // Article V holds for union synthesis.
  lemma UnionSynthesisArticleV(name: string, positions: seq<SanghaPosition>, judged: set<Tension>)
    requires JudgementsGrounded(positions, judged)
    ensures ArticleV(positions, UnionSynthesis(name, positions, judged))
  {
    var evo := UnionSynthesis(name, positions, judged);
    forall c | c in evo.claims ensures exists i :: 0 <= i < |positions| && c in positions[i].claims {
      CollectClaimsSound(positions, c);
    }
  }

  // ── Article III — Tip hashes and open questions ─────────────────────────────────────
  //
  // As in Lean's ArticleIII, compare membership in both directions.
  // Order and repeated hashes do not affect which tips were cited.
  // Every tension that was not resolved becomes an open question.

  predicate ArticleIII_Hashes(positions: seq<SanghaPosition>, evo: SanghaEvolution) {
    (forall i :: 0 <= i < |positions| ==> positions[i].tip_hash in evo.source_hashes) &&
    (forall h :: h in evo.source_hashes ==>
      exists i :: 0 <= i < |positions| && positions[i].tip_hash == h)
  }

  predicate ArticleIII_OpenQuestions(judged: set<Tension>, evo: SanghaEvolution) {
    evo.open_questions <= judged && evo.settlements.Keys <= judged &&
    (forall t :: t in judged ==>
      (t in evo.open_questions && t !in evo.settlements) ||
      (Resolved(t, evo) && t !in evo.open_questions))
  }

  // Hashes collected from all positions are all present in source_hashes.
  lemma CollectHashesCover(positions: seq<SanghaPosition>, i: int)
    requires 0 <= i < |positions|
    ensures positions[i].tip_hash in CollectHashes(positions)
    decreases |positions|
  {
    if i == 0 {
      assert positions[0].tip_hash in CollectHashes(positions);
    } else {
      CollectHashesCover(positions[1..], i - 1);
      assert positions[i].tip_hash in CollectHashes(positions[1..]);
    }
  }

  lemma CollectHashesSound(positions: seq<SanghaPosition>, h: string)
    requires h in CollectHashes(positions)
    ensures exists i :: 0 <= i < |positions| && positions[i].tip_hash == h
    decreases |positions|
  {
    assert |positions| > 0;
    if h != positions[0].tip_hash {
      CollectHashesSound(positions[1..], h);
      var j :| 0 <= j < |positions[1..]| && positions[1..][j].tip_hash == h;
      assert 0 <= j + 1 < |positions| && positions[j + 1].tip_hash == h;
    }
  }

  lemma UnionSynthesisArticleIII(name: string, positions: seq<SanghaPosition>, judged: set<Tension>)
    requires JudgementsGrounded(positions, judged)
    ensures ArticleIII_Hashes(positions, UnionSynthesis(name, positions, judged))
    ensures ArticleIII_OpenQuestions(judged, UnionSynthesis(name, positions, judged))
  {
    forall i | 0 <= i < |positions|
      ensures positions[i].tip_hash in UnionSynthesis(name, positions, judged).source_hashes
    {
      CollectHashesCover(positions, i);
    }
    forall h | h in UnionSynthesis(name, positions, judged).source_hashes
      ensures exists i :: 0 <= i < |positions| && positions[i].tip_hash == h
    {
      CollectHashesSound(positions, h);
    }
  }

  // ── Resolution soundness — combined ───────────────────────────────────────────

  predicate ResolutionSound(positions: seq<SanghaPosition>, judged: set<Tension>, evo: SanghaEvolution) {
    JudgementsGrounded(positions, judged) &&
    ArticleV(positions, evo) &&
    ArticleIII_Hashes(positions, evo) &&
    ArticleIII_OpenQuestions(judged, evo)
  }

  lemma UnionSynthesisIsSound(name: string, positions: seq<SanghaPosition>, judged: set<Tension>)
    requires JudgementsGrounded(positions, judged)
    ensures ResolutionSound(positions, judged, UnionSynthesis(name, positions, judged))
  {
    UnionSynthesisArticleV(name, positions, judged);
    UnionSynthesisArticleIII(name, positions, judged);
  }

  lemma InventedSourceFails(ps: seq<SanghaPosition>, judged: set<Tension>, e: SanghaEvolution, h: string)
    requires h in e.source_hashes
    requires forall i :: 0 <= i < |ps| ==> ps[i].tip_hash != h
    ensures !ResolutionSound(ps, judged, e)
  {
  }

  // Change only the source list of an otherwise sound union.
  lemma SourceMembershipExamples()
  {
    var ps := [SanghaPosition("a", "ma/a", "h1", []),
               SanghaPosition("b", "ma/b", "h2", [])];
    var e := UnionSynthesis("trail", ps, {});
    UnionSynthesisIsSound("trail", ps, {});
    assert ResolutionSound(ps, {}, e.(source_hashes := ["h2", "h1", "h1"]));
    assert !ResolutionSound(ps, {}, e.(source_hashes := ["h1"]));
    var extra := e.(source_hashes := ["h1", "h2", "invented"]);
    InventedSourceFails(ps, {}, extra, "invented");
    assert !ResolutionSound(ps, {}, extra);
  }

  lemma EmptyUnionRejectsInventedSource()
  {
    var empty := UnionSynthesis("empty", [], {});
    UnionSynthesisIsSound("empty", [], {});
    var extra := empty.(source_hashes := ["invented"]);
    InventedSourceFails([], {}, extra, "invented");
    assert !ResolutionSound([], {}, extra);
  }

  // The former union kept both sides and every tip but asked nothing.
  lemma QuestionlessUnionFails()
    ensures exists ps: seq<SanghaPosition>, t: Tension, e: SanghaEvolution ::
      JudgementsGrounded(ps, {t}) && |ps| == 2 && t.left in ps[0].claims && t.right in ps[1].claims &&
      e.claims == CollectClaims(ps) && e.source_hashes == CollectHashes(ps) &&
      e.open_questions == {} && !Resolved(t, e) &&
      t.left != t.right && t.left in e.claims && t.right in e.claims &&
      ArticleV(ps, e) && ArticleIII_Hashes(ps, e) && !ResolutionSound(ps, {t}, e)
  {
    var t := Tension(Claim("open"), Claim("closed"));
    var ps := [SanghaPosition("a", "ma/a", "1", [t.left]),
               SanghaPosition("b", "ma/b", "2", [t.right])];
    var e := UnionSynthesis("status", ps, {t}).(open_questions := {});
    assert t.left in ps[0].claims && t.right in ps[1].claims;
    assert ps[0].elector != ps[1].elector;
    assert JudgementsGrounded(ps, {t});
    UnionSynthesisArticleV("status", ps, {t});
    UnionSynthesisArticleIII("status", ps, {t});
    CollectClaimsCovers(ps, t.left);
    CollectClaimsCovers(ps, t.right);
    assert !Resolved(t, e);
    assert !ArticleIII_OpenQuestions({t}, e);
    assert ArticleV(ps, e) && ArticleIII_Hashes(ps, e) && !ResolutionSound(ps, {t}, e);
  }

  lemma UnsupportedPairFails(ps: seq<SanghaPosition>, t: Tension, e: SanghaEvolution)
    requires t.left == t.right || t.left !in CollectClaims(ps) ||
      t.right !in CollectClaims(ps) ||
      (forall i, j :: 0 <= i < |ps| && 0 <= j < |ps| ==> ps[i].elector == ps[j].elector)
    ensures !ResolutionSound(ps, {t}, e)
  {
    if JudgementsGrounded(ps, {t}) {
      var i, j :| 0 <= i < |ps| && 0 <= j < |ps| &&
        ps[i].elector != ps[j].elector &&
        t.left in ps[i].claims && t.right in ps[j].claims;
      CollectClaimsCovers(ps, t.left);
      CollectClaimsCovers(ps, t.right);
    }
  }

  lemma ChoosingASideNeedsAQuestion(ps: seq<SanghaPosition>, t: Tension, e: SanghaEvolution)
    requires (t.left in e.claims) != (t.right in e.claims)
    requires t !in e.open_questions
    ensures !ResolutionSound(ps, {t}, e)
  {
    assert !Resolved(t, e);
  }

  lemma HeldSynthesisClosesPair(ps: seq<SanghaPosition>, t: Tension, c: Claim)
    requires JudgementsGrounded(ps, {t})
    requires c in CollectClaims(ps) && c != t.left && c != t.right
    ensures ResolutionSound(ps, {t}, UnionSynthesis("status", ps, {t}).(
      claims := [c], open_questions := {}, settlements := map[t := c]))
  {
    CollectClaimsSound(ps, c);
    UnionSynthesisArticleIII("status", ps, {t});
  }

  lemma SilenceNeedsNoQuestion(a: SanghaPosition, b: SanghaPosition, c: Claim)
    requires c in a.claims && c !in b.claims
    ensures c in UnionSynthesis("status", [a, b], {}).claims
    ensures UnionSynthesis("status", [a, b], {}).open_questions == {}
    ensures ResolutionSound([a, b], {}, UnionSynthesis("status", [a, b], {}))
  {
    UnionSynthesisIsSound("status", [a, b], {});
  }
}
