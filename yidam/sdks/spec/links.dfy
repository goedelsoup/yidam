// Executable instance graph for RFC-0089. Paths are sequences of components
// from the filesystem root. The caller supplies the canonical corpus root,
// the walked instances and their classes, and the effective declarations.
module YidamLinks {
  type Path = seq<string>
  datatype Link = Link(source: Path, target: string, rel: string)
  datatype Resolution = Local(path: Path) | Missing(path: Path) | Escape | External

  predicate Separator(c: char) { c == '/' || c == '\\' }

  function Split(s: string, word: string := ""): Path
    decreases |s|
  {
    if s == "" then [word]
    else if Separator(s[0]) then [word] + Split(s[1..], "")
    else Split(s[1..], word + [s[0]])
  }

  predicate Ordinary(s: string) {
    s != "" && s != "." && s != ".." && forall c :: c in s ==> !Separator(c)
  }

  predicate Canonical(p: Path) {
    forall s :: s in p ==> Ordinary(s)
  }

  // Lexical normalization as in corpus/edges.rs. Parent at the filesystem
  // root stays there. Test the final path against the corpus boundary.
  function Normalize(parts: Path): Path
    ensures Canonical(Normalize(parts))
    decreases |parts|
  {
    if parts == [] then []
    else
      var init := Normalize(parts[..|parts|-1]);
      var last := parts[|parts|-1];
      if last == ".." && init != [] then init[..|init|-1]
      else if Ordinary(last) then init + [last]
      else init
  }

  lemma CanonicalFixed(p: Path)
    requires Canonical(p)
    ensures Normalize(p) == p
    decreases |p|
  {
    if p != [] {
      var n := |p|-1;
      assert p == p[..n] + [p[n]];
      CanonicalFixed(p[..n]);
      assert p[n] in p;
      assert Ordinary(p[n]);
      assert Normalize(p) == Normalize(p[..n]) + [p[n]];
    }
  }

  lemma NormalizeIdempotent(p: Path)
    ensures Normalize(Normalize(p)) == Normalize(p)
  {
    CanonicalFixed(Normalize(p));
  }

  // HTTP(S) has the historical graph.dfy classification. Such links
  // never supply a local instance edge. No network lookup is implied.
  function Resolve(root: Path, nodes: set<Path>, src: Path, raw: string): Resolution {
    if "https://" <= raw || "http://" <= raw then External
    else
      var dir := if src == [] || (raw != "" && Separator(raw[0])) then [] else src[..|src|-1];
      var p := Normalize(dir + Split(raw));
      if !(root <= p) then Escape
      else if root < p && p in nodes then Local(p)
      else Missing(p)
  }

  lemma LocalStaysInScope(root: Path, nodes: set<Path>, src: Path, raw: string)
    ensures var r := Resolve(root, nodes, src, raw);
      r.Local? ==> root < r.path && r.path in nodes && Canonical(r.path)
  {}

  // Instance-only version of the historical S2/S3 contract.
  predicate ValidCorpus(root: Path, nodes: set<Path>, links: set<Link>) {
    Canonical(root) &&
    (forall p :: p in nodes ==> (root < p && Canonical(p) &&
      exists l :: l in links && l.source == p)) &&
    (forall l :: l in links ==> (l.source in nodes &&
      (var r := Resolve(root, nodes, l.source, l.target); r.Local? || r.External?)))
  }

  // Positive transitive closure, shared by order grouping and node walks.
  // Squaring adds at least one previously absent pair until a fixed point.
  type Relation<T(==)> = set<(T, T)>

  function Universe<T(==,!new)>(v: set<T>): Relation<T> {
    set a, b | a in v && b in v :: (a,b)
  }

  function Square<T(==,!new)>(v: set<T>, e: Relation<T>): Relation<T>
    ensures Square(v, e) <= Universe(v)
  {
    set a, b | a in v && b in v && (exists k :: k in v && (a,k) in e && (k,b) in e) :: (a,b)
  }

  function Closure<T(==,!new)>(v: set<T>, e: Relation<T>): Relation<T>
    ensures e <= Closure(v,e)
    ensures Square(v, Closure(v,e)) <= Closure(v,e)
    decreases Universe(v) - e
  {
    var next := e + Square(v,e);
    if next == e then e else Closure(v,next)
  }

