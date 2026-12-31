include "links.dfy"

// RFC-0014 instance targets. The caller supplies the walked node set.
// Only resolved local links and external references are in this contract.
module Migration {
  import opened YidamLinks

  predicate Allowed(root: Path, nodes: set<Path>, oldId: Path, dest: Path) {
    oldId in nodes && dest !in nodes && root < dest && Canonical(dest)
  }

  function Move(p: Path, oldId: Path, dest: Path): Path {
    if p == oldId then dest else p
  }

  function After(nodes: set<Path>, oldId: Path, dest: Path): set<Path> {
    nodes - {oldId} + {dest}
  }

  lemma CollisionFree(root: Path, nodes: set<Path>, oldId: Path, dest: Path, a: Path, b: Path)
    requires Allowed(root,nodes,oldId,dest)
    requires a in nodes && b in nodes
    ensures (Move(a,oldId,dest) == Move(b,oldId,dest)) == (a == b)
    ensures Move(a,oldId,dest) in After(nodes,oldId,dest)
    ensures forall p :: p in After(nodes,oldId,dest) ==>
      exists q :: q in nodes && Move(q,oldId,dest) == p
  {
    forall p | p in After(nodes,oldId,dest)
      ensures exists q :: q in nodes && Move(q,oldId,dest) == p
    {
      var q := if p == dest then oldId else p;
      assert q in nodes && Move(q,oldId,dest) == p;
    }
  }

  // relative_target climbs to the corpus root, then spells the whole id.
  function Spell(parts: Path): string
    requires parts != []
    decreases |parts|
  {
    if |parts| == 1 then parts[0] else parts[0] + "/" + Spell(parts[1..])
  }

  lemma ReadWord(s: string, prefix: string, tail: string)
    requires forall c :: c in s ==> !Separator(c)
    ensures Split(s + tail,prefix) == Split(tail,prefix + s)
    decreases |s|
  {
    if s != "" {
      assert s[0] in s;
      assert (s + tail)[0] == s[0];
      assert !Separator(s[0]);
      assert (s + tail)[1..] == s[1..] + tail;
      assert Split(s + tail,prefix) == Split(s[1..] + tail,prefix + [s[0]]);
      ReadWord(s[1..],prefix + [s[0]],tail);
      assert prefix + [s[0]] + s[1..] == prefix + s;
    } else {
      assert s + tail == tail;
      assert prefix + s == prefix;
    }
  }

  lemma ReadSpelling(parts: Path)
    requires Canonical(parts) && parts != []
    ensures Split(Spell(parts)) == parts
  {
    assert parts[0] in parts;
    assert Ordinary(parts[0]);
    if |parts| == 1 {
      assert parts[0] + "" == parts[0];
      assert "" + parts[0] == parts[0];
      ReadWord(parts[0],"","");
      assert Split("",parts[0]) == [parts[0]];
      assert parts == [parts[0]];
    } else {
      ReadSpelling(parts[1..]);
      var tail := "/" + Spell(parts[1..]);
      ReadWord(parts[0],"",tail);
      assert Spell(parts) == parts[0] + tail;
      assert "" + parts[0] == parts[0];
      assert tail[1..] == Spell(parts[1..]);
      assert Split(tail,parts[0]) == [parts[0]] + parts[1..];
      assert parts == [parts[0]] + parts[1..];
    }
  }

  function Relative(root: Path, src: Path, dst: Path): string
    requires root < src && root < dst
    decreases |src|
  {
    if |src| == |root| + 1 then "." + "/" + Spell(dst[|root|..])
    else if |src| == |root| + 2 then ".." + "/" + Spell(dst[|root|..])
    else ".." + "/" + Relative(root,src[..|src|-1],dst)
  }

  lemma AppendOne(a: Path, c: string)
    ensures Normalize(a + [c]) ==
      (if c == ".." && Normalize(a) != [] then Normalize(a)[..|Normalize(a)|-1]
       else if Ordinary(c) then Normalize(a) + [c] else Normalize(a))
  {
    assert (a + [c])[..|a|] == a;
    assert (a + [c])[|a|] == c;
  }

  lemma SamePrefix(a: Path, b: Path, rest: Path)
    requires Normalize(a) == Normalize(b)
    ensures Normalize(a + rest) == Normalize(b + rest)
    decreases |rest|
  {
    if rest != [] {
      var n := |rest|-1;
      SamePrefix(a,b,rest[..n]);
      assert rest == rest[..n] + [rest[n]];
      AppendOne(a + rest[..n],rest[n]);
      AppendOne(b + rest[..n],rest[n]);
      assert a + rest == (a + rest[..n]) + [rest[n]];
      assert b + rest == (b + rest[..n]) + [rest[n]];
    } else {
      assert a + rest == a && b + rest == b;
    }
  }

  lemma Dot(s: string, tail: string)
    requires s == "." || s == ".."
    ensures Split(s + "/" + tail) == [s] + Split(tail)
  {
    assert forall c :: c in s ==> !Separator(c);
    assert "" + s == s;
    ReadWord(s,"","/" + tail);
    assert ("/" + tail)[1..] == tail;
    assert Split("/" + tail,s) == [s] + Split(tail);
    assert s + "/" + tail == s + ("/" + tail);
  }