  // A witness uses original edges, with at least one step even when a == b.
  ghost predicate Walk<T(!new)>(v: set<T>, e: Relation<T>, a: T, b: T, p: seq<T>) {
    |p| >= 2 && p[0] == a && p[|p|-1] == b &&
    (forall x :: x in p ==> x in v) &&
    (forall i :: 0 <= i < |p|-1 ==> (p[i],p[i+1]) in e)
  }

  ghost predicate Reaches<T(!new)>(v: set<T>, e: Relation<T>, a: T, b: T) {
    exists p: seq<T> :: Walk(v,e,a,b,p)
  }

  lemma JoinWalks<T(!new)>(v: set<T>, e: Relation<T>, a: T, k: T, b: T)
    requires Reaches(v,e,a,k) && Reaches(v,e,k,b)
    ensures Reaches(v,e,a,b)
  {
    var p :| Walk(v,e,a,k,p);
    var q :| Walk(v,e,k,b,q);
    var w := p[..|p|-1] + q;
    forall i | 0 <= i < |w|-1
      ensures (w[i], w[i+1]) in e
    {
      if i < |p|-1 {
        assert w[i+1] == p[i+1];
      } else {
        var j := i - (|p|-1);
        assert (q[j], q[j+1]) in e;
      }
    }
    assert Walk(v,e,a,b,w);
  }

  lemma ClosureSound<T(!new)>(v: set<T>, e: Relation<T>, r: Relation<T>)
    requires forall pair :: pair in r ==> Reaches(v,e,pair.0,pair.1)
    ensures forall pair :: pair in Closure(v,r) ==> Reaches(v,e,pair.0,pair.1)
    decreases Universe(v) - r
  {
    var next := r + Square(v,r);
    if next != r {
      forall pair | pair in next
        ensures Reaches(v,e,pair.0,pair.1)
      {
        if pair !in r {
          var a,b := pair.0,pair.1;
          assert (a,b) in Square(v,r);
          var k :| k in v && (a,k) in r && (k,b) in r;
          JoinWalks(v,e,a,k,b);
        }
      }
      ClosureSound(v,e,next);
    }
  }

  lemma WalkInClosure<T(!new)>(v: set<T>, e: Relation<T>, a: T, b: T, p: seq<T>)
    requires Walk(v,e,a,b,p)
    ensures (a,b) in Closure(v,e)
    decreases |p|
  {
    if |p| == 2 {
      assert (p[0],p[1]) in e;
    } else {
      var k := p[1];
      assert p == [a] + p[1..];
      assert Walk(v,e,k,b,p[1..]);
      WalkInClosure(v,e,k,b,p[1..]);
      assert a in p && k in p && b in p;
      assert (a,b) in Square(v,Closure(v,e));
    }
  }

  lemma ClosureExact<T(!new)>(v: set<T>, e: Relation<T>, a: T, b: T)
    requires e <= Universe(v)
    ensures (a,b) in Closure(v,e) <==> Reaches(v,e,a,b)
  {
    if (a,b) in Closure(v,e) {
      forall pair | pair in e
        ensures Reaches(v,e,pair.0,pair.1)
      {
        assert (pair.0,pair.1) in Universe(v);
        assert pair.0 in v && pair.1 in v;
        var w := [pair.0,pair.1];
        forall x | x in w ensures x in v { assert x == pair.0 || x == pair.1; }
        forall i | 0 <= i < |w|-1 ensures (w[i],w[i+1]) in e { assert i == 0; }
        assert Walk(v,e,pair.0,pair.1,[pair.0,pair.1]);
      }
      ClosureSound(v,e,e);
      assert Reaches(v,e,a,b);
    } else if Reaches(v,e,a,b) {
      var p :| Walk(v,e,a,b,p);
      WalkInClosure(v,e,a,b,p);
    }
  }

  function Mutual<T(==,!new)>(v: set<T>, r: Relation<T>, a: T): set<T> {
    set b | b in v && (a,b) in r && (b,a) in r
  }