  lemma RelativeResolves(root: Path, nodes: set<Path>, src: Path, dst: Path)
    requires root < src && root < dst && Canonical(src) && Canonical(dst) && dst in nodes
    ensures Resolve(root,nodes,src,Relative(root,src,dst)) == Local(dst)
    ensures Normalize(src[..|src|-1] + Split(Relative(root,src,dst))) == dst
    decreases |src|
  {
    var dir := src[..|src|-1];
    var id := dst[|root|..];
    var raw := Relative(root,src,dst);
    CanonicalFixed(dst);
    CanonicalFixed(dir);
    assert root + id == dst;
    if |dir| == |root| {
      ReadSpelling(id);
      Dot(".",Spell(id));
      assert Split(raw) == ["."] + id;
      assert dir == root;
      assert (dir + ["."])[..|dir|] == dir;
      assert Normalize(dir + ["."]) == Normalize(root);
      SamePrefix(dir + ["."],root,id);
      assert dir + Split(raw) == (dir + ["."]) + id;
    } else {
      var parent := dir[..|dir|-1];
      CanonicalFixed(parent);
      assert Normalize(dir + [".."]) == Normalize(parent);
      var tail := if |dir| == |root| + 1 then Spell(id) else Relative(root,dir,dst);
      assert raw == ".." + "/" + tail;
      Dot("..",tail);
      assert Split(raw) == [".."] + Split(tail);
      SamePrefix(dir + [".."],parent,Split(tail));
      assert dir + Split(raw) == (dir + [".."]) + Split(tail);
      if |dir| == |root| + 1 {
        ReadSpelling(id);
        assert parent == root;
      } else {
        RelativeResolves(root,nodes,dir,dst);
      }
    }
    assert Normalize(dir + Split(raw)) == dst;
    assert raw[0] == '.';
    assert !("https://" <= raw) && !("http://" <= raw);
  }

  predicate Ready(root: Path, nodes: set<Path>, oldId: Path, dest: Path, l: Link) {
    Allowed(root,nodes,oldId,dest) && l.source in nodes &&
    root < l.source && Canonical(l.source) &&
    (var r := Resolve(root,nodes,l.source,l.target); r.Local? || r.External?)
  }

  function Transport(r: Resolution, oldId: Path, dest: Path): Resolution {
    if r.Local? then Local(Move(r.path,oldId,dest)) else r
  }

  function Rewrite(root: Path, nodes: set<Path>, oldId: Path, dest: Path, l: Link): Link
    requires Ready(root,nodes,oldId,dest,l)
  {
    var src := Move(l.source,oldId,dest);
    var next := After(nodes,oldId,dest);
    var r := Resolve(root,nodes,l.source,l.target);
    var want := Transport(r,oldId,dest);
    if r.External? || Resolve(root,next,src,l.target) == want then Link(src,l.target,l.rel)
    else
      LocalStaysInScope(root,nodes,l.source,l.target);
      Link(src,Relative(root,src,want.path),l.rel)
  }

  lemma Unaffected(root: Path, nodes: set<Path>, oldId: Path, dest: Path, l: Link)
    requires Ready(root,nodes,oldId,dest,l)
    requires l.source != oldId && Resolve(root,nodes,l.source,l.target) != Local(oldId)
    ensures Rewrite(root,nodes,oldId,dest,l) == l
  {
    var r := Resolve(root,nodes,l.source,l.target);
    if r.Local? {
      LocalStaysInScope(root,nodes,l.source,l.target);
      assert r.path in After(nodes,oldId,dest);
      assert Resolve(root,After(nodes,oldId,dest),l.source,l.target) == r;
    }
  }

  lemma ResolvedCorrespondence(root: Path, nodes: set<Path>, oldId: Path, dest: Path, l: Link)
    requires Ready(root,nodes,oldId,dest,l)
    ensures var written := Rewrite(root,nodes,oldId,dest,l);
      written.source == Move(l.source,oldId,dest) && written.rel == l.rel &&
      Resolve(root,After(nodes,oldId,dest),written.source,written.target) ==
        Transport(Resolve(root,nodes,l.source,l.target),oldId,dest)
  {
    var src := Move(l.source,oldId,dest);
    var next := After(nodes,oldId,dest);
    var r := Resolve(root,nodes,l.source,l.target);
    var want := Transport(r,oldId,dest);
    if r.Local? {
      LocalStaysInScope(root,nodes,l.source,l.target);
      if Resolve(root,next,src,l.target) != want {
        RelativeResolves(root,next,src,want.path);
      }
    }
  }

  // Image equality also rules out new links with no preimage.
  function RewriteAll(root: Path, nodes: set<Path>, oldId: Path, dest: Path, links: set<Link>): set<Link>
    requires forall l :: l in links ==> Ready(root,nodes,oldId,dest,l)
  {
    set l | l in links :: Rewrite(root,nodes,oldId,dest,l)
  }

  lemma ExactImage(root: Path, nodes: set<Path>, oldId: Path, dest: Path, links: set<Link>)
    requires Allowed(root,nodes,oldId,dest)
    requires forall l :: l in links ==> Ready(root,nodes,oldId,dest,l)
    ensures var moved := RewriteAll(root,nodes,oldId,dest,links);
      (set m | m in moved :: (m.source,m.rel,Resolve(root,After(nodes,oldId,dest),m.source,m.target))) ==
      (set l | l in links :: (Move(l.source,oldId,dest),l.rel,
        Transport(Resolve(root,nodes,l.source,l.target),oldId,dest)))
  {
    forall l | l in links {
      ResolvedCorrespondence(root,nodes,oldId,dest,l);
    }
  }
}