  // No reflexive seed. A singleton enters only through a genuine loop.
  // Extensional sets coalesce the identical findings from different anchors.
  function Components<T(==,!new)>(v: set<T>, e: Relation<T>): set<set<T>> {
    var r := Closure(v,e);
    set a | a in v && (a,a) in r :: Mutual(v,r,a)
  }

  lemma SameComponent<T(!new)>(v: set<T>, e: Relation<T>, a: T, b: T)
    requires a in v && b in Mutual(v,Closure(v,e),a)
    ensures Mutual(v,Closure(v,e),a) == Mutual(v,Closure(v,e),b)
    ensures (b,b) in Closure(v,e)
  {
    var r := Closure(v,e);
    assert (b,b) in Square(v,r);
    forall x | x in v
      ensures x in Mutual(v,r,a) <==> x in Mutual(v,r,b)
    {
      if x in Mutual(v,r,a) {
        assert (b,x) in Square(v,r) && (x,b) in Square(v,r);
      }
      if x in Mutual(v,r,b) {
        assert (a,x) in Square(v,r) && (x,a) in Square(v,r);
      }
    }
  }

  // Soundness and maximality stated over original edges, independently
  // of the closure computation. Every member can witness a nonempty loop.
  lemma ReportHasWitness<T(!new)>(v: set<T>, e: Relation<T>, c: set<T>)
    requires e <= Universe(v) && c in Components(v,e)
    ensures c != {} && c <= v
    ensures forall a :: a in c ==> Reaches(v,e,a,a)
    ensures forall a,b :: a in c && b in v ==>
      (b in c <==> Reaches(v,e,a,b) && Reaches(v,e,b,a))
  {
    var r := Closure(v,e);
    var k :| k in v && (k,k) in r && c == Mutual(v,r,k);
    assert k in c;
    forall a | a in c
      ensures Reaches(v,e,a,a)
      ensures forall b :: b in v ==> (b in c <==> Reaches(v,e,a,b) && Reaches(v,e,b,a))
    {
      SameComponent(v,e,k,a);
      ClosureExact(v,e,a,a);
      forall b | b in v
        ensures b in c <==> Reaches(v,e,a,b) && Reaches(v,e,b,a)
      {
        ClosureExact(v,e,a,b);
        ClosureExact(v,e,b,a);
      }
    }
  }

  // Completeness and uniqueness even if a vertex lies on many walks.
  lemma EveryCycleReportedOnce<T(!new)>(v: set<T>, e: Relation<T>, a: T)
    requires e <= Universe(v) && a in v && Reaches(v,e,a,a)
    ensures exists c :: (c in Components(v,e) && a in c &&
      (forall other :: other in Components(v,e) && a in other ==> other == c))
  {
    ClosureExact(v,e,a,a);
    var r := Closure(v,e);
    var c := Mutual(v,r,a);
    assert c in Components(v,e) && a in c;
    forall other | other in Components(v,e) && a in other
      ensures other == c
    {
      var k :| k in v && (k,k) in r && other == Mutual(v,r,k);
      SameComponent(v,e,k,a);
    }
  }

  // Effective acyclic declarations only. Empty group represents true.
  // Relationship and group names inhabit separate namespaces.
  datatype Declaration = Declaration(owner: string, incoming: bool, rel: string, group: string)

  function Names(ds: set<Declaration>): set<string> {
    set d | d in ds && d.rel != "" :: d.rel
  }

  // Identity here includes ungrouped relationships. Shared named groups
  // give symmetric edges, so their components include transitive overlaps.
  function GroupEdges(ds: set<Declaration>): Relation<string>
    ensures GroupEdges(ds) <= Universe(Names(ds))
  {
    set x,y | x in Names(ds) && y in Names(ds) &&
      (x == y || exists d,f :: (d in ds && f in ds && d.rel == x && f.rel == y &&
        d.group != "" && d.group == f.group)) :: (x,y)
  }

  function Orders(ds: set<Declaration>): set<set<string>> {
    Components(Names(ds),GroupEdges(ds))
  }

  predicate Covered(ds: set<Declaration>, src: string, dst: string, rel: string) {
    exists d :: d in ds && d.rel == rel && d.owner == (if d.incoming then dst else src)
  }

  // Instantiate Core.lean's LinkOrder after resolving the written target.
  // A declaration on either endpoint admits the original direction.
  function Project(root: Path, nodes: map<Path,string>, links: set<Link>,
                   ds: set<Declaration>, order: set<string>): Relation<Path>
    ensures Project(root,nodes,links,ds,order) <= Universe(nodes.Keys)
  {
    set l | l in links && l.source in nodes && l.rel in order &&
      (var r := Resolve(root,nodes.Keys,l.source,l.target);
       r.Local? && r.path in nodes && Covered(ds,nodes[l.source],nodes[r.path],l.rel))
      :: (l.source,Resolve(root,nodes.Keys,l.source,l.target).path)
  }

  type Report = (set<string>,set<Path>)

  function Reports(root: Path, nodes: map<Path,string>, links: set<Link>,
                   ds: set<Declaration>): set<Report> {
    set order,c | order in Orders(ds) &&
      c in Components(nodes.Keys,Project(root,nodes,links,ds,order)) :: (order,c)
  }

  lemma ProjectedReports(root: Path, nodes: map<Path,string>, links: set<Link>,
                         ds: set<Declaration>, order: set<string>, c: set<Path>)
    requires (order,c) in Reports(root,nodes,links,ds)
    ensures order in Orders(ds) && c != {} && c <= nodes.Keys
    ensures forall a :: a in c ==> Reaches(nodes.Keys,Project(root,nodes,links,ds,order),a,a)
    ensures forall a,b :: a in c && b in nodes ==>
      (var e := Project(root,nodes,links,ds,order);
       b in c <==> Reaches(nodes.Keys,e,a,b) && Reaches(nodes.Keys,e,b,a))
  {
    ReportHasWitness(nodes.Keys,Project(root,nodes,links,ds,order),c);
  }

  lemma ProjectedCycleReportedOnce(root: Path, nodes: map<Path,string>, links: set<Link>,
                                   ds: set<Declaration>, order: set<string>, a: Path)
    requires order in Orders(ds) && a in nodes
    requires Reaches(nodes.Keys,Project(root,nodes,links,ds,order),a,a)
    ensures exists c :: ((order,c) in Reports(root,nodes,links,ds) && a in c &&
      (forall other :: (order,other) in Reports(root,nodes,links,ds) && a in other ==> other == c))
  {
    var e := Project(root,nodes,links,ds,order);
    EveryCycleReportedOnce(nodes.Keys,e,a);
    var c :| c in Components(nodes.Keys,e) && a in c &&
      (forall other :: other in Components(nodes.Keys,e) && a in other ==> other == c);
    assert (order,c) in Reports(root,nodes,links,ds);
  }

  // Grouping is itself exact: each declared relationship occurs in one
  // order, with precisely the names connected by shared group declarations.
  lemma OrderOf(ds: set<Declaration>, name: string)
    requires name in Names(ds)
    ensures exists order :: (order in Orders(ds) && name in order &&
      (forall other :: other in Orders(ds) && name in other ==> order == other) &&
      (forall rel :: rel in Names(ds) ==>
        (rel in order <==> (Reaches(Names(ds),GroupEdges(ds),name,rel) &&
                          Reaches(Names(ds),GroupEdges(ds),rel,name)))))
  {
    var v,e := Names(ds),GroupEdges(ds);
    assert (name,name) in e;
    ClosureExact(v,e,name,name);
    EveryCycleReportedOnce(v,e,name);
    var order :| order in Components(v,e) && name in order &&
      (forall other :: other in Components(v,e) && name in other ==> other == order);
    ReportHasWitness(v,e,order);
  }

  lemma ProjectedStep(root: Path, nodes: map<Path,string>, links: set<Link>,
                      ds: set<Declaration>, order: set<string>, src: Path, dst: Path)
    ensures (src,dst) in Project(root,nodes,links,ds,order) <==>
      (src in nodes && dst in nodes &&
       exists l :: (l in links && l.source == src && l.rel in order &&
         Resolve(root,nodes.Keys,src,l.target) == Local(dst) &&
         (exists d :: d in ds && d.rel == l.rel &&
           ((d.incoming && d.owner == nodes[dst]) || (!d.incoming && d.owner == nodes[src])))))
  {}
}
