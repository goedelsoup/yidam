/**
 * GENERATED from yidam/sdks/parity/fixtures/reports/report.schema.json. Do not edit.
 *
 * Regenerate with `npm run gen:reports` in yidam/editors/vscode AND yidam/editors/web; the
 * two copies are byte-identical, and each package's tests regenerate its copy and fail when
 * it differs from what is committed (#1645).
 */
/**
 * Stable identifier. A consumer keys on this; the prose is free to change. In `lint` it is also half of a violation's identity in the baseline.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "check_id".
 */
export type CheckId = string;
/**
 * Whether an act is a command to run or a judgement to make (#1442). `tool`: running `argv` from the report's `root` IS the act. `person`: a judgement, named in the prose — a command that only LISTS what to do is not a tool act, which is why a gate's findings are `person`. An agent may draft what a person act asks for; it lands only by a person. A consumer MUST read a missing `kind` as `person`, never as `tool`: a producer older than this field emits none, and the safe reading of silence is the one that stops a loop.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "act_kind".
 */
export type ActKind = "tool" | "person";
/**
 * How `classify_commit` files a commit, declared once. Total by construction: operational verbs are the explicitly marked case and every other verb is epistemic, which the Dafny spec proves — so this enum is closed and a third member would be a change to that proof, not to a report.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "commit_kind".
 */
export type CommitKind = "epistemic" | "operational";
/**
 * A verdict of a norm evaluated under a binding, which the host's `[[precedence]]` may mark. `intersect check` prints it under `intersections[]`.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_norm_verdict".
 */
export type IntersectNormVerdict = IntersectVerdict & {
  /**
   * Only under a binding with `[[precedence]]`: the verdicts on this node the host follows over this one. This row still stands; precedence changes no verdict. Absent when nothing preempts it.
   */
  preempted_by?: IntersectPreemption[];
};
/**
 * A quantity of a norm evaluated under a binding, which the host's `[[precedence]]` may mark. `intersect check` prints it under `intersections[]`.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_norm_quantity".
 */
export type IntersectNormQuantity = IntersectQuantity & {
  /**
   * Only under a binding with `[[precedence]]`: the norms whose quantities on this node the host follows over this one (RFC-0087 §5). Matched by node, not by name, and only against another quantity: a verdict preempts no quantity. This row still stands; precedence changes no value. Absent when nothing preempts it.
   */
  preempted_by?: IntersectPreemption[];
};
/**
 * A failure under a binding, which names the layer it is in.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_failure".
 */
export type IntersectFailure = IntersectNormFailure & {
  /**
   * The layer's name.
   */
  layer?: string;
};
/**
 * `intersect diff` only. A failure as `intersect run` reports it, at one of the two commits. The norm's transitions are withheld, and so is its `empty-norm` or `unaligned-norm` gap.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_diff_failure".
 */
export type IntersectDiffFailure = IntersectFailure & {
  /**
   * The commit the failure happened at.
   */
  state: "base" | "head";
  /**
   * The `missing-property` gaps this norm found at the other commit, which are not known to be open or closed at this one because the norm failed. Each is as it was at the other commit, and is in none of `gaps`. Absent where there are none. Where a norm has two failures at one commit, the first lists them.
   */
  withheld?: IntersectDiffWithheldGap[];
};
/**
 * A failure of a role's own check. It has no layer, since a role is checked against no subject.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_role_failure".
 */
export type IntersectRoleFailure = IntersectNormFailure & {
  /**
   * The fixture the role's check was reading when the norm's judge or measure failed. Absent otherwise.
   */
  fixture?: string;
};
/**
 * The flat arm of a goal. It is judged as the anchored arm is, and may have no verdict to give.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "bench_flat_arm".
 */
export type BenchFlatArm = BenchArm & {
  /**
   * The code the arm's engine gave for an empty answer. Absent when it gave none.
   */
  absence?: string;
  /**
   * How the arm did on a goal whose answer is that the corpus has nothing. Absent on every other goal, and from an arm that did not run.
   */
  negative?: "pass" | "fail" | "not-applicable";
  /**
   * Why the verdict is `not-applicable`. Absent otherwise.
   */
  negative_reason?: string;
};
/**
 * The anchored arm of a goal, which can report an absence. Where it ran, it has a verdict on every negative goal.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "bench_anchored_arm".
 */
export type BenchAnchoredArm = BenchArm & {
  /**
   * The code the arm's engine gave for an empty answer. Absent when it gave none.
   */
  absence?: string;
  /**
   * How the arm did on a goal whose answer is that the corpus has nothing. Absent on every other goal, and from an arm that did not run.
   */
  negative?: "pass" | "fail";
};
/**
 * A peer of a gather that ran, with the pin and the query of one that was asked.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "gather_peer".
 */
export type GatherPeer = GatherPeerOutcome & {
  /**
   * The commit every citation into this peer carries.
   */
  pin?: string;
  /**
   * The query as the peer was asked it, in the peer's names.
   */
  asked?: string;
};
/**
 * `answered`: asked, and at least one answer was cited. `empty`: asked, and nothing matched or could be quoted. The rest were not asked. `unaligned`: the maps do not reach what the query needs, or the peer's schema rejected it. `refused`: it has no pin the citation could carry, or is not what the lock pins. `missing`: named and not installed. `undeclared`: installed and not named.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "gather_outcome".
 */
export type GatherOutcome =
  "answered" | "empty" | "unaligned" | "refused" | "missing" | "undeclared";
/**
 * The lint severity vocabulary, declared once. It had three literal copies — the check's declared level, a violation's effective level, and `vocabulary --subject`'s — and each site keeps its own `description` beside the `$ref` because the three mean different things about the same three words. What is shared is the vocabulary, and a fourth value added to one copy and not the others is the drift this closes.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "severity".
 */
export type Severity = "error" | "warn" | "info";
/**
 * Why the norm said nothing of the node at one side (RFC-0085 §6). `absent`: the node is not bound at that commit. `not-selected`: it is bound there and the norm did not apply to it. `not-evaluated`: the norm did not run there: it was unaligned, did not exist, or names no rule of this kind there.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_diff_reason".
 */
export type IntersectDiffReason = "absent" | "not-selected" | "not-evaluated";
/**
 * Why one side of a quantity has no value (RFC-0085 §6): as `intersect_diff_reason`, or `no-value`, where the norm applied to the node there and its `measures` script gave the quantity no value.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_diff_quantity_reason".
 */
export type IntersectDiffQuantityReason = "absent" | "not-selected" | "not-evaluated" | "no-value";

/**
 * The machine-readable report contract (RFC-0016 Phase 0). Every `yidam <command> --format json` emits this envelope with the command's own fields flattened alongside. Consumers MUST ignore unknown fields: adding one is not a breaking change, and `format_version` is bumped only when a consumer that understood the previous version would mis-read this one. Every `enum` here may gain a value in a minor release: a consumer treats a value it does not know as unknown.
 */
export interface YidamReportEnvelope {
  /**
   * Contract major version. A consumer reading an unknown value MUST degrade loudly — disable verdict features and say why — and MUST NOT attempt to parse the rest.
   */
  format_version: "1";
  /**
   * Which yidam produced this. The handshake: a consumer is versioned independently of the binary a repository pins in .yidam.toml, so it must be able to detect skew.
   */
  yidam: {
    /**
     * Crate version.
     */
    version: string;
    /**
     * Short commit of the build, or the literal `unknown` when built without git. Never omitted, so 'not recorded' is distinguishable from 'absent'.
     */
    commit: string;
    /**
     * Cargo features compiled in. `reports` is the light default; others gate whole subcommands, so a consumer can tell 'this binary cannot do that' from 'that failed'.
     */
    features: string[];
  };
  /**
   * Absolute path of the repository the report was computed over.
   */
  root: string;
  /**
   * `lint` only. The verdict — a consumer MUST NOT recompute it.
   */
  gate?: {
    /**
     * Whether the run agrees with the committed baseline. Reflects the gate, not the process exit code: --warn-only exits 0 on a failing gate by design. Always false when `baseline_unreadable` is present: nothing was compared against the committed baseline, so the run cannot claim to agree with it.
     */
    passed: boolean;
    /**
     * Error-severity violations absent from the baseline. These fail CI.
     */
    new_violations: number;
    /**
     * Error-severity violations the baseline already records. Inherited debt; these do not fail CI.
     */
    baselined_violations: number;
    /**
     * Baseline entries with no corresponding violation. These fail CI too — a baseline permitted to be wrong drifts.
     */
    stale_baseline_entries: {
      check: string;
      node: string;
    }[];
    /**
     * Entries that have outlived the expiry the baseline declares, and so no longer forgive the violation they list. These fail CI. Separate from `new_violations` although both fail: an introduced violation is something this change did, an expired one is something the repository agreed to deal with and has not — and a consumer telling somebody they introduced a finding that has sat in their baseline for two hundred commits would be wrong.
     */
    expired_baseline_entries: {
      check: string;
      node: string;
      /**
       * Corpus-touching commits it has stood for.
       */
      commits: number;
    }[];
    /**
     * `lint`: this corpus's `[lint] escalate_after`, the corpus-touching commits a dated finding may hold before it escalates to an error. Absent when `.yidam/config.toml` sets none, which is the state where nothing escalates. Each finding's own `severity` still says whether it escalated; this names the number that decided it (RFC-0028 Erratum 9, #1584).
     */
    escalate_after?: number;
    /**
     * Whether the decision record the baseline names in `expire_record` argues its `expire_after` (RFC-0066 §5.2). Absent when the baseline declares neither. `disagrees` and `not_held` fail the gate; `unargued` is a warning for one minor release.
     */
    expiry_record?: {
      state: "argued" | "unargued" | "disagrees" | "not_held";
      /**
       * The record id the baseline names. Absent when `unargued`.
       */
      record?: string;
      /**
       * The `expire_after` the baseline declares.
       */
      expire_after?: number;
      /**
       * The `expire_after` the record states, when it states one.
       */
      record_states?: number;
    };
    /**
     * `lint --warn` only. The committed baseline could not be read, and every count in this gate is against an empty baseline instead (#1651). `--warn` exits 0 and reports, so it reports over what it could read and says what it could not; every route that gates fails on such a baseline instead. Absent when the baseline was read, or does not exist.
     */
    baseline_unreadable?: {
      /**
       * The baseline's path, relative to `root`.
       */
      path: string;
      /**
       * Why it could not be read: the YAML parser's message, or the filesystem's.
       */
      reason: string;
    };
  };
  /**
   * `lint` AND `doctor`, and the two emit different item shapes under this one key — which went unstated until #645's recursive gate read it. Each shape is a branch of the `oneOf` below, carrying its own full `required` list, and the two are told apart by exactly that: a `lint` check has no `question` and a `doctor` check has no `title`, so every check validates against one branch and never both. It was declared as one open shape requiring `id` alone between #645 and #658, because the undeclared-field walk in `report_goldens.rs` could not follow a composition keyword — so nothing required a lint check to carry `severity` or a doctor check to carry `verdict`, and `doctor` has no golden to notice. Consumers key on `id` and read the fields their command emits. In both, every check that ran is present including those that found nothing — a check that vanishes when it passes cannot be told from one that never ran.
   */
  checks?: (ALintCheck | ADoctorCheck)[];
  /**
   * `graph-check`, `regen --check`, `index-verify`, `doctor`, `source check` and `intersect check`. The gate verdict. A consumer MUST NOT recompute it. On `due` it is true unless `--strict` was passed and a clock is due — being owed is not a failure, and this field is here so a consumer does not infer one. On `cycle` it is true unless `--strict` was passed and something is owed OR blocking.
   */
  passed?: boolean;
  /**
   * `doctor` and `policy test`. For `policy test`, test rules that did not hold against a rule nobody overrode — `changed_by_override` holds the ones a corpus changed deliberately. For `doctor`, checks that are wrong now. The only ones that affect the exit code without `--strict`.
   */
  failed?: number;
  /**
   * `doctor` only. Checks that are actionable and a normal state to be in — a light build with no vector index, a pin from last season. They gate only under `--strict`, because a doctor that goes red on the normal state of a normal install is one people learn to pass `|| true`.
   */
  warned?: number;
  /**
   * `propose`: the `propose/<head>` ref the proposals are written to. Reported whether or not the run wrote — on `--dry-run` it is where they would have gone. `phase start`, `phase run` and `phase settle`: the phase's own branch, `phase/<slug>`.
   */
  branch?: string;
  /**
   * `propose`: the commit the proposals were drafted against and built on. `intersect diff`: the commit `head` resolved to.
   */
  head?: string;
  /**
   * `propose` only. Each drafted commit, in the order it is committed. Three verbs only — `open`, `withdraw`, `close` — because nothing merges itself and nothing synthesizes; see RFC-0020.
   */
  proposals?: {
    /**
     * The epistemic verb the commit subject carries. `revise` is a change to a class declaration and never to a node (RFC-0096).
     */
    verb: "open" | "withdraw" | "close" | "revise";
    /**
     * The commit subject, in the closed vocabulary `lint --commits` checks.
     */
    subject: string;
    /**
     * The lint check whose finding this proposal answers, or, on a `revise`, the `fit` row it was drafted from: `fit/undeclared`, `fit/prose_sets` or `fit/edge_policy`. On a question raised from usage, `usage/<code>/<name>`: the gap the calls hit (#1909).
     */
    check: string;
    /**
     * Repo-relative path of the node or catalog entry the proposal is about.
     */
    node: string;
    /**
     * The finding's own words, which the commit body quotes. Carried so a consumer can check the carriage rule for itself rather than trusting that it held.
     */
    detail: string;
    /**
     * Repo-relative paths the proposed commit changes.
     */
    paths: string[];
  }[];
  /**
   * Three commands, two shapes. An array in `propose`: findings this run could not draft a proposal for, with the reason, reported rather than swallowed, because a finding silently not proposed about is the exact failure the command exists to remove. An array in `cohort`: the paths given that are not derived repositories. An integer in `run`: how many steps were not invoked because their committed result stands.
   */
  skipped?:
    | (
        | {
            check: string;
            node: string;
            /**
             * Why no proposal could be drafted — a `description:` that is not a block scalar, an entry with no closing frontmatter fence, or a message that would not carry its finding.
             */
            reason: string;
          }
        | CohortSkipped
      )[]
    | number;
  /**
   * Two commands, two shapes. `propose`: what reached the repository. Null on `--dry-run` and on a run with nothing to propose — the two states a consumer must not read as a write. `pack`: how many reachable nodes `text` holds a section for, in full or by label alone.
   */
  written?:
    | ({
        branch: string;
        /**
         * Short shas, oldest first — the order `git log --reverse` prints them in.
         */
        commits: string[];
      } | null)
    | number;
  /**
   * `propose` only. What the corpus licensed via `[propose] revise_class_after`, counted in nodes. Null means no class change is ever drafted there, which is every corpus that has not said otherwise (RFC-0096).
   */
  revise_class_after?: number | null;
  /**
   * `propose` only. What the corpus licensed via `[propose] open_gap_after`, counted in recorded calls. Null means no question is ever drafted from usage there, which is every corpus that has not said otherwise (#1909). The MCP `propose` tool does not answer with it.
   */
  open_gap_after?: number | null;
  /**
   * `propose list` only. The branch the proposals were read against. Null on a detached HEAD.
   */
  current?: string | null;
  /**
   * `propose list` only. Every `propose/*` branch, whoever wrote it, in branch order.
   */
  open?: {
    branch: string;
    /**
     * The commit the proposal was drafted from, read off the branch's name. Null where the name does not end in one.
     */
    base: string | null;
    /**
     * Whether the current branch still holds `base`. False means the history was rewritten under the proposal, or the proposal is for another branch. Null where there is no `base`.
     */
    base_is_ancestor: boolean | null;
    /**
     * Oldest first, which is the order they build on one another.
     */
    drafts: {
      /**
       * Short sha, which `propose accept` takes.
       */
      commit: string;
      /**
       * The commit subject up to its colon. Empty where it has none.
       */
      verb: string;
      /**
       * The rest of the commit subject.
       */
      subject: string;
      /**
       * The check its `Finding:` trailer names. Null on a commit that carries none.
       */
      check: string | null;
      /**
       * The node its `Finding:` trailer names. Null with `check`.
       */
      node: string | null;
      /**
       * Every path the commit changes.
       */
      paths: string[];
      /**
       * Whether the current branch already holds this change, under this sha or another.
       */
      taken: boolean;
      /**
       * The decision record that declined this finding on this node, by repo-relative path. A class change is not matched here, because its trailer does not say which declaration it adds.
       */
      declined: string | null;
    }[];
  }[];
  /**
   * Two commands, two shapes, told apart by their required fields. `propose`: drafts a decision record declined under `declines:`, so nothing was drafted for them. A decline stands until another record supersedes the one named here (RFC-0020, RFC-0096). `query --paths`: class paths that were found and could not be offered.
   */
  withheld?: (
    | {
        /**
         * The lint check whose finding the draft would have carried, or the `fit` row a class change would have been drafted from.
         */
        check: string;
        /**
         * Repo-relative path of the node the finding is on, or of the class file.
         */
        node: string;
        /**
         * What was declined, as the record spells it: `finding: <check>`, `edge: <relationship>`, `values: <property>` or `edge_policy: characteristic`.
         */
        declined: string;
        /**
         * Repo-relative path of the decision record.
         */
        record: string;
      }
    | QueryWithheld
  )[];
  /**
   * `propose` only. What the corpus licensed via `[propose] withdraw_uncited_after`. Null means no withdrawal may ever be drafted there, which is every corpus that has not said otherwise.
   */
  withdraw_uncited_after?: number | null;
  /**
   * `due` only. The ten clocks, each with the interval this corpus declared for it. A clock in state `undeclared` still reports what it measured: nobody has set it, which is not the same as its reading zero. Nor is it the same as `declined`, which is a corpus that decided against what the clock measures and recorded why — the two read identically until `record` is read.
   */
  clocks?: {
    /**
     * Stable identifier: `index`, `catalog`, `questions`, `phases`, `superseded`, `asks`, `coverage`, `template`, `dates` or `ontology`.
     */
    id: string;
    /**
     * What the clock measures, in the form a person would ask it.
     */
    question: string;
    /**
     * `due` is not a defect. A corpus with three expired sources is owed, not unhealthy — `doctor` is the report that answers whether anything is wrong. `undeclared` means this corpus set no interval, so the clock can never come due; `declined` means it set none deliberately, having decided against the thing the clock measures, and `record` names where it argued that; `unmeasurable` means it set one and there is nothing to measure against, which is a gap in bookkeeping rather than a stale subject; on `template` alone it may instead mean the origin could not be read, which is a fact about the network the run had. A consumer MUST NOT render `declined` as `undeclared`: the first is a decision and the second is its absence. `unbuildable` is the one state that is a fact about the BINARY rather than about the corpus: the act that would discharge the clock is compiled out of this build, so the clock has no subject here whatever the corpus declared. Only the `index` clock can reach it — `index-build` is behind a feature the released binary does not carry, and every other clock measures something a `reports` build can both read and discharge. It is NOT `due`, and the difference is whether the row can ever change: a clock nothing available to the reader can discharge reads red on every run forever, which is the state two derived repositories met before this one existed (#1061) — one declined the clock to silence it and one wrote a comment into its config explaining the row. Its `remedy` is an install rather than a corpus act, and a consumer MUST NOT count it as owed. A light build holding an index pulled from elsewhere is NOT in this state: reading a `meta.json` needs no feature, so the staleness verdict there is the real one.
     */
    state: "due" | "ok" | "undeclared" | "declined" | "unmeasurable" | "unbuildable";
    /**
     * The declaration that sets this clock's interval, as a reader would write it. Null when this corpus has not set one. The catalog clock reads `[catalog] ttl_days` and each entry's own `ttl_days:`; the coverage clock reads `[[due.coverage]]` and the dates clock `[[due.dates]]`; the rest read `[due]` keys.
     */
    interval?: string | null;
    /**
     * Subjects past the interval. Zero on every state but `due`.
     */
    overdue: number;
    /**
     * What was measured, whether or not an interval applies.
     */
    detail: string;
    /**
     * The command or act that discharges it — or, on an `undeclared` clock, the key that would set it. Null when there is nothing to do, which includes every `declined` clock: nothing discharges a decision not to want the thing.
     */
    remedy?: string | null;
    kind?: ActKind;
    /**
     * The command `remedy` names, as words to execute with the envelope's `root` as the working directory. Present exactly when `kind` is `tool`; a `person` remedy never carries one.
     */
    argv?: string[];
    /**
     * The decision record behind a `declined` clock, repo-relative under `.yidam/decisions/`. Null on every other state. The record is required for a decline to be honoured at all — a `[due.declined]` entry naming a record the repository does not hold leaves the clock in the state it was really in, so a decline cannot rot into a silenced row.
     */
    record?: string | null;
    /**
     * The owed subjects by name, one line each, on a clock whose subjects a person must visit, and only when `due`. On `catalog`, a pinned read whose file changed, as `<pin> — <path> changed in N commits since <rev>`; on `superseded` each line names a node, the entry it cites and how long ago that entry gained its latest version; on `asks`, an ask and the re-pin it stands against; on `coverage`, a member of a declared universe that no instance carries, and the entry that listed it; on `dates`, a node, the property and the date it carries there, and how far that date is from today; on `ontology`, the classes a review reads first, at most five. On every other clock each subject is listed, however many; a text rendering may show fewer. Absent otherwise, which a consumer MUST read as an empty list.
     */
    subjects?: string[];
    /**
     * The nodes resting on one that cites a changed source and not touched since that node was, on the `superseded` clock, only when `due`, and only where the corpus names a relationship in `[due] rests_on`. A row is a candidate for review: that a path reaches a node does not say the node is wrong. Each counts once in `overdue`, beside the lines of `subjects`. Nearest to the source first within an entry. Every row is listed, however many; a text rendering may show fewer. Absent otherwise, which a consumer MUST read as an empty list.
     */
    dependents?: {
      /**
       * Repo-relative path of the owed node: the last of `path`.
       */
      node: string;
      /**
       * The changed source, by its catalog entry's file stem, as the lines of `subjects` name it.
       */
      entry: string;
      /**
       * Days since the commit that recorded the source's new version.
       */
      changed_days: number;
      /**
       * Repo-relative paths from the node citing the source to this one, each resting on the one before it. At least two. The shortest, where several reach it.
       */
      path: string[];
    }[];
    /**
     * The source records past their TTL, each with the nodes citing it, on the `catalog` clock and only when `due`. One row per expired entry, so a clock owed only a changed pin carries none. Ordered most-cited first, then most overdue, then by path. Every row is listed, however many; a text rendering may show fewer, and prints a count where this carries the names. Absent otherwise, which a consumer MUST read as an empty list.
     */
    expired?: {
      /**
       * Repo-relative path of the catalog entry.
       */
      entry: string;
      /**
       * Days past the entry's TTL. Always positive: an entry inside its TTL has no row.
       */
      overdue_days: number;
      /**
       * Repo-relative paths of the corpus instances linking to the entry, sorted: `catalog-audit`'s `cited_by` for the same entry, from the same read. Always present, and empty when nothing cites the entry.
       */
      cited_by: string[];
    }[];
  }[];
  /**
   * `due` only. Clocks past their interval. A consumer MUST NOT render this as a fault count. `cycle` carries the same count, for the same reason and with the same prohibition.
   */
  due?: number;
  /**
   * `due` only. Clocks this corpus declared no interval for, which therefore can never come due. Declined clocks are NOT counted here — a corpus that decided against something has not left a clock unset.
   */
  undeclared?: number;
  /**
   * `due` and `doctor`. For `due`, clocks this corpus declined in writing under `[due.declined]`, each with a decision record behind it. For `doctor`, checks whose verdict is `declined` under `[doctor.declined]`. Not owed, and not a fault.
   */
  declined?: number;
  /**
   * `due` and `doctor`. Keys under `[due.declined]` naming no clock `due` reads, or under `[doctor.declined]` naming no offer `doctor` makes. Empty in a corpus whose declines all land. A key here is a declaration that reads as deliberate and has no effect, and `doctor --strict` fails on one.
   */
  unknown_declines?: string[];
  /**
   * `doctor` and `due`. Whether `--strict` was passed. It is the only thing that makes a due clock exit nonzero, and the only thing that makes a doctor warning do so. On `cycle` it is what makes being owed or blocked exit nonzero.
   */
  strict?: boolean;
  /**
   * `graph-check` only. Neither instances nor class definitions — a fresh repository, not a failure.
   */
  corpus_empty?: boolean;
  /**
   * `graph-check` only.
   */
  total_instances?: number;
  /**
   * `graph-check` only.
   */
  clean_instances?: number;
  /**
   * `graph-check` only.
   */
  classes_defined?: number;
  /**
   * `graph-check` only.
   */
  nodes_with_issues?: {
    node: string;
    issues: string[];
  }[];
  /**
   * `graph-check` only. Class files whose bytes did not parse, in the same shape as `nodes_with_issues`. Gates: a corpus whose schema cannot be read is not a graph anything has checked.
   */
  classes_with_issues?: {
    node: string;
    issues: string[];
  }[];
  /**
   * `graph-check` only. Reported, never gated.
   */
  classes_without_instances?: string[];
  /**
   * An array in `corpus-index` (index rows), `graph` (nodes with their resolved edges) and `diff` (changed nodes); an integer in `status` (how many there are). Two shapes under one name, which the field-presence check could not see until #650 gave this file a validating reader — the hazard this description named while nothing enforced it.
   */
  nodes?:
    | {
        /**
         * Corpus-relative path. A node's identity throughout, in every report that names one. `diff` writes the path from `.yidam/`, with `corpus/` in front, wherever the corpus sits in its git repository.
         */
        node: string;
        class?: string;
        label?: string;
        /**
         * `diff` only. What the range did to the node. A moved file is one node removed and one added.
         */
        status?: "added" | "removed" | "modified";
        /**
         * `diff` only. Claims added, removed or retagged, so a reworded claim counts twice. 0 for an added or removed node.
         */
        claims_changed?: number;
        /**
         * `graph` only.
         */
        description?: string;
        /**
         * `graph` only. Every edge this node declares, already resolved.
         */
        links?: {
          /**
           * Exactly as written, so a consumer can find it in the file.
           */
          target: string;
          relationship: string;
          /**
           * Corpus-relative path of the resolved target, or empty when it lands outside the corpus. Resolution is `normalize(dir.join(target))` — the rule `dangling-edge` and `orphan-in` apply.
           */
          resolved: string;
          /**
           * Whether that path is a file. This is the gate's own test, and a consumer MUST NOT recompute it: an editor that decided for itself would disagree with `lint` about which edges are broken.
           */
          exists: boolean;
        }[];
        /**
         * `graph` only. The other names the node goes by (RFC-0076): its `aliases:`, then the values of the properties its class names in `alias_properties:`, in that order. Only the entries `lint` keeps: one that cannot be read, or that repeats the label or an earlier alias, is a finding there and no name here. Emitted only when there is at least one, so a node without aliases is the row it was before the key existed.
         */
        aliases?: {
          /**
           * The other name, exactly as the entry wrote it.
           */
          name: string;
          /**
           * The entry's `kind:`, absent when it wrote none.
           */
          kind?: "former" | "abbreviation";
        }[];
        /**
         * `corpus-index` only. How many edges the node declares.
         */
        links_out?: number;
        /**
         * `corpus-index` only.
         */
        claims_verified?: number;
        /**
         * `corpus-index` only.
         */
        claims_inference?: number;
        /**
         * `corpus-index` only.
         */
        claims_open?: number;
        /**
         * `corpus-index` only. The same three over the node's **edges** — its links' `claim_tag` (#857). BESIDE the node counts and never folded into them: a node's claims are measured over its text, an edge is in no node's text and belongs to two nodes at once, so one merged figure would answer about a denominator nobody chose. A consumer wanting the corpus-wide total adds the two. NOT required: a CLI released before this field emits a measurement without it, and its output must still validate.
         */
        edge_claims_verified?: number;
        /**
         * `corpus-index` only. The same three over the node's **edges** — its links' `claim_tag` (#857). BESIDE the node counts and never folded into them: a node's claims are measured over its text, an edge is in no node's text and belongs to two nodes at once, so one merged figure would answer about a denominator nobody chose. A consumer wanting the corpus-wide total adds the two. NOT required: a CLI released before this field emits a measurement without it, and its output must still validate.
         */
        edge_claims_inference?: number;
        /**
         * `corpus-index` only. The same three over the node's **edges** — its links' `claim_tag` (#857). BESIDE the node counts and never folded into them: a node's claims are measured over its text, an edge is in no node's text and belongs to two nodes at once, so one merged figure would answer about a denominator nobody chose. A consumer wanting the corpus-wide total adds the two. NOT required: a CLI released before this field emits a measurement without it, and its output must still validate.
         */
        edge_claims_open?: number;
        /**
         * `corpus-index` only. Length of the node file.
         */
        lines?: number;
      }[]
    | number;
  /**
   * An array in `open-questions` (the nodes carrying one); an integer in `status` (how many there are). Two shapes under one name, the same hazard `nodes` above records — and the same one that went unseen while this contract was checked by field presence alone.
   */
  open_questions?:
    | {
        /**
         * Corpus-relative path.
         */
        node: string;
        /**
         * The node's label, which for a `?`-titled node is the question itself. For a `scope: edge` entry it is still the NODE's label, because the node is the file a reader opens; `relationship` and `target` say which of its edges asked.
         */
        label: string;
        /**
         * Which asked it (#857). An edge tagged `open` is an open question in its own right and is listed as one rather than promoting the node that authors it — a node may author a dozen edges, and an entry saying only that something under it is unsettled sends the reader looking. On EVERY entry, node and edge alike, so the two are told apart by reading a field rather than by noticing that `relationship` is absent. NOT required: a CLI released before this field emits node entries without it, and its output must still validate.
         */
        scope?: "node" | "edge";
        /**
         * `scope: edge` only. The relationship the open edge asserts.
         */
        relationship?: string;
        /**
         * `scope: edge` only. The edge's target, exactly as the node wrote it, so a consumer can find it in the file.
         */
        target?: string;
        /**
         * Present only when EVERY open claim on the entry is written `[open — unanswerable: <reason>]` (#1506, RFC-0061): the first of their reasons. The entry is still an open question and is still listed; what it is off is the questions clock in `due`. Absent rather than null on a plain entry. NOT required: a CLI released before this field emits entries without it, and its output must still validate.
         */
        unanswerable?: "not in the public record" | "out of scope" | "superseded";
        /**
         * Present whenever at least one open claim on the entry is marked unanswerable (#1506, RFC-0061): the reason of every marked claim, declared properties first and then prose, repeats kept. It is present on a fully terminal entry beside `unanswerable`, and on an owed one, where it is the only surface the marked claims appear on. Absent on a plain entry.
         */
        reasons?: ("not in the public record" | "out of scope" | "superseded")[];
      }[]
    | number;
  /**
   * `status` only. How many of `open_questions` are off the questions clock because every open claim on them is marked unanswerable (#1506). A SUBSET of `open_questions`, never added to it. NOT required: a CLI released before this field emits `status` without it, and its output must still validate.
   */
  unanswerable?: number;
  /**
   * `open-questions` only. The open records class files hold under `yidam.findings`, one entry per record (RFC-0020). BESIDE `open_questions` and never in it: that list is also the MCP tool's, whose arms are frozen, and the tool does not read class files. The `questions` clock in `due` counts and ages both lists; `open_questions` in `status` counts neither these nor edges. NOT required: a CLI released before this field emits `open-questions` without it, and its output must still validate.
   */
  class_questions?: {
    /**
     * Repo-relative path of the class file.
     */
    file: string;
    /**
     * The class's label, or its name when it has none.
     */
    label: string;
    /**
     * The record's id. It tells two records on one class file apart.
     */
    id: string;
    /**
     * What it was opened from: a `lint` check's id, or `usage/<code>/<name>` for a gap callers kept hitting.
     */
    check: string;
    /**
     * The record's own words.
     */
    question: string;
  }[];
  /**
   * `open-questions` only. The questions this repository put to the corpora it depends on, read from `.yidam/asks/<package>/` (#1467): only those with `status: open`, and only those whose header names a pin. BESIDE `open_questions` and never counted in it — whether an ask is settled is decided on the far side, and an undecided claim here is not the same thing. A consumer wanting to know whether one is due a re-read reads the `asks` clock in `due`, which compares `pin` with the dependency's current pin. NOT required: a CLI released before this field emits `open-questions` without it, and its output must still validate.
   */
  asks?: {
    /**
     * Repo-relative path of the ask file.
     */
    ask: string;
    /**
     * The dependency it is addressed to, as `.yidam/tonpa.toml` names it — the ask's directory.
     */
    package: string;
    /**
     * The far-side node the question is about, as the ask's header gives it. Absent for a question to the corpus as a whole.
     */
    node?: string;
    /**
     * The far side's commit the question was read against, as written; it may be abbreviated.
     */
    pin: string;
    /**
     * The ask's first `#` heading, or its file stem when it has none.
     */
    title: string;
  }[];
  /**
   * `catalog-audit` only. One row per catalog entry. Each carries THREE citation counts and they mean different things: `nodes` is corpus instances citing the entry, by a link, an edge `source:`, a quotation's `of:` or an evidenced list entry's `source` — the number every gate reads, and what `catalog-uncited` means by "no corpus node draws on this source"; `elsewhere` is other files under .yidam/corpus/ that link to it, which is class definitions and README prose; `citations` is their sum, retained with exactly the meaning it had before the two were separated. A consumer deciding whether a claim rests on a source MUST read `nodes`, never `citations`. Each row also names WHICH nodes cite it (`cited_by`), so a consumer navigating from a node to its sources never re-resolves the corpus's links to find out.
   */
  sources?: {
    /**
     * File name of the entry within .yidam/catalog/.
     */
    entry: string;
    /**
     * The entry's declared `type:`, or an em dash when it declares none.
     */
    type: string;
    description: string;
    /**
     * Absent in the entry means obtained; only an explicit `false` claims otherwise.
     */
    obtained: boolean;
    /**
     * `nodes` + `elsewhere`. Kept so a consumer written against the single-count contract still reads the number it always read.
     */
    citations: number;
    /**
     * Corpus instances linking to this entry. The gate-bearing count.
     */
    nodes: number;
    /**
     * Non-instance corpus files linking to this entry — class definitions and READMEs. Never added to `nodes`: a claim resting on a source and a page linking to one are different things.
     */
    elsewhere: number;
    /**
     * Repo-relative paths of the corpus instances linking to this entry, sorted. Exactly `nodes` of them — the count is this list's length, so the two cannot come to disagree. Instances only: a class definition or a README linking here is counted in `elsewhere` and not named, because it is not a node and has no row in a corpus view to sit under.
     */
    cited_by: string[];
    /**
     * Retained for compatibility (RFC-0053 §2.6). The entry's declared `used-by` list, verbatim and unresolved — which an entry no longer stores, so it is empty on every row once `yidam migrate used-by` has run. `cited_by` is the field to read. The next report contract bump removes it.
     */
    used_by: string[];
    /**
     * The entry's fetched artifacts, as its record declares them. Empty when the record declares no `artifacts:` key at all — NOT when it names no bytes, a different condition this file stated wrongly until #650, since `catalog.rs` reserves 'names bytes' for an artifact carrying a non-empty `sha256`. A catalog entry is a record about a source and does not have to have fetched one.
     *
     * Items: Every field is optional so that a malformed record parses and is REPORTED rather than making the whole entry unreadable: an entry that fails to load takes its citations, its TTL and its `used-by` down with it, which is a large penalty for one bad field.
     */
    artifacts?: {
      /**
       * The content address — 64 lowercase hex characters.
       */
      sha256?: string | null;
      /**
       * Size in bytes, as fetched.
       */
      bytes?: number | null;
      /**
       * So a reader knows what the artifact is without fetching it.
       */
      media_type?: string | null;
      /**
       * When these bytes were obtained. Distinct from the entry's own `retrieved:`, which is about the record — an entry can be revised without re-fetching anything.
       */
      retrieved?: string | null;
      /**
       * Where it came from: an index into this entry's `location` list, or a literal URL. An untagged enum over the two, so a consumer branches on the JSON type. Declared with a description and no `type` until #650, which under draft 2020-12 is the empty schema and asserts nothing — `yidam schema` has always been stricter about the same field.
       */
      from?: number | string | null;
      /**
       * Which of the resources at `from` these bytes are, when that origin serves more than one — the query an API base URL was asked, the file a download page listed (#1432). Null where the record names none, which reads as the location itself. A new digest is a new version only of a record with the same origin and resource.
       */
      resource?: string | null;
      /**
       * The `sha256` of the earlier record these bytes read the same as (#2838). Such a record supersedes nothing. Absent where the record names none, as every record written before the key existed does.
       */
      same_text_as?: string;
      /**
       * Which vault these bytes may be stored in. `none` means the local cache and nowhere else. Routing, and not permission — `redistributable` is the other question and overrides this one.
       */
      vault?: string | null;
      /**
       * Whether these bytes may leave this machine at all — the licensing bit, which overrides `vault` above. Declared with no `type` until #650, and it is the field where an unasserted contract costs the most.
       */
      redistributable?: boolean | null;
      /**
       * A text reading of these bytes, for an artifact that is not text — a PDF (#1172). Null where none was taken. A quotation of the artifact is compared with the reading, which is itself an artifact in the vault; lint never runs an extractor.
       */
      text?: {
        /**
         * Content address of the reading, 64 lowercase hex.
         */
        sha256?: string | null;
        /**
         * The extractor and version that took the reading, so a person can reproduce it. Never re-run to check one.
         */
        extractor?: string | null;
      } | null;
      /**
       * Derived readings of these bytes (RFC-0048 §6, #1318): `text` generalised. A PDF's text reading is one, a source pack's `extract` transform writes others. Null where none was recorded under this key; an entry written before #1318 records its reading under `text` instead.
       */
      readings?:
        | {
            /**
             * Content address of the reading, 64 lowercase hex.
             */
            sha256?: string | null;
            /**
             * What the reading is: `text/plain` for a text reading, which a quotation is compared with.
             */
            media_type?: string | null;
            /**
             * The file inside a zip this reading is, by its path there, when the location the zip was fetched from names it under `members:` (#1351). Absent for a reading of the whole artifact.
             */
            member?: string | null;
            /**
             * What took the reading: `<crate> <version>` for an extractor, `<pack>@<version>/<transform>@sha256:<hash>` for a source pack's transform, `unzip` for a member read out of a zip. Never re-run to check one.
             */
            by?: string | null;
          }[]
        | null;
    }[];
  }[];
  /**
   * `phases` only. One row per inquiry ref backed by a `ma/*`, `rigpa/*` or `phase/*` branch. Every ref is listed and each says what it is, rather than the table filtering to what it calls active.
   */
  phases?: {
    name: string;
    /**
     * A column rather than a filter: a table listing settled evolutions beside standing positions and calling the lot `active phases` is what this replaced. The enum is closed and is checked against `git::REF_STATES` both ways: a state the code can emit and this does not name is a report a validating consumer rejects, and one named here that the code cannot emit is a branch nobody can take. The only copy, since #660 — an envelope-level `state` stood beside it from 42354da, and no report has ever emitted one. `interrupted` is the one member no ref shape can produce: it means a phase run resolved a plan and its steps did not all complete, which only the phase record knows. Read `source` to learn which evidence decided the value.
     */
    state: "active" | "interrupted" | "settled" | "rewritten" | "position";
    /**
     * `phases` only. The phase type declared at `yidam phase start`, carried by the ref's phase record. ABSENT, never empty or null, where the ref carries no record — which is every phase opened by hand, every phase predating the record, and all 60 `phase/*` refs across the eighteen corpora A0 measured. A consumer MUST NOT supply a default: RFC-0028 Erratum 1 records that a four-element fallback list is the artefact that section exists to prevent.
     */
    type?: string;
    /**
     * `phases` only. Which evidence decided `state`. RFC-0028 §3 ranks two sources rather than collapsing them — `RefKind` answers WHAT IS THIS REF and the phase record answers WHAT HAPPENED IN THIS RUN, and collapsing them recreates #272's defect one level up. `ref` where no record exists, and wherever the answer is about the baseline: `position`, `settled` and `rewritten` are facts a record committed on the phase's own branch cannot hold. `record` only where ref shape says `active` and a record refines it.
     */
    source: "record" | "ref";
    /**
     * `phases` only. True where the row is compared with `main` or `master` because its phase record names no baseline, or one that is not in this repository. An older CLI wrote such a record, and `phase settle` can refuse to settle it until it is told the baseline. False where the record names the baseline compared with. ABSENT where neither can be said: on a ref that is not `phase/*`, on one that carries no phase record, in a repository with no local `main` or `master`, unless the record names a position that is here, and from a CLI older than this field.
     */
    baseline_assumed?: boolean;
    /**
     * The git ref to read, which is not the phase's name when the phase lives only on a remote.
     */
    ref_name: string;
    owner: string;
    started: string;
    commits: number;
  }[];
  /**
   * `diff` only. Every edge the range changed, in the order of the nodes that declare them.
   */
  edges?: {
    /**
     * `modified` when the target and the relationship held and the edge's `claim_tag` did not.
     */
    status: "added" | "removed" | "modified";
    /**
     * The label of the node that declares the edge, and its file name without the extension where it has none.
     */
    from: string;
    /**
     * `link` where the edge names none.
     */
    relationship: string;
    /**
     * The target as the node's file writes it, and `?` where the edge has none.
     */
    to: string;
    /**
     * Claims of the edge added, removed or retagged. 0 for an added or removed edge.
     */
    claims_changed: number;
  }[];
  /**
   * `diff`, `check-diff`, `log`, `log-epistemic` and `query --between`. The git range reported on, unnormalised, so what was compared is what the report says. Usually exactly as the caller gave it; `check-diff` may be run with no range, and then this is the default it resolved to — the merge-base with the default branch — rather than a blank.
   */
  range?: string;
  /**
   * `check-diff` only. How many names the ontology declares — classes, properties and relationships together. All three, because a domain concept can arrive in the ontology as a property of something else or as the name of a relationship, and a check reading only class names would ask about a concept the corpus already models.
   */
  vocabulary?: number;
  /**
   * `check-diff` only. Type declarations the diff adds, after regions declared `excluded` in .yidam/authorship.yml are dropped. A name the diff also removes is not counted: a struct moved between files is not a new concept.
   */
  introduced?: number;
  /**
   * `check-diff` only. How many of `introduced` match a declared name, kebab-cased. A count and never a finding: one row per correctly implemented concept would be a permanently non-empty report, which is where a real finding gets lost.
   */
  aligned?: number;
  /**
   * Two commands, two shapes, told apart by their required fields. `check-diff`: types the diff introduces that the ontology does not name. This report never gates: a consumer must not read a non-empty array as a failure. The item shape below was prose here until #650 — a description of a shape is not a declaration of it, and nothing could check the difference. `migrate findings`: the paragraphs lifted into records, and absent when there are none.
   */
  findings?: (
    | {
        /**
         * Stable id. One check in Phase A, named anyway so a consumer branches on a token rather than on prose.
         */
        check: string;
        /**
         * `info` where the file sits in a declared `generated` or `imported` region, `warn` otherwise. Never `error`: this report does not gate.
         */
        severity: "warn" | "info";
        /**
         * As written in the code: `AgendaItem`.
         */
        concept: string;
        /**
         * What the ontology would have to name for this to match: `agenda-item`.
         */
        name: string;
        /**
         * A declared name this one shares a root with, when the vocabulary holds one. A LEAD AND NEVER A VERDICT: two names sharing a five-character prefix is a fact about two strings, arrived at without a model. A word that ends three or more of this report's names and appears nowhere else in them is not compared, so nine error types are not each offered `margin-of-error`. The finding exists whether or not a candidate was found — so a consumer must not render this as a confidence, a score, or a proposed fix. Absent when nothing shares a root.
         */
        nearest?: {
          /**
           * The declared name, kebab-cased as the vocabulary holds it: `sponsored-by`.
           */
          name: string;
          /**
           * The root the two names have in common: `sponsor`. Evidence, not a score.
           */
          shared: string;
        };
        file: string;
        span: Span1;
        /**
         * Phrased as a question, deliberately — the answer is a person's. Matching is by name, so a type that matches nothing may be a genuine gap in the ontology or a helper the ontology has no reason to know about. The check cannot tell, and must not phrase itself as though it could.
         */
        question: string;
        /**
         * Why a finding here is not this repository's to fix, and whose it is. Present only inside a `generated` or `imported` region.
         */
        region?: string;
      }
    | MigrateFinding
  )[];
  /**
   * `lint --bless` and `lint --init-baseline` only. No gate ran, so no `gate` block is emitted.
   */
  blessed?: {
    /**
     * Absolute path of the baseline file.
     */
    path: string;
    /**
     * How many violations the baseline now holds. 0 where nothing was written.
     */
    recorded_violations: number;
    /**
     * Whether the baseline was written. False where `--init-baseline` found one already there.
     */
    wrote: boolean;
  };
  /**
   * `status` and `index-status`. Whether `.yidam/index/` exists. `index-status` also counts the main worktree's index when a linked worktree reads it (RFC-0069); `status` counts only this checkout's.
   */
  index_present?: boolean;
  /**
   * `status --format json` only. Files under `.yidam/computed/` that declare themselves readable — a top-level `format_version` and a `signals:` list. Zero where the directory is absent, which is every corpus that declares no calculator.
   */
  computed_files?: number;
  /**
   * `status --format json` only. Every signal name those files carry, sorted and deduplicated. A name is repository-wide: two files claiming one name is a `doctor` failure, not a namespace.
   */
  computed_signals?: string[];
  /**
   * `status --format json` only. Distinct nodes at least one signal is attached to, keyed in the reference grammar.
   */
  computed_nodes?: number;
  /**
   * `status --format json` only. Computed files no capability's `writes` glob covers, so nothing in the manifest accounts for them.
   */
  computed_unowned?: string[];
  /**
   * `status` only. Bounded work (`rigpa/*`, `phase/*`) not yet an ancestor of the baseline. Counted every `ma/*` and `rigpa/*` ref, and no `phase/*` ref, until the namespaces were typed.
   */
  active_phases?: number;
  /**
   * `status` only. Bounded work already merged whose ref still exists; PHASES.md prescribes deleting these.
   */
  settled_phases?: number;
  /**
   * `status` only. Bounded work whose commits reached the baseline by a merge that rewrote them — GitHub's rebase or squash button — so its ref is not an ancestor of the baseline and never will be. Counted as `active_phases` until #773, where one repository read 22 finished phases as in flight and the number could not fall.
   */
  rewritten_phases?: number;
  /**
   * `replay` only. Corpus health at each commit that touched the corpus, oldest first — the series every other report cannot give, because every other report answers about now. Always the whole series; `--every` samples the text rendering and never this.
   */
  replay?: {
    /**
     * Short hash of the commit this row describes.
     */
    commit: string;
    /**
     * Commit date, `YYYY-MM-DD`. A date and not an age: an age is a function of when you ask.
     */
    date: string;
    /**
     * Instance nodes present at this commit.
     */
    nodes: number;
    /**
     * Nodes nothing points at, excluding classes the ontology says nothing should point at — the same population `orphan-in` reports.
     */
    orphans: number;
    /**
     * Per class, keyed by class name. The corpus-wide figure is the one that misleads: it sums classes nothing is meant to point at with classes whose other instances are cited, and only the second is a finding.
     */
    by_class: {
      [k: string]: {
        nodes: number;
        orphans: number;
        /**
         * Instances of this class that nothing cites.
         */
        uncited: number;
        /**
         * What the ontology declared for this class, reading both ends of every edge: `uncited` for a source class nothing is meant to point at, `cited` for a class the ontology says something points at, `unstated` when it declared neither. Either end may declare the relationship — `direction: in` on one class and `direction: out` on the other state the same fact — so a class carrying no `edges:` of its own can still be `cited`. Being NAMED is not being pointed at, and the difference is the direction: `gauge` declaring `target: concept, direction: in` says instances of a concept point at a gauge, so it says nothing about anything pointing at a concept, and a `concept` declaring nothing stays `unstated` (#659).
         */
        expectation: "cited" | "uncited" | "unstated";
        /**
         * Whether the class is behaving as it declared. `null` when it declared nothing — there is no expectation to meet, and scoring a class against one it never stated is how a corpus with an unfilled ontology gets reported as failing. A consumer MUST NOT read `null` as false.
         */
        meets_expectation: boolean | null;
      };
    };
  }[];
  /**
   * `status` only. `null` in a projection, whose first commit is the host repository's (RFC-0064 §2.3).
   */
  genesis?: string | null;
  /**
   * `status` only. Whether `.yidam/config.toml` declares the corpus written by people or projected by a program (RFC-0064 §1).
   */
  mode?: "authored" | "projection";
  /**
   * `status` only.
   */
  catalog_entries?: number;
  /**
   * `status` only. Source records past the TTL this corpus declared, per entry or under `[catalog]`. Zero when no TTL is declared, which is every corpus that has not opted in.
   */
  catalog_expired?: number;
  /**
   * `status` only.
   */
  claims_verified?: number;
  /**
   * `status` only.
   */
  claims_inference?: number;
  /**
   * `status` only.
   */
  claims_open?: number;
  /**
   * `status` only. The same three over the node's **edges** — its links' `claim_tag` (#857). BESIDE the node counts and never folded into them: a node's claims are measured over its text, an edge is in no node's text and belongs to two nodes at once, so one merged figure would answer about a denominator nobody chose. A consumer wanting the corpus-wide total adds the two. NOT required: a CLI released before this field emits a measurement without it, and its output must still validate.
   */
  edge_claims_verified?: number;
  /**
   * `status` only. The same three over the node's **edges** — its links' `claim_tag` (#857). BESIDE the node counts and never folded into them: a node's claims are measured over its text, an edge is in no node's text and belongs to two nodes at once, so one merged figure would answer about a denominator nobody chose. A consumer wanting the corpus-wide total adds the two. NOT required: a CLI released before this field emits a measurement without it, and its output must still validate.
   */
  edge_claims_inference?: number;
  /**
   * `status` only. The same three over the node's **edges** — its links' `claim_tag` (#857). BESIDE the node counts and never folded into them: a node's claims are measured over its text, an edge is in no node's text and belongs to two nodes at once, so one merged figure would answer about a denominator nobody chose. A consumer wanting the corpus-wide total adds the two. NOT required: a CLI released before this field emits a measurement without it, and its output must still validate.
   */
  edge_claims_open?: number;
  /**
   * `index-status` only. Which index answered: `local`, this checkout's `.yidam/index/`, or `shared`, the main worktree's, read by a linked worktree with none of its own when it was built at HEAD or an ancestor (RFC-0069). Null when no index was found. The values are the MCP contract's `index_source`, less `remote`, which only a server reports.
   */
  index_source?: "local" | "shared" | null;
  /**
   * `index-status` only. The directory read, absolute. Null exactly when `index_source` is. A fact about this machine, so no golden holds one non-null.
   */
  index_path?: string | null;
  /**
   * `index-status` only. Whether the index carries a readable `meta.json`. An index present but undescribable is a different state from an absent one, and the two used to render as the same sentence.
   */
  meta_present?: boolean;
  /**
   * `index-status` only. Unix timestamp the index was built at, or null when there is no metadata. The raw stamp and not an age: an age is a function of when you ask, so humanizing it is the consumer's affordance.
   */
  built_at?: number | null;
  /**
   * `index-status` only. Civil date of `built_at`, so a reader need not convert one.
   */
  built?: string | null;
  /**
   * `index-status` only. Embedding model the index was built with.
   */
  model?: string | null;
  /**
   * `index-status` and `index-verify`. Vector width.
   */
  embedding_dim?: number | null;
  /**
   * `index-status` only. Distinct nodes in the index at build time. Compare against `status.nodes` to see what the index does not carry.
   */
  node_count?: number | null;
  /**
   * `index-status` only. Rows in the index at build time, one per passage (RFC-0060): above `node_count` by the passages long nodes were split into. An index built before passages reports `node_count` here. NOT required: a CLI released before this field emits a report without it, and its output must still validate.
   */
  row_count?: number | null;
  /**
   * `index-status` only. Corpus files modified since the build. This is the freshness verdict — a consumer MUST NOT recompute it by comparing mtimes itself.
   */
  stale_nodes?: number;
  /**
   * `index-status` only. Installed dependencies whose rows the index does not hold as installed, sorted by name (#2349). Apart from `stale_nodes`, which counts this corpus's own files. Empty when `merge_imported_index` is off. NOT required: a CLI released before this field emits a report without it, and its output must still validate.
   */
  stale_dependencies?: {
    /**
     * The dependency's name in `tonpa.toml` and `tonpa.lock`, the `origin` its rows carry.
     */
    name: string;
    /**
     * `behind`: its rows were built from other content than is installed. `not_indexed`: installed, and no row of it in the index. `uninstalled`: rows in the index, and nothing installed. `unrecorded`: the index was built before `index/tonpa.json` and cannot say.
     */
    reason: "behind" | "not_indexed" | "uninstalled" | "unrecorded";
  }[];
  /**
   * `sangha` only. Whether this repository runs collective governance, keyed on registered electors rather than on the directory: the template ships `sangha/` with a placeholder table, so a directory test would report every derived repository as collective from its genesis commit.
   */
  collective?: boolean;
  /**
   * `sangha` only. Rows of `electors.md` whose branch cell names a `ma/*` ref — which is what PROTOCOL.md defines an elector as.
   */
  electors?: {
    name: string;
    /**
     * `ma/<name>`.
     */
    branch: string;
    /**
     * The Role cell verbatim, markdown and all — it is prose written for a reader.
     */
    role: string;
    /**
     * `agent`, `human`, or empty. RFC-0012 attestation. NOT REQUIRED, and neither is any other attestation field: a released CLI predates the columns and a registry written before them fills none of them in, so empty means the registry does not say.
     */
    kind?: string;
    /**
     * What produced this seat's positions, for an agent elector. Recorded, never privileged — Article II governs weight and Article III governs record.
     */
    model?: string;
    /**
     * The model's version, where the model name does not carry it.
     */
    version?: string;
    /**
     * A hash of the agent's operative configuration, never the configuration itself.
     */
    config?: string;
    /**
     * The seat's SSH public key in `authorized_keys` form — the key, not a fingerprint. `yidam lint` generates the `gpg.ssh.allowedSignersFile` from this column at verification time, so the registry is the trust root and a key it does not carry verifies nothing. Empty means the seat declares its commits unverifiable.
     */
    key?: string;
    /**
     * Whether the branch exists, local or remote-tracking. A registered elector whose branch is gone is a state to report, not an error.
     */
    branch_present: boolean;
  }[];
  /**
   * An array in `sangha` (files in `positions/`, attributed by the `<elector>-<question>` naming convention); an integer in `status` (standing `ma/*` elector positions, which are neither active work nor drift — divergence from the baseline is what a position is for). This key was declared TWICE in this object until #650, once per shape. Every JSON parser keeps the last, so the `status` declaration and its description were dead text that read as coverage. `items` below therefore applies to the `sangha` shape only.
   */
  positions?:
    | {
        /**
         * Repository-relative path.
         */
        file: string;
        /**
         * The registered elector whose name prefixes the stem, or EMPTY when none does. Empty is the honest answer for a position filed under a name the table does not carry; a consumer must not guess a nearest match.
         */
        elector: string;
        /**
         * The rest of the stem — the `rigpa/<evolution>` a resolution would carry.
         */
        question: string;
      }[]
    | number;
  /**
   * `sangha` only. Files in `resolutions/`, with their frontmatter.
   */
  resolutions?: {
    file: string;
    /**
     * The `evolution:` field, falling back to the filename stem.
     */
    evolution: string;
    date: string;
    /**
     * The `ma/*` tips the record says it read, verbatim — `ma/<elector>@<short-hash>`.
     */
    tips: string[];
    /**
     * Whether `rigpa/<evolution>` still exists. False is routine: the branch is often deleted once the resolution lands on the baseline.
     */
    branch_present: boolean;
    /**
     * The `synthesized-by:` seats — the elector branch that executed the synthesis, and a list where it was joint. NOT REQUIRED, deliberately: a released CLI predates the field and emits records without it, and every record written before the field existed carries none, so a consumer that assumes it is present is wrong in two directions at once. Empty means the record does not say who executed it, which is a finding (`resolution-executor-unrecorded`) rather than a gap in this report.
     */
    synthesized_by?: string[];
    /**
     * The `independence:` field, verbatim — what the record says `electors.md` distinguishes among the seats it read, drawn from a closed vocabulary of `distinct-seats` / `shared-configuration` / `unrecorded`. NOT REQUIRED, for the reason `synthesized_by` records: a released CLI predates the field and every record written before it existed carries none. Verbatim and not normalized — a value outside the vocabulary is reported (`resolution-independence-mismatch`) rather than rounded to the nearest member, because `unrecorded` is not a weaker `distinct-seats`: a consumer MUST NOT read it as either other value. An empty string means the record does not say, which is the state of every record written before the field existed and is itself distinct from a stated `unrecorded`.
     */
    independence?: string;
    /**
     * The `rounds:` field, verbatim — how many times the resolution loop ran. A STRING, not an integer, and not normalized: `rounds: two` or `rounds: 0` is a finding (`resolution-deliberation-unrecorded`) rather than a value to coerce, and parsing it would turn a malformed count into an absent one. NOT REQUIRED, for the reason `synthesized_by` records. An empty string means the record does not say.
     */
    rounds?: string;
    /**
     * The `positions:` the record says the loop read, verbatim — `positions/<elector>-<question>.md`, relative to the sangha directory. With `rounds`, what makes Article III checkable rather than asserted: `tips` names the commits read, and this names the claims contested and by whom. NOT REQUIRED, for the reason `synthesized_by` records. Empty means the record does not say, which is a finding (`resolution-deliberation-unrecorded`).
     */
    positions?: string[];
  }[];
  /**
   * `vocabulary`: repository-relative path of the GRAPH.md the **When** prose came from — the vendored copy if present, otherwise `yidam/prelude/`. Empty when neither exists, which costs the prose and nothing else. `bench --scaling --write`: where the parameters of the generated corpora came from.
   */
  source?: string;
  /**
   * `vocabulary` only. The closed commit vocabulary. MEMBERSHIP AND KIND COME FROM THE PARITY-CERTIFIED LISTS, not from GRAPH.md — a consumer that decided either from the document would be a second implementation of the predicate `lint --commits` gates on, and could green-light a verb CI then reports. GRAPH.md supplies `when` and nothing else.
   */
  verbs?: {
    verb: string;
    kind: CommitKind;
    /**
     * The **When** cell, or empty when no GRAPH.md was found.
     */
    when: string;
  }[];
  /**
   * `vocabulary` only. Disagreements between GRAPH.md's tables and the certified lists. Empty is the expected state; non-empty means the document and the predicate that gates on it have come apart, and the document is the half that is wrong. Three SDKs carry a comment saying the constants are 'kept in sync with prelude/GRAPH.md' and nothing verified it until this field existed.
   */
  drift?: string[];
  /**
   * Three commands, three shapes. `vocabulary --check`'s subject line is an object with `text` and no `corpus`, and `intersect run`'s subject corpus is one with `corpus` and no `text`. `phase settle`'s is a string: the subject of the `--no-ff` merge it drafts.
   */
  subject?: AVocabularyCheckSubjectLine | AnIntersectSubjectCorpus | string;
  /**
   * `intersect run` and `intersect diff`. The binding's name: `.yidam/intersections/<name>.toml`.
   */
  intersection?: string;
  /**
   * `intersect collate` only. The collation's name: `.yidam/intersections/<name>.toml`, with `[template]` and `[[seats]]` (RFC-0086).
   */
  collation?: string;
  template?: IntersectCollateTemplate;
  /**
   * `intersect diff` only. The commit `base` resolved to.
   */
  base?: string;
  /**
   * Three commands, three shapes, told apart by their required fields: `intersect diff`'s seat carries `moved`, `intersect collate`'s carries `status`, and `dispatch`'s carries `outcome`.
   */
  seats?: (IntersectDiffSeat | IntersectCollateSeat | DispatchSeat)[];
  /**
   * Two commands, two shapes, told apart by their required fields: `intersect run`'s layer carries `corpus`, `role`, `pin` and `files`, and `intersect diff`'s carries `nodes`.
   */
  layers?: (IntersectLayer | IntersectDiffLayer)[];
  /**
   * Four commands, four shapes, told apart by their required fields: `intersect run`'s norm carries `alignment` and `applies_to`, `intersect diff`'s carries `applies`, `intersect collate`'s carries `cells`, and `cohort`'s carries `held` and `lost`.
   */
  norms?: (IntersectNorm | IntersectDiffNorm | IntersectCollateNorm | CohortNorm)[];
  /**
   * `intersect run`'s and `intersect collate`'s are lists, whose gaps carry `layer` and `seat`, and `intersect diff`'s an object. Never affects the exit status: that is `intersect check`'s verdict.
   */
  gaps?: (IntersectGap | IntersectCollateGap)[] | IntersectDiffGaps;
  /**
   * `intersect run`; `intersect diff`, whose failures carry `state`; and `intersect collate`, whose failures carry `seat`. Non-empty fails the command.
   */
  failures?: (IntersectFailure | IntersectDiffFailure | IntersectCollateFailure)[];
  /**
   * `intersect run` only. Nodes selected by norms of more than one layer, with no `[[precedence]]` between them. Listed, never judged, and never affects the exit status of either command.
   */
  overlaps?: IntersectOverlap[];
  /**
   * Two commands, two shapes, told apart by their required fields. `intersect run`, and only where the binding named by `intersection` sets `fail_on_violated = true`: the `violated` verdicts that are not `preempted_by` another. Non-empty fails the command with exit 1. Absent from a binding that did not opt in. `migrate`: instances the change leaves in a state `lint` will reject. Reported, never silently fixed, and always present.
   */
  violations?: (IntersectViolation | MigrateViolation)[];
  /**
   * Three commands, two shapes. `intersect run --land` and `intersect collate --land`: the record the rows were committed as, and absent from a run that was not asked to land. `gather`: what was committed, or null on `--dry-run` and when no peer answered.
   */
  landed?:
    | {
        /**
         * The record, from the repository's root: `.yidam/runs/intersect/<name>/record.json`.
         */
        path: string;
        /**
         * The commit that holds the record, abbreviated. `null` when the committed record already held these rows, so nothing was committed.
         */
        commit: string | null;
      }
    | GatherLanded
    | null;
  /**
   * `intersect check` only. Every role under `.yidam/roles/`.
   */
  roles?: IntersectRole[];
  /**
   * `intersect check` only. Every binding under `.yidam/intersections/`, each as `intersect run` would report it.
   */
  intersections?: IntersectRun[];
  /**
   * `intersect check` only. Every collation under `.yidam/intersections/`, each as `intersect collate` would report it. Absent where the repository authors none.
   */
  collations?: IntersectCollation[];
  /**
   * `fit` only, and absent under `--class` (RFC-0095). What was asked for more than once and is not modeled, read from the consumption record `[serve] record` makes a server keep. A consumer MUST NOT read an absent `read` as a corpus nobody asked: it means nothing was recorded.
   */
  asked?: {
    /**
     * Whether `.yidam/config.toml` declares `[serve] record = true` now. `read` can be present without it: it is what was kept while the key was set.
     */
    recording: boolean;
    /**
     * Whether it declares `[serve] record_words = true` now. Without it `words` and `undeclared` stay empty, and `words_not_kept` counts the questions they would have come from.
     */
    recording_words: boolean;
    /**
     * Absent where there is neither a record file on this machine nor a committed fold. In every list, a row needs a second call, and rows are ordered by `days`, then by how many questions, then by `calls`.
     */
    read?: {
      /**
       * Calls read, from the committed fold and this machine's file together.
       */
      calls: number;
      /**
       * Calls in this machine's file. `words` and `undeclared` are read from these alone, because a fold commits no caller's text.
       */
      calls_here: number;
      /**
       * The day of the earliest call, `YYYY-MM-DD`, UTC. Absent where no line carried a time.
       */
      first?: string;
      /**
       * The day of the latest call. Absent with `first`.
       */
      last?: string;
      /**
       * Words `covers` could not place and the present corpus still does not hold. The caller's text, so empty unless `[serve] record_words` was set when they were asked.
       */
      words: {
        /**
         * The form asked most.
         */
        word: string;
        /**
         * Every form asked, sorted, `word` among them. Two forms are one word by the rule `check-diff` groups words with.
         */
        forms: string[];
        /**
         * Calls that asked for it, always 2 or more.
         */
        calls: number;
        /**
         * Whole days from the first call to the last: how long it has been asked for. It ends at the last call and not today. Absent where no line carried a time.
         */
        days?: number;
        /**
         * The day of the first call, `YYYY-MM-DD`, UTC. Absent with `days`.
         */
        first?: string;
        /**
         * The day of the last call. Absent with `days`.
         */
        last?: string;
        /**
         * The questions it came from, most called first. A question is its tool and its digest, because the record never holds the question itself.
         */
        questions: {
          /**
           * The MCP tool the question was put to.
           */
          tool: string;
          /**
           * The question's id: `hmac-sha256:` and the call's `args_digest` keyed under the secret in `.yidam/record/question.key`, as `record --fold` commits it. In a working tree with no secret, a call not folded yet has its plain `args_digest`: `sha256:` and the hash of the call's arguments.
           */
          digest: string;
          calls: number;
          /**
           * The day it was first asked. Absent where its lines carry no time.
           */
          first?: string;
          /**
           * The day it was last asked. Absent with `first`.
           */
          last?: string;
        }[];
      }[];
      /**
       * Classes and relationships a query named that the corpus does not have. The caller's text, kept on the same terms as `words`.
       */
      undeclared: {
        kind: "class" | "relationship";
        /**
         * The name the query used.
         */
        name: string;
        /**
         * Calls that asked for it, always 2 or more.
         */
        calls: number;
        /**
         * Whole days from the first call to the last: how long it has been asked for. It ends at the last call and not today. Absent where no line carried a time.
         */
        days?: number;
        /**
         * The day of the first call, `YYYY-MM-DD`, UTC. Absent with `days`.
         */
        first?: string;
        /**
         * The day of the last call. Absent with `days`.
         */
        last?: string;
        /**
         * The questions it came from, most called first. A question is its tool and its digest, because the record never holds the question itself.
         */
        questions: {
          /**
           * The MCP tool the question was put to.
           */
          tool: string;
          /**
           * The question's id: `hmac-sha256:` and the call's `args_digest` keyed under the secret in `.yidam/record/question.key`, as `record --fold` commits it. In a working tree with no secret, a call not folded yet has its plain `args_digest`: `sha256:` and the hash of the call's arguments.
           */
          digest: string;
          calls: number;
          /**
           * The day it was first asked. Absent where its lines carry no time.
           */
          first?: string;
          /**
           * The day it was last asked. Absent with `first`.
           */
          last?: string;
        }[];
      }[];
      /**
       * Why answers held nothing, by reason and by the declaration it is about. A question already named under `undeclared` is not repeated here.
       */
      gaps: {
        /**
         * The `absence` or `rejected` code the answer carried, from the MCP contract's frozen lists.
         */
        code: string;
        /**
         * The declared class the code is about. Absent where the step was `*`, or where the class is the name the corpus does not have.
         */
        class?: string;
        /**
         * The declared or authored relationship the code is about. Absent where the code is about a class, or where the name was not one the corpus has.
         */
        relationship?: string;
        /**
         * Calls that asked for it, always 2 or more.
         */
        calls: number;
        /**
         * Whole days from the first call to the last: how long it has been asked for. It ends at the last call and not today. Absent where no line carried a time.
         */
        days?: number;
        /**
         * The day of the first call, `YYYY-MM-DD`, UTC. Absent with `days`.
         */
        first?: string;
        /**
         * The day of the last call. Absent with `days`.
         */
        last?: string;
        /**
         * The questions it came from, most called first. A question is its tool and its digest, because the record never holds the question itself.
         */
        questions: {
          /**
           * The MCP tool the question was put to.
           */
          tool: string;
          /**
           * The question's id: `hmac-sha256:` and the call's `args_digest` keyed under the secret in `.yidam/record/question.key`, as `record --fold` commits it. In a working tree with no secret, a call not folded yet has its plain `args_digest`: `sha256:` and the hash of the call's arguments.
           */
          digest: string;
          calls: number;
          /**
           * The day it was first asked. Absent where its lines carry no time.
           */
          first?: string;
          /**
           * The day it was last asked. Absent with `first`.
           */
          last?: string;
        }[];
      }[];
      /**
       * Questions that kept coming back empty for a reason that names no declaration. Each row holds one question.
       */
      empty: {
        /**
         * The reason the answer gave. Absent where it gave none, or an older yidam wrote the line.
         */
        code?: string;
        /**
         * Calls that asked for it, always 2 or more.
         */
        calls: number;
        /**
         * Whole days from the first call to the last: how long it has been asked for. It ends at the last call and not today. Absent where no line carried a time.
         */
        days?: number;
        /**
         * The day of the first call, `YYYY-MM-DD`, UTC. Absent with `days`.
         */
        first?: string;
        /**
         * The day of the last call. Absent with `days`.
         */
        last?: string;
        /**
         * The questions it came from, most called first. A question is its tool and its digest, because the record never holds the question itself.
         */
        questions: {
          /**
           * The MCP tool the question was put to.
           */
          tool: string;
          /**
           * The question's id: `hmac-sha256:` and the call's `args_digest` keyed under the secret in `.yidam/record/question.key`, as `record --fold` commits it. In a working tree with no secret, a call not folded yet has its plain `args_digest`: `sha256:` and the hash of the call's arguments.
           */
          digest: string;
          calls: number;
          /**
           * The day it was first asked. Absent where its lines carry no time.
           */
          first?: string;
          /**
           * The day it was last asked. Absent with `first`.
           */
          last?: string;
        }[];
      }[];
      /**
       * What every list would hold if one call were enough, less what it does hold.
       */
      asked_once: number;
      /**
       * What was asked for and the present corpus now has, so is not listed. Only what the corpus can settle is checked, and a row of any other reason stays.
       */
      modeled_since: number;
      /**
       * Questions refused for how they were written, which no declaration would answer.
       */
      refused: number;
      /**
       * Questions in this machine's file that used a name the corpus does not have, whose words were not kept.
       */
      words_not_kept: number;
      /**
       * Calls recorded by a yidam from before a line said why its answer was empty. An empty `query` among them cannot be told from one that answered.
       */
      before_reasons: number;
      /**
       * Empty questions folded by such a yidam, which kept no count of their calls. Whether they recurred is not known.
       */
      uncounted: number;
    };
  };
  /**
   * `corpus-index`, `fit`, `graph`, `migrate`, `neighbors` and `rename`. Repository-relative corpus root; every `node` path in the same report is relative to it. Emitted so a consumer never hardcodes `.yidam/corpus` — the one path in this contract a repository could plausibly move. On a `rename` of a catalog entry it is `.yidam`, and `from` and `to` are `catalog/<name>.md`: the moved file is always `corpus_dir/to`.
   */
  corpus_dir?: string;
  /**
   * `graph` and `fit`, and the two emit different item shapes under this one key, told apart by their required fields as `subject`'s are: `graph`'s class has `label` and no `instances`, and `fit`'s has `instances` and no `label`. `graph`: the `.ont.yml` class definitions: what each kind of node is, the properties it may carry, and the relationships it may enter into. Exposed so a client offering completion reads the ontology from the CLI rather than becoming a second reader of a shape the prelude defines.
   */
  classes?: (
    | {
        /**
         * The `class:` field, falling back to the filename — `<class>.ont.yml` is what `graph-check` matches an instance's directory against, so the filename is the name that actually governs.
         */
        class: string;
        label: string;
        description: string;
        /**
         * What git history says of a class's own `label` and `description`; it says nothing of the properties and edges below it, which carry their own, emitted only where history can say (RFC-0078 §5): absent, never null, outside a git repository, in a shallow or partial clone, where the working-tree declaration differs from the one at `HEAD` or its file is untracked, and where the declaration's key is shared by two entries. `commit` is the full object name of the commit that wrote the declaration's present content. `attested` is integrity, not approval: it does not mean a person read the declaration (RFC-0078 §6).
         */
        review?: {
          /**
           * `drafted` (a yidam tool authored the writer commit), `attested` (the writer is signed by a key the reading clone trusts and no `electors.md` seat binds) or `unattested`. A plain string and not an `enum`, so a fourth word added later does not make a validating consumer refuse the report.
           */
          state: string;
          /**
           * The writer's full 40-hex object name, never abbreviated.
           */
          commit: string;
          /**
           * The `Co-Authored-By:` values of the writer commit that name an agent, as written and in order (RFC-0078 §8). An agent is known by its address, never by its name. Absent, never null or empty, when none matches, which means unknown. `attested` beside it is a signed commit an agent took part in, and not a review.
           */
          agents?: string[];
        };
        properties: {
          name: string;
          /**
           * `string`, `date`, `ref`, or `text` — see `yidam schema`.
           */
          type: string;
          description: string;
          /**
           * Whether every instance of the class must carry this property. `missing-property` GATES on a property declared true, so this is the difference between a finding that fails CI and one that does not — but `false` folds two answers the check treats differently, a property declared `required: false` and one that says nothing, and `omission` keeps them apart (#1155). Until #606 this report did not carry it, which made `yidam schema`'s claim that one declaration decides both, 'so the editor and the gate cannot disagree', false along this route. Always emitted, including when false: a client is versioned independently of the binary it talks to, so an absent field would be ambiguous between 'this property is optional' and 'this binary predates the field', and it was the second reading that produced a page claiming every property in a corpus was optional. Absent therefore means the binary is older than the field, never that the property is optional.
           */
          required?: boolean;
          /**
           * What `missing-property` does when an instance omits this property: `gates` for a property declared `required: true` (an error that fails CI), `reported` for one whose class says nothing about `required` (a warning), and `licensed` for one declared `required: false` (not reported at all). It exists because `required` folds the last two into one `false`, and a client labelling every `false` property as reported was wrong about the licensed ones (#1155). It names the verdict rather than the declaration, so a client never re-derives the check's rule. Always emitted, for `required`'s reason: absent means the binary predates the field, and a client falls back to `required`.
           */
          omission?: "gates" | "reported" | "licensed";
          /**
           * What git history says of a property's declaration, emitted only where history can say (RFC-0078 §5): absent, never null, outside a git repository, in a shallow or partial clone, where the working-tree declaration differs from the one at `HEAD` or its file is untracked, and where the declaration's key is shared by two entries. `commit` is the full object name of the commit that wrote the declaration's present content. `attested` is integrity, not approval: it does not mean a person read the declaration (RFC-0078 §6).
           */
          review?: {
            /**
             * `drafted` (a yidam tool authored the writer commit), `attested` (the writer is signed by a key the reading clone trusts and no `electors.md` seat binds) or `unattested`. A plain string and not an `enum`, so a fourth word added later does not make a validating consumer refuse the report.
             */
            state: string;
            /**
             * The writer's full 40-hex object name, never abbreviated.
             */
            commit: string;
            /**
             * The `Co-Authored-By:` values of the writer commit that name an agent, as written and in order (RFC-0078 §8). An agent is known by its address, never by its name. Absent, never null or empty, when none matches, which means unknown. `attested` beside it is a signed commit an agent took part in, and not a review.
             */
            agents?: string[];
          };
        }[];
        edges: {
          relationship: string;
          /**
           * A CLASS NAME, not a path. `holds` on `person` targets `tenure`, and the instances it may point at are the ones in `tenure/`.
           */
          target: string;
          /**
           * `out` when instances of this class author the link, `in` when the other side does. A class declares both so its neighbourhood is readable from one file.
           */
          direction: string;
          description: string;
          /**
           * The edge's `cardinality:` as written, emitted only when the edge declares one (RFC-0072 §5). What the file says, not what `lint` thinks of it: a value outside `one`, `zero-or-one`, `one-or-more` and `many`, or one that disagrees with another entry of its group, is shown as written, and whether it bounds anything is `edge-cardinality-invalid`'s answer. A value that is not a string is not emitted, as every reader of the key reads it as absent.
           */
          cardinality?: string;
          /**
           * `true` when the edge declares `acyclic: true`, and the group's name when it declares `acyclic: <group>`, emitted only then (RFC-0089 §4, amended by #2382). Every relationship naming one group is walked by `edge-cycle` as one order, and `true` is a group of one. Never `false`: `false`, an absent key and any other value all declare nothing, and the key is omitted.
           */
          acyclic?: boolean | string;
          /**
           * What git history says of an edge's declaration, emitted only where history can say (RFC-0078 §5): absent, never null, outside a git repository, in a shallow or partial clone, where the working-tree declaration differs from the one at `HEAD` or its file is untracked, and where the declaration's key is shared by two entries. `commit` is the full object name of the commit that wrote the declaration's present content. `attested` is integrity, not approval: it does not mean a person read the declaration (RFC-0078 §6).
           */
          review?: {
            /**
             * `drafted` (a yidam tool authored the writer commit), `attested` (the writer is signed by a key the reading clone trusts and no `electors.md` seat binds) or `unattested`. A plain string and not an `enum`, so a fourth word added later does not make a validating consumer refuse the report.
             */
            state: string;
            /**
             * The writer's full 40-hex object name, never abbreviated.
             */
            commit: string;
            /**
             * The `Co-Authored-By:` values of the writer commit that name an agent, as written and in order (RFC-0078 §8). An agent is known by its address, never by its name. Absent, never null or empty, when none matches, which means unknown. `attested` beside it is a signed commit an agent took part in, and not a review.
             */
            agents?: string[];
          };
        }[];
        /**
         * The class's `metrics:` entries the reader kept, in declaration order, emitted only when there is at least one (RFC-0071 §5). Kept is not valid: an entry is here when it is a mapping whose `name` is a string not empty after trimming, whether or not `metric-declaration-invalid` reports it, so a consumer sees what the lint sees. Every key but `unit` is the entry's own, as written, and is omitted when the entry does not declare it as a string.
         */
        metrics?: {
          name: string;
          /**
           * As written. `count`, `sum`, `avg`, `min` and `max` are the ones the lint accepts.
           */
          aggregate?: string;
          /**
           * As written: the property the metric aggregates, which need not exist.
           */
          over?: string;
          /**
           * As written: the property the metric is grouped by.
           */
          by?: string;
          description?: string;
          /**
           * Inherited from the `unit:` of the property `over` names, not written on the metric (RFC-0071 §1). Absent on a `count`, which counts instances, and when `over` names no property declaring a unit.
           */
          unit?: string;
        }[];
        /**
         * The class's own `aliases:` (RFC-0076), the entries `lint` keeps, emitted only when there is at least one. An alias another class also declares is a finding about the pair, and each class still carries its entry here.
         */
        aliases?: {
          /**
           * The other name, exactly as the entry wrote it.
           */
          name: string;
          /**
           * The entry's `kind:`, absent when it wrote none.
           */
          kind?: "former" | "abbreviation";
        }[];
      }
    | {
        /**
         * The class name, as `graph` reports it.
         */
        class: string;
        /**
         * `exhaustive`, `characteristic` or `unstated`: the words `yidam schema` publishes for the key, and `unstated` where the class wrote none or wrote one nothing recognizes. A plain string and not an `enum`, so a later word does not stop a reader working.
         */
        edge_policy: string;
        /**
         * Whether `edges:` names any relationship. `false` tells a reader that `undeclared` is the class's whole vocabulary and not its overflow.
         */
        declares_edges: boolean;
        /**
         * Instances of the class.
         */
        instances: number;
        /**
         * Links the class's instances author that land on another instance. The `instance-of` link, a citation into `catalog/` and a dangling edge are not counted.
         */
        links: number;
        /**
         * The relationships instances of the class author and the class does not declare, by links, most first, then by relationship. `unlicensed-edge`'s predicate with its two exemptions lifted: the policy is not consulted, and an empty `edges:` does not skip the class.
         */
        undeclared: {
          /**
           * The relationship as authored. Empty for a link that names none.
           */
          relationship: string;
          /**
           * How many links bear it.
           */
          links: number;
          /**
           * How many instances author it.
           */
          nodes: number;
          /**
           * The classes those links land on, sorted.
           */
          targets: string[];
          /**
           * How long the relationship has stood undeclared: the earliest commit of the unbroken run, ending at `HEAD`, in which an instance of the class authored it and the class at that commit did not declare it (RFC-0080 §3). A residence time, so a relationship declared and later undeclared, or dropped and authored again, is dated from the later commit. Absent, never null, outside a git repository, in a shallow or partial clone, and for a relationship only uncommitted edits author.
           */
          since?: {
            /**
             * The full 40-hex object name of the commit the run began at.
             */
            commit: string;
            /**
             * That commit's committer date, `YYYY-MM-DD`, UTC.
             */
            date: string;
            /**
             * Corpus-touching commits after that one, up to `HEAD`. The clock `orphan-in`'s `age` counts on.
             */
            commits: number;
          };
        }[];
        /**
         * The `edges:` entries no link exercises, in declaration order. An entry is exercised when a link bears its relationship and joins the two classes the way its `direction` says.
         */
        unauthored: {
          relationship: string;
          /**
           * The entry's `target:`. Absent for an entry that names none, which a link onto any class exercises.
           */
          target?: string;
          /**
           * The entry's `direction:` as written. Absent when the entry wrote none, which a link either way exercises.
           */
          direction?: string;
          /**
           * What git history says of this `edges:` entry, as `graph` reports it for the same declaration (RFC-0078 §5, RFC-0080 §4). `fit` derives nothing here: it calls the function `graph` calls. Absent, never null, wherever `graph` omits it.
           */
          review?: {
            /**
             * `drafted`, `attested` or `unattested`. A plain string and not an `enum`, for the reason `graph` gives.
             */
            state: string;
            /**
             * The writer's full 40-hex object name, never abbreviated.
             */
            commit: string;
            /**
             * The agents the writer commit names as co-authors, as `graph` reports them. `attested` beside it is a signed commit an agent took part in, and not a review.
             */
            agents?: string[];
          };
        }[];
        /**
         * The `string` properties whose description lists a closed set, as `a | b | c`, and whose declaration has no `values:`. Nothing holds an instance to such a set. In declaration order (RFC-0096).
         */
        prose_sets?: {
          name: string;
          /**
           * The set, in the order the description gives it.
           */
          values: string[];
          /**
           * Instances holding one of those values.
           */
          nodes: number;
          /**
           * Values instances hold that the description does not list, sorted. `propose` drafts no `values:` while one is here.
           */
          outside: {
            value: string;
            nodes: number;
          }[];
        }[];
        /**
         * The `properties:` entries no instance of the class carries, in declaration order. A property is carried when its key is present under an instance's `properties:`, whatever the value. A class with no instances lists every property.
         */
        uncarried: {
          name: string;
          /**
           * What git history says of this `properties:` entry, as `graph` reports it for the same declaration (RFC-0078 §5, RFC-0080 §4). `fit` derives nothing here: it calls the function `graph` calls. Absent, never null, wherever `graph` omits it.
           */
          review?: {
            /**
             * `drafted`, `attested` or `unattested`. A plain string and not an `enum`, for the reason `graph` gives.
             */
            state: string;
            /**
             * The writer's full 40-hex object name, never abbreviated.
             */
            commit: string;
            /**
             * The agents the writer commit names as co-authors, as `graph` reports them. `attested` beside it is a signed commit an agent took part in, and not a review.
             */
            agents?: string[];
          };
        }[];
      }
  )[];
  /**
   * `fit` only. The classes listed, summed: one corpus's row of the table #2130 measured. Under `--class` it is that class alone.
   */
  totals?: {
    classes: number;
    instances: number;
    /**
     * Links between instances, each counted once, on the class that authors it.
     */
    links: number;
    /**
     * Rows under `undeclared`, so a relationship two classes author is two.
     */
    undeclared_relationships: number;
    undeclared_links: number;
    /**
     * `edges:` entries, so a relationship declared at both ends and authored at neither is two: a declaration is what a person would delete.
     */
    unauthored_edges: number;
    uncarried_properties: number;
    /**
     * Classes whose `edge_policy` is `unstated`.
     */
    policy_unstated: number;
  };
  /**
   * `neighbors` only. The class of the node asked about.
   */
  class?: string;
  /**
   * `neighbors` only. The label of the node asked about.
   */
  label?: string;
  /**
   * `neighbors` only. The description of the node asked about, so a client rendering a neighbourhood need not fetch the centre separately.
   */
  description?: string;
  /**
   * `neighbors` only. The node asked about, corpus-relative, or EMPTY when the id matched nothing. An unknown node is an empty report rather than an error: a client asking about the file you happen to have open must not have to know in advance whether it is a corpus node.
   */
  node?: string;
  /**
   * `neighbors` only. The maximum hop count the traversal was allowed — not a per-neighbour distance; see `neighbors[].hops`.
   */
  depth?: number;
  /**
   * `neighbors` only. Which links the walk followed, at every hop. Absent when no `--in`, `--out` or `--rel` was given, and the walk followed every link both ways.
   */
  followed?: {
    /**
     * The one direction followed, or null when both were.
     */
    direction: "out" | "in" | null;
    /**
     * The relationships followed, as asked for. Any one of them is followed. EMPTY means every relationship.
     */
    relationships: string[];
    /**
     * One per relationship asked for that no class declares and no followed link carries. The walk ran anyway.
     */
    diagnostics: {
      level: string;
      /**
       * `undeclared-relationship`, the code `query` gives the same mistake.
       */
      code: string;
      /**
       * The diagnosis in prose, naming the nearest known relationship where one differs by a character.
       */
      message: string;
    }[];
  };
  /**
   * `neighbors` only. Breadth-first over the UNDIRECTED view of the graph, or over the links `followed` names: each reached node once, at its shortest hop distance, carrying the direction of the edge it was reached by. This is the same traversal `serve --mcp`'s `neighbors` tool performs, from the same function — half the interesting connections are inbound, which is why `orphan-in` exists at all.
   */
  neighbors?: {
    /**
     * Corpus-relative.
     */
    node: string;
    class: string;
    label: string;
    description: string;
    relationship: string;
    /**
     * Relative to the node it was reached FROM, which at hops > 1 is not the node asked about.
     */
    direction: "out" | "in";
    /**
     * Distance from the start. Named `hops` and not `depth` because `depth` on this report is the maximum that was asked for, and a field meaning two things in one document is how a consumer reads one as the other. (`serve --mcp` calls it `depth` in its own output; that contract is unchanged.)
     */
    hops: number;
    /**
     * False for an `.ont.yml` target or a broken edge — reached, and not a corpus node. Reported rather than dropped: a neighbourhood that hid them would disagree with the graph it came from.
     */
    is_node: boolean;
  }[];
  /**
   * `rename`: the source, relative to `corpus_dir`, which is `<class>/<name>.yml` for a node and `catalog/<name>.md` for a catalog entry. `query --paths`: the source node's id, or the argument as written when it named no node. `phase start`: the branch the phase begins from.
   */
  from?: string;
  /**
   * `rename`: the destination, relative to `corpus_dir`; may name a different class. A catalog entry stays in the catalog. `query --paths`: the target node's id, or the argument as written when it named no node.
   */
  to?: string;
  /**
   * `rename` and `migrate`. Whether anything was written. False for `--dry-run`, and false whenever `blocked` is non-empty. A client rendering a preview MUST check this before claiming the change happened.
   */
  applied?: boolean;
  /**
   * `rename`: the file move — one entry, or none when blocked. `migrate`: one for each instance a class rename or a restructuring moves, and empty for every other operation.
   */
  moves?: {
    /**
     * Repository-relative.
     */
    file: string;
    /**
     * 1-based. Zero on a `moves` entry, which is about a file rather than a line in one.
     */
    line: number;
    from: string;
    to: string;
  }[];
  /**
   * `rename`: every `target:` rewrite, located — or, for a catalog entry, every edge `source:` rewrite in the spelling its author used (stem or path) and every markdown link under `.yidam/` that resolved to the entry. Covers inbound edges AND the moved node's own outgoing links, which need re-relativizing when it changes class — a same-directory target survives a rename inside one class and breaks the moment the node leaves it. `migrate`: every line the operation rewrites, under the file's path after it.
   */
  edits?: {
    /**
     * Repository-relative.
     */
    file: string;
    /**
     * 1-based. Zero on a `moves` entry, which is about a file rather than a line in one.
     */
    line: number;
    from: string;
    to: string;
  }[];
  /**
   * `rename` gives one object and `migrate` an array of them, one for each instance a class rename moves. The `moved-from:` line written into the moved node, naming the path it left the way a `target:` would, so that `orphan-in`'s uncited age and `due`'s open-question age carry across the move instead of restarting. `file` is the node's new path. `line` is where the line lands: past the end when the node declared none, or the line it replaces, whose value `from` then carries (empty otherwise). Absent from `rename` for a catalog entry and when blocked, and from `migrate` where nothing moved.
   */
  moved_from?:
    | {
        /**
         * Repository-relative.
         */
        file: string;
        line: number;
        from: string;
        to: string;
      }
    | {
        /**
         * Repository-relative.
         */
        file: string;
        line: number;
        from: string;
        to: string;
      }[];
  /**
   * `rename` and `migrate`. Markdown references to a renamed path, a bench set that cannot be read, and each goal whose query a migration affects and does not rewrite. Reported, NEVER rewritten: RFC-0014 scopes the rewrite to the corpus walk, and the difference between 'renamed' and 'renamed and quietly broke the README' is whether anybody was told.
   */
  unhandled?: {
    file: string;
    /**
     * For a goal, the line its `id` is on, and not its query's.
     */
    line: number;
    /**
     * The line of a reference, trimmed. For a goal, or a bench set that cannot be read, a message that says why it was left.
     */
    text: string;
  }[];
  /**
   * `rename` and `migrate`. Why this cannot proceed. Non-empty means NOTHING was touched and the process exits nonzero.
   */
  blocked?: string[];
  /**
   * `rename` and `migrate`. A suggested subject in the closed commit vocabulary. `migrate:` and not `rename:` — RFC-0014's own example uses a verb that is in no list, which `lint --commits` reports and which makes `classify_commit` file an operational commit as Epistemic.
   */
  commit_subject?: string;
  /**
   * `rename` and `migrate`. What to stage before the commit, since neither command stages anything: the paths the `stage:` line of the text report names, relative to `root`. A moved file is here at both its old path and its new one. Past ten files it names their directories instead, and it is `.yidam` where an earlier move was not staged. Each path is as it is on disk, so stage them with `git -C <root> --literal-pathspecs add -A -- <paths>`. If the array is empty, do NOT run `git add`: with no paths that command stages every change in the repository. A path git ignores is omitted, and nothing in the report says so; only the text report lists those. Always present. Empty for a dry run, a refusal, a migration with nothing to do, a corpus in no git repository, and a run whose every written file git ignores.
   */
  to_stage?: string[];
  /**
   * `regen --check` only. REGEN blocks whose committed content is not what their generator produces. Empty when `passed`. Computed by running the same generator list `yidam regen` runs — a check walking its own list would be the third list that command exists to have prevented.
   */
  stale?: {
    /**
     * The file holding the block. As its generator opened it, so it follows how `--root` was spelled: `README.md` from inside the repository, `../other/README.md` from outside it. `unclaimed[].file` is always repository-relative.
     */
    file: string;
    /**
     * The `<command>` in `<!-- REGEN: yidam <command> -->`.
     */
    generator: string;
  }[];
  /**
   * `regen --check` only. REGEN blocks whose command names no generator this binary has, so nothing writes them and `yidam regen` cannot make them current. Empty when `passed`. Read off the tracked markdown rather than off the generator list — a block nothing is pushed into is a block nothing records, which is how a misspelled marker name stayed green (#1062). Only `yidam `-prefixed commands are judged: the marker namespace is open and a derived repository's own binary writes its own blocks.
   */
  unclaimed?: {
    /**
     * Repository-relative path of the file holding the block.
     */
    file: string;
    /**
     * The `<name>` in `<!-- REGEN: yidam <name> -->`, with the `yidam ` stripped.
     */
    generator: string;
  }[];
  /**
   * `index-verify` only. `match` — same vector space. `known-delta` — a DIFFERENT space, within a bound that runtime declared in advance; passes, and is meant to be surfaced rather than swallowed. `mismatch` — beyond every bound, or the wrong shape; degrade to keyword search. `unverifiable` — the index carries no witness, which is every index built before the field existed and is not the consumer's fault.
   */
  verdict?: "match" | "known-delta" | "mismatch" | "unverifiable";
  /**
   * `index-verify` only. The index directory examined.
   */
  index?: string;
  /**
   * `index-verify` only. From the index's `embed.config.json`.
   */
  model_id?: string;
  /**
   * `index-verify` only. The sentence the witness was taken on. Absent when the index carries no witness.
   */
  probe?: string;
  /**
   * `index-verify` only. Largest per-element difference between the provider's embedding and the witness. Absent when nothing was compared — a wrong dimensionality is not drift.
   */
  max_drift?: number;
  /**
   * `index-verify` only. The bound applied, which is the runtime's `known_delta` when one was granted.
   */
  tolerance?: number;
  /**
   * `index-verify` only. The runtime a `known-delta` verdict was granted to. A consumer that does not name itself is held to the strict tolerance — inferring a bound would make the declaration a discount.
   */
  runtime?: string;
  /**
   * `index-verify` only. What is wrong, and what to do about it.
   */
  problems?: string[];
  /**
   * `log` only. Which filter produced this view.
   */
  filter?: "all" | "epistemic" | "operational";
  /**
   * `log` only. Commits in the range BEFORE filtering — a filtered view still reports what it hid.
   */
  total?: number;
  /**
   * `log` only. Epistemic commits in the range, before filtering.
   */
  epistemic?: number;
  /**
   * `log` only. Operational commits in the range, before filtering.
   */
  operational?: number;
  /**
   * `log` only. The commits the filter admitted.
   */
  entries?: {
    hash: string;
    short: string;
    /**
     * How `classify_commit` files a commit, declared once. Total by construction: operational verbs are the explicitly marked case and every other verb is epistemic, which the Dafny spec proves — so this enum is closed and a third member would be a change to that proof, not to a report.
     */
    kind: "epistemic" | "operational";
    /**
     * Leading verb, or empty when the subject carries none.
     */
    verb: string;
    subject: string;
    author: string;
    /**
     * Author date, ISO-8601.
     */
    date: string;
  }[];
  /**
   * `kuten check` only. What this corpus declared its practice is aimed at (RFC-0028), and where its own history disagrees. Advisory by construction: the command exits zero however far a corpus has drifted, so a consumer MUST NOT read a divergence as a gate failure.
   */
  kuten?: {
    /**
     * Whether this repository declares a kuten at all. `false` is a supported state and not a finding — it was all eighteen corpora the layer was measured over.
     */
    held: boolean;
    /**
     * The kuten named by `.yidam/decisions/kuten.yml`.
     */
    name?: string | null;
    /**
     * The revision the decision record names.
     */
    declared_revision?: number | null;
    /**
     * The revision of the profile actually vendored under `.yidam/.vendor/prelude/kuten/`.
     */
    vendored_revision?: number | null;
    /**
     * Whether those two disagree. A comparison across revisions is annotated rather than silently made, on the same rule that refuses a cross-PROTOCOL_VERSION diff.
     */
    revision_skew: boolean;
    /**
     * Why there is nothing to compare, when a kuten is declared and cannot be read.
     */
    unresolved?: string | null;
    /**
     * What the repository's VENDORED prelude could have produced. A metric that prelude could not have produced is reported as `vintage` and never as divergence — a repository whose GRAPH.md has no `phase` verb has not stopped running phases.
     */
    vintage: {
      has_phase_verb: boolean;
      vocabulary_is_closed: boolean;
      /**
       * Whether a vendored GRAPH.md was found at all. False is absence, not age.
       */
      graph_present: boolean;
    };
    /**
     * What this repository's own history and working tree show.
     */
    measurement: {
      /**
       * Commits with an authored subject in the corpus register; git-generated merge subjects are excluded, because nobody chose their verb, and so is every commit whose paths all lie in `[object] paths` (RFC-0062). `commits`, `phase_commits`, `off_vocabulary_commits` and `suffixed_commits` all count this scoped population, which is the one the bands judge. Each unscoped figure is the field plus its `object_only_` twin; with no object declared every twin is 0.
       */
      commits: number;
      phase_commits: number;
      off_vocabulary_commits: number;
      /**
       * How many of `off_vocabulary_commits` are a recognised verb wearing a conventional-commits scope — `phase(a-flat-grant):` rather than a coinage. A STRICT SUBSET, never a second population: every commit counted here is counted there too, and a consumer that subtracts one from the other is performing the suffix-strip GRAPH.md forbids. It exists so a divergence can say which of the two mistakes it found (#673) — one derived repository's 49% was 80 suffixed verbs and 130 genuine coinages, and a reader shown only the share concludes the vocabulary is being ignored rather than misspelled. NOT required, for the reason `open_questions` gives: a CLI released before this field emits a measurement without it, and its output must still validate.
       */
      suffixed_commits?: number;
      /**
       * Authored commits left out of every scoped count because each of their paths lies in `[object] paths`. 0 where no object is declared. Counted apart from the scoped fields so the unscoped reading is always recoverable (RFC-0062 §2.4). NOT required, for the reason `open_questions` gives: a CLI released before this field emits a measurement without it, and its output must still validate.
       */
      object_only_commits?: number;
      /**
       * The phase commits among `object_only_commits`. Counted apart from the scoped fields so the unscoped reading is always recoverable (RFC-0062 §2.4). NOT required, for the reason `open_questions` gives: a CLI released before this field emits a measurement without it, and its output must still validate.
       */
      object_only_phase_commits?: number;
      /**
       * The off-vocabulary commits among `object_only_commits`. Counted apart from the scoped fields so the unscoped reading is always recoverable (RFC-0062 §2.4). NOT required, for the reason `open_questions` gives: a CLI released before this field emits a measurement without it, and its output must still validate.
       */
      object_only_off_vocabulary_commits?: number;
      /**
       * The suffixed commits among `object_only_off_vocabulary_commits`, so `suffixed_commits` stays a subset of `off_vocabulary_commits` on both readings. Counted apart from the scoped fields so the unscoped reading is always recoverable (RFC-0062 §2.4). NOT required, for the reason `open_questions` gives: a CLI released before this field emits a measurement without it, and its output must still validate.
       */
      object_only_suffixed_commits?: number;
      nodes: number;
      /**
       * Null where the corpus has no instance nodes.
       */
      median_node_lines?: number | null;
      /**
       * Instance nodes the corpus currently holds open as questions, by the same predicate `open-questions` reports. NOT required: a CLI released before the question-pressure slot emits a measurement without it, and its output must still validate. Corpus state and deliberately not `open:` commits — two of the six repositories the layer was extracted from have written none while holding open questions in the corpus.
       */
      open_questions?: number;
    };
    /**
     * One entry per claim the kuten makes that this repository can be read against, including the ones that conform: a metric that vanishes when it agrees cannot be told from one that was never read. A slot the profile leaves unpopulated produces no entry. Most entries read a measured value against a declared band, and `declared` is then that band; the `question-pressure` entry reads a declared *kind* instead, so `declared` is the kind's name and `measured` is a count or a reason. Both shapes carry the same `verdict` set, and a consumer keys on `metric` rather than on which shape it is.
     */
    findings: {
      /**
       * The kuten slot the band belongs to.
       */
      slot: string;
      /**
       * Stable identifier; the prose is free to change.
       */
      metric: string;
      /**
       * `divergent` is a question for a person, never a defect. `vintage` means the vendored prelude could not have produced the metric. `unmeasurable` means there was nothing to measure.
       */
      verdict: "conforming" | "divergent" | "vintage" | "unmeasurable";
      /**
       * The band this metric declares, rendered in the SAME unit as `measured` — `12%–27%`, not `0.12–0.27`. The two halves of one comparison came from different renderers until #696, so a row read `declared 0.12–0.27  measured 12%` and the reader had to convert one of them to make the comparison the row is.
       */
      declared: string;
      /**
       * What this repository reads, and on divergence WHICH SIDE it fell on — `11.9% (below 12%)`. The verdict compares an `f64` and this is rounded, so without the relation a divergent row could render a value that reads as inside the band it is being reported outside of — and a consumer parsing this back and re-testing it against `declared` would reach the opposite verdict (#696). Higher precision shrinks that window and cannot close it: any finite precision has a value that rounds onto an endpoint from outside.
       */
      measured: string;
      /**
       * The question a person is asked, where there is one. Absent on a conforming metric.
       */
      question?: string | null;
    }[];
    /**
     * Whether every measured metric is inside its band. NOT an exit code: this command exits zero either way.
     */
    conforming: boolean;
    /**
     * The links between the corpus and the artifact `[object] paths` declares, in both directions (RFC-0028 §6, #577). Relative markdown links only, read over the tracked `.md`, `.rs` and `.ts` files the object globs claim and outside every authorship region — not `cites:`, which no derived corpus writes (Erratum 6). Null where no object is declared, and where the held kuten declares the corpus `projected`, because the projection is then the coupling. Read whether or not a kuten is held. NOT required, for the reason `suffixed_commits` gives: a CLI released before this field emits a report without it, and its output must still validate.
     */
    coupling?: {
      /**
       * The globs `[object] paths` declares, as read.
       */
      object: string[];
      /**
       * The artifact files read: tracked, claimed by a glob, one of `.md`/`.rs`/`.ts`, and outside every authorship region.
       */
      files: number;
      inbound: CouplingLinks;
      outbound: CouplingLinks1;
      nodes: CouplingReach;
      decisions: CouplingReach1;
      catalog: CouplingReach2;
    } | null;
  };
  /**
   * `score` only. One range of commits read against the criteria this corpus's kuten declares, or against the template's own where it holds none (RFC-0028, #286). Advisory by construction: there is no overall number, no verdict and no band, and the command exits zero however it reads — a consumer MUST NOT derive a pass or a failure from any row. A range spanning a kuten revision is refused rather than answered.
   */
  score?: {
    /**
     * The range as the caller wrote it. Always explicit: there is no default, because a default range produces a number about a scope nobody chose.
     */
    range: string;
    /**
     * Full sha of the commit the range starts after.
     */
    base: string;
    /**
     * Full sha of the commit it ends at. The corpus is reconstructed at both, from git objects, never from the working tree.
     */
    tip: string;
    /**
     * Whether the criteria are this corpus's own. `false` means they are the template's, which is every repository today — the same criteria, and a different answer to whose selection they are. True exactly when `source` is `kuten`; a consumer that needs to know WHY the criteria are the template's MUST read `source`, because `false` covers three different situations (#695).
     */
    held: boolean;
    /**
     * Why the criteria are what they are. A closed set, so a consumer branches without matching prose. `kuten`: the range's tip declares one and its profile is vendored. `no-kuten`: neither the tip nor the working tree declares one. `predates-adoption`: the tip declares none and the working tree does — the criteria are correctly the template's because the range is older than the decision, and the repository does hold a kuten. `unreadable-profile`: the tip declares one and no profile is vendored for it, which `kuten check` and `doctor` also report. Only `no-kuten` was ever reported honestly by `held` alone.
     */
    source: "kuten" | "no-kuten" | "predates-adoption" | "unreadable-profile";
    /**
     * The kuten the criteria came from. Non-null exactly when `held` is true; what the range's tip DECLARED is `declared`, which does not have to agree.
     */
    kuten?: string | null;
    /**
     * The revision of the profile the criteria came from, as the record at the TIP of the range names it — read from that commit's tree rather than from the working copy. Non-null exactly when `held` is true: the record used to carry `held: false` beside a revision, which says two contradictory things about one range (#695).
     */
    revision?: number | null;
    /**
     * What the decision record at the range's TIP names, whatever the criteria became. Present alongside the criteria under `source: kuten`, and alone under `source: unreadable-profile` — which is the disagreement stated rather than resolved.
     */
    declared?: {
      name: string;
      revision: number;
    } | null;
    /**
     * The kuten the WORKING TREE declares, where that is not what the range was scored against. The one fact in this report about now rather than about the range, and it is here for the one distinction the range cannot make on its own: a tip that predates an adoption and a corpus that has adopted nothing are the same commit-shaped absence.
     */
    holds_now?: string | null;
    /**
     * Whether the vendored profile the criteria were read from is at another revision than that record names. Annotated, never silently resolved.
     */
    revision_skew: boolean;
    /**
     * Authored, non-merge commits in the range — the same reader and the same merge predicate `lint --commits` uses.
     */
    commits: number;
    /**
     * Corpus instances present at the tip and absent at the base.
     */
    added_nodes: number;
    /**
     * Exactly one per declared criterion, in declaration order — including the ones that could not be read. A criterion that vanished when it had no denominator could not be told from one that was never declared.
     */
    rows: {
      /**
       * The criterion id, as the profile's `rubric.criteria` declares it. A consumer keys on this; the prose may change.
       */
      criterion: string;
      /**
       * What the criterion read. `unmeasurable` is NOT zero: it means there was no denominator, and a consumer that reads it as 0.00 is asserting something the report declined to.
       */
      reading: {
        kind: "measured" | "unmeasurable";
        /**
         * The share, 0.0–1.0. Present only when `kind` is `measured`.
         */
        value?: number;
        /**
         * The reading as a reader is shown it, e.g. `2 of 3 (67%)`. Present only when `kind` is `measured`.
         */
        shown?: string;
        /**
         * Why there was nothing to read. Present only when `kind` is `unmeasurable`.
         */
        why?: string;
      };
      /**
       * The items the reading was drawn from, marked — capped, with a final line saying how many were left out. Non-empty whenever `kind` is `measured`: a number with nothing behind it is a claim nobody can check.
       */
      evidence: string[];
      /**
       * What a reader has to know to read the number correctly — the legibility precondition beside `register`, or the reason `questions` is never a threshold.
       */
      note?: string | null;
    }[];
    /**
     * The judged questions, when `--brief` asked for them. Scored by nothing, and deliberately: each turns on whether an assertion is warranted, and no corpus fact decides it. Empty otherwise.
     */
    questions: string[];
  };
  /**
   * `catalog-fetch`, and `source add`, where it is what `--fetch` did and is otherwise empty. One row per catalog entry the run had something to do about — an entry declaring no `location:`, or only locations nothing can follow, is absent rather than present-and-empty. NOT `entries`, which this contract already gives to `log`'s commits. Two lists per row and they answer different questions: `obtained` is what was followed and cached, `skipped` is a declared address that was not, with the reason. A `kind: address` sitting beside a followable location is in neither — a records office is a real way to hold a source, not a failure, and reporting it as one on every run would train a reader to ignore the list.
   */
  fetched?: {
    /**
     * The catalog entry's file stem.
     */
    entry: string;
    /**
     * One row per location followed. Empty under `--dry-run` is not the empty case — the rows are present with `sha256` blank, because a dry run resolves every address and fetches none.
     */
    obtained: {
      /**
       * Index into the entry's own `location:` list — the same index an artifact record's `from:` carries.
       */
      location: number;
      /**
       * The address as the entry writes it, template slots unfilled.
       */
      declared: string;
      /**
       * What was actually followed: the bound URL, or the resolved path. Equal to `declared` for a plain `url`.
       */
      followed: string;
      /**
       * Content address of the bytes, 64 lowercase hex. Empty under `--dry-run`.
       */
      sha256: string;
      /**
       * Size as fetched. 0 under `--dry-run`.
       */
      bytes: number;
      /**
       * The server's `Content-Type`, parameters stripped. Null where the server said nothing and for every local file — guessing from an extension would put a claim in a committed record that no server made.
       */
      media_type: string | null;
      /**
       * Whether the cache already held these bytes. True is a re-fetch that found no change, and is why the run may write no commit.
       */
      cached: boolean;
      /**
       * Where `vault push` would send it, as prose, from the config's `holds`. NEVER a credential, and never a claim that anything was sent — a fetch ends at the local cache.
       */
      route: string;
      /**
       * `<pack>@<version>` of the source pack that resolved an identifier location (RFC-0048 §5). Absent for every other kind.
       */
      pack?: string;
      /**
       * Requests a scheme's `paginate` made to read the whole answer (#1341). `sha256` is the digest of the pages joined into one document. Absent for every location whose scheme does not page.
       */
      pages?: number;
      /**
       * The `sha256` of the record these bytes read the same as (#2838): the bytes changed, their text did not, and `superseded` does not count them. Written to the new record under the same name. Absent where the bytes were already held, the text changed, or the two could not be compared.
       */
      same_text_as?: string;
    }[];
    /**
     * Declared addresses this run did not follow, each with the reason. The commonest is a `url_template` whose slots nothing bound, and the reason names them so a reader can supply `--bind`.
     */
    skipped: {
      location: number;
      declared: string;
      /**
       * Written for someone reading a terminal, and repairs itself where it can.
       */
      why: string;
    }[];
    /**
     * The commit this run authored, or null when nothing changed. A re-run that finds the same bytes, or a `used-by` already in agreement, writes no commit at all — an empty commit asserting that a fetch happened would be provenance invented rather than recorded. Always an OPERATIONAL verb: `catalog fetch` writes `refresh:`, and the writer checks its own subject against `classify_commit` before it runs, because RFC-0026 confines a run to operational commits and sends every epistemic one to a proposal branch.
     */
    commit: {
      /**
       * Short sha of the commit, as this repository's object count makes it.
       */
      sha: string;
      /**
       * The subject line, leading verb included.
       */
      subject: string;
    } | null;
    /**
     * `catalog-fetch` only, and absent from older producers. Locations whose publisher answered with something other than success (RFC-0048 §5). Recorded as a finding and not retried: a 403 is the publisher's answer, and nothing steps around it. Any row here makes the run exit nonzero; the entry's other locations are still fetched and recorded.
     */
    refused?: {
      location: number;
      declared: string;
      /**
       * The URL asked. NEVER carries a credential, even one the pack sends in the query string.
       */
      followed: string;
      /**
       * The HTTP status.
       */
      status: number;
      why: string;
    }[];
    /**
     * `catalog-fetch --archive` only; empty without it. One row per identifier location whose pack declares `archive = "wayback"`, and with `--archive=url` per `kind: url` location, looked up through the Wayback availability API, which is a read: the run never asks the archive to capture anything.
     */
    archived?: {
      location: number;
      /**
       * The address looked up.
       */
      followed: string;
      /**
       * The date the lookup asked for the capture nearest, `YYYY-MM-DD`: the `retrieved:` of the record holding the bytes the run obtained, or of the location's latest record where the publisher declined (#1366). Null when the run obtained bytes the entry did not hold, or the location has no record, and the archive answered with the capture nearest today.
       */
      asked: string | null;
      /**
       * The nearest successful capture's date, `YYYY-MM-DD`. Null when the archive holds none.
       */
      captured: string | null;
      /**
       * The `wayback:<timestamp>/<url>` location appended to the entry, or null when there was no capture.
       */
      added: string | null;
      /**
       * The digest of the capture's `id_` bytes, read until the added location holds a record of them, and recorded as its artifact in the same commit (#1589) unless the entry already holds the same bytes with no `from:`. Null when there was no capture, or it could not be read.
       */
      sha256: string | null;
      /**
       * Whether the capture's bytes equal the source's: the bytes this run obtained, or the location's latest record where the publisher declined. Null when either digest is unknown, or the source is paginated and its capture is one page. False never fails the run: a PDF source captured as an HTML page differs by design.
       */
      matches: boolean | null;
    }[];
    /**
     * Repo-relative paths of every corpus node citing this entry, when this run recorded a NEW VERSION of it — a digest from a location the entry already held a digest from (#1200), whose text is not the same (#2838). Empty on a first fetch, on a digest from a location nothing held yet, and on a run that recorded nothing. Every citing node rather than a subset, since the version did not exist until this run and nothing can yet have been read against it. `due`'s `superseded` clock carries the list after this report is gone.
     */
    superseded?: string[];
  }[];
  /**
   * `catalog-extract` only. One row per catalog entry recording an artifact with a reading still to take — a PDF with no text reading, an artifact whose source pack declares an `extract` transform it has not been read by (#1318), or a zip with a member its location names under `members:` and no reading of it (#1351); an entry with none is absent. NOT `entries`, which this contract already gives to `log`'s commits. `read` is what was read and recorded, `skipped` is an artifact that was not, with the reason.
   */
  extracted?: {
    /**
     * The catalog entry's file stem.
     */
    entry: string;
    /**
     * One row per artifact or member read. Under `--dry-run` the rows are present with `sha256` and `bytes` null, because a dry run reads nothing.
     */
    read: {
      /**
       * Content address of the PDF read.
       */
      artifact: string;
      /**
       * Content address of the reading, as recorded under the PDF's `text:`. Null under `--dry-run`.
       */
      sha256: string | null;
      /**
       * What took the reading, as its record's `by` says it: the extractor and version, a source pack's transform as `<pack>@<version>/<transform>@sha256:<hash>`, or `unzip` for a member read out of a zip.
       */
      extractor: string;
      /**
       * The file inside the zip this row reads, by its path there (#1351). Absent for a row that reads the whole artifact.
       */
      member?: string;
      /**
       * Size of the reading. Null under `--dry-run`.
       */
      bytes: number | null;
    }[];
    /**
     * Artifacts this run did not read: not in this machine's cache, corrupt there, unreadable by the extractor or transform, read as no text at all (which is what a scanned page gives), or asking for a transform this build does not run.
     */
    skipped: {
      artifact: string;
      /**
       * Written for someone reading a terminal.
       */
      why: string;
    }[];
    /**
     * The `extract:` commit this run authored, or null when nothing was recorded.
     */
    commit: {
      sha: string;
      subject: string;
    } | null;
  }[];
  /**
   * `cycle` only. What this repository is owed — the same ten clocks `due` reports, read through `due`'s own reader and carrying the same item shape. A consumer MUST NOT render a `due` clock as a fault: a corpus with three expired sources is owed, not unhealthy, and `doctor` is the report that answers whether anything is wrong.
   */
  owed?: {
    /**
     * Stable identifier: `index`, `catalog`, `questions`, `phases`, `superseded`, `asks`, `coverage`, `template`, `dates` or `ontology`.
     */
    id: string;
    /**
     * What the clock measures, in the form a person would ask it.
     */
    question: string;
    /**
     * `due` is not a defect. A corpus with three expired sources is owed, not unhealthy — `doctor` is the report that answers whether anything is wrong. `undeclared` means this corpus set no interval, so the clock can never come due; `declined` means it set none deliberately, having decided against the thing the clock measures, and `record` names where it argued that; `unmeasurable` means it set one and there is nothing to measure against, which is a gap in bookkeeping rather than a stale subject; on `template` alone it may instead mean the origin could not be read, which is a fact about the network the run had. A consumer MUST NOT render `declined` as `undeclared`: the first is a decision and the second is its absence. `unbuildable` is the one state that is a fact about the BINARY rather than about the corpus: the act that would discharge the clock is compiled out of this build, so the clock has no subject here whatever the corpus declared. Only the `index` clock can reach it — `index-build` is behind a feature the released binary does not carry, and every other clock measures something a `reports` build can both read and discharge. It is NOT `due`, and the difference is whether the row can ever change: a clock nothing available to the reader can discharge reads red on every run forever, which is the state two derived repositories met before this one existed (#1061) — one declined the clock to silence it and one wrote a comment into its config explaining the row. Its `remedy` is an install rather than a corpus act, and a consumer MUST NOT count it as owed. A light build holding an index pulled from elsewhere is NOT in this state: reading a `meta.json` needs no feature, so the staleness verdict there is the real one.
     */
    state: "due" | "ok" | "undeclared" | "declined" | "unmeasurable" | "unbuildable";
    /**
     * The declaration that sets this clock's interval, as a reader would write it. Null when this corpus has not set one. The catalog clock reads `[catalog] ttl_days` and each entry's own `ttl_days:`; the coverage clock reads `[[due.coverage]]` and the dates clock `[[due.dates]]`; the rest read `[due]` keys.
     */
    interval?: string | null;
    /**
     * Subjects past the interval. Zero on every state but `due`.
     */
    overdue: number;
    /**
     * What was measured, whether or not an interval applies.
     */
    detail: string;
    /**
     * The command or act that discharges it — or, on an `undeclared` clock, the key that would set it. Null when there is nothing to do, which includes every `declined` clock: nothing discharges a decision not to want the thing.
     */
    remedy?: string | null;
    kind?: ActKind;
    /**
     * The command `remedy` names, as words to execute with the envelope's `root` as the working directory. Present exactly when `kind` is `tool`; a `person` remedy never carries one.
     */
    argv?: string[];
    /**
     * The decision record behind a `declined` clock, repo-relative under `.yidam/decisions/`. Null on every other state. The record is required for a decline to be honoured at all — a `[due.declined]` entry naming a record the repository does not hold leaves the clock in the state it was really in, so a decline cannot rot into a silenced row.
     */
    record?: string | null;
    /**
     * The owed subjects by name, one line each, on a clock whose subjects a person must visit, and only when `due`. On `catalog`, a pinned read whose file changed, as `<pin> — <path> changed in N commits since <rev>`; on `superseded` each line names a node, the entry it cites and how long ago that entry gained its latest version; on `asks`, an ask and the re-pin it stands against; on `coverage`, a member of a declared universe that no instance carries, and the entry that listed it; on `dates`, a node, the property and the date it carries there, and how far that date is from today; on `ontology`, the classes a review reads first, at most five. On every other clock each subject is listed, however many; a text rendering may show fewer. Absent otherwise, which a consumer MUST read as an empty list.
     */
    subjects?: string[];
    /**
     * The nodes resting on one that cites a changed source and not touched since that node was, on the `superseded` clock, only when `due`, and only where the corpus names a relationship in `[due] rests_on`. A row is a candidate for review: that a path reaches a node does not say the node is wrong. Each counts once in `overdue`, beside the lines of `subjects`. Nearest to the source first within an entry. Every row is listed, however many; a text rendering may show fewer. Absent otherwise, which a consumer MUST read as an empty list.
     */
    dependents?: {
      /**
       * Repo-relative path of the owed node: the last of `path`.
       */
      node: string;
      /**
       * The changed source, by its catalog entry's file stem, as the lines of `subjects` name it.
       */
      entry: string;
      /**
       * Days since the commit that recorded the source's new version.
       */
      changed_days: number;
      /**
       * Repo-relative paths from the node citing the source to this one, each resting on the one before it. At least two. The shortest, where several reach it.
       */
      path: string[];
    }[];
    /**
     * The source records past their TTL, each with the nodes citing it, on the `catalog` clock and only when `due`. One row per expired entry, so a clock owed only a changed pin carries none. Ordered most-cited first, then most overdue, then by path. Every row is listed, however many; a text rendering may show fewer, and prints a count where this carries the names. Absent otherwise, which a consumer MUST read as an empty list.
     */
    expired?: {
      /**
       * Repo-relative path of the catalog entry.
       */
      entry: string;
      /**
       * Days past the entry's TTL. Always positive: an entry inside its TTL has no row.
       */
      overdue_days: number;
      /**
       * Repo-relative paths of the corpus instances linking to the entry, sorted: `catalog-audit`'s `cited_by` for the same entry, from the same read. Always present, and empty when nothing cites the entry.
       */
      cited_by: string[];
    }[];
  }[];
  /**
   * `cycle` only. The manifest's steps whose committed receipt does not stand at the tip, read by `yidam run --dry-run`'s planner against the local checkout — owed as surely as a due clock, and the half `due` has no clock for. Empty when the corpus declares no manifest, and empty when the planner refused (see `stale_steps_unread`). NOT SPELLED `stale`, which this schema already gives to `regen --check` as an array of REGEN blocks.
   */
  stale_steps?: {
    /**
     * The capability's name in `.yidam/capabilities.toml`.
     */
    step: string;
    /**
     * `unknown` is a step a stale step earlier in the plan would write the inputs of. Both are owed: `yidam run` invokes the first and then decides the second. `fresh` never appears — a fresh step is not owed.
     */
    freshness: "stale" | "unknown";
    /**
     * The planner's reason, verbatim.
     */
    because: string;
  }[];
  /**
   * `cycle` only. Why the manifest's steps could not be planned — a detached HEAD, or a step this binary cannot invoke — as the planner's own refusal. Null when they were planned AND when there is no manifest: a corpus declaring no capabilities has asked for nothing. A consumer MUST NOT read an empty `stale_steps` beside a non-null value as nothing owed.
   */
  stale_steps_unread?: string | null;
  /**
   * `cycle --since-last` only, and absent unless it was asked: what moved since the last round `cycle --record` kept for this branch. Each half is two lists, what arrived and what left, with no total across them. An empty delta is nothing having moved; a branch with no record has no `since_last` at all, and says so in `since_last_unread`.
   */
  since_last?: {
    /**
     * The full commit the recorded round stood on.
     */
    head: string;
    /**
     * Gating findings by `(gate, check, node)`, accepted or not, as a multiset: a second occurrence of one finding is an arrival.
     */
    findings: {
      arrived: {
        /**
         * `lint` or `graph-check`.
         */
        gate: string;
        check: string;
        node: string;
      }[];
      left: {
        /**
         * `lint` or `graph-check`.
         */
        gate: string;
        check: string;
        node: string;
      }[];
    };
    /**
     * Clock ids newly due, and clock ids discharged.
     */
    due: {
      arrived: string[];
      left: string[];
    };
    /**
     * Step names newly stale, and step names brought current.
     */
    stale_steps: {
      arrived: string[];
      left: string[];
    };
    /**
     * Inquiry refs started, and refs no longer in flight.
     */
    in_flight: {
      arrived: string[];
      left: string[];
    };
    /**
     * Local `propose/*` heads opened, and heads gone.
     */
    proposals: {
      arrived: string[];
      left: string[];
    };
  };
  /**
   * `cycle --since-last` only, and absent unless it was asked: why there is no delta — no round recorded for this branch, or a record this binary cannot read. A consumer MUST NOT read its presence as nothing having moved.
   */
  since_last_unread?: string;
  /**
   * `cycle acts` only. The ledger of acts, newest first: the local `yidam/acts` branch and the remote-tracking one read together. An `undone` act is pipeline information. It makes no claim about the corpus.
   */
  acts?: {
    /**
     * The entry's own format.
     */
    format: number;
    /**
     * When the act was settled, in UTC.
     */
    at: string;
    /**
     * The branch the round was on. Null on a detached HEAD.
     */
    branch: string | null;
    /**
     * The full commit the act was settled on. Null before the first one.
     */
    commit: string | null;
    /**
     * The act, where it is one yidam hands out. Null for any other argv, whose words may hold a secret or somebody's words and are not stored.
     */
    argv: string[] | null;
    /**
     * `kept`: its result stands. `undone`: it ran and its result was taken back. `refused`: it did not run, or changed nothing.
     */
    outcome: "kept" | "undone" | "refused";
    /**
     * One line, as whoever settled the act wrote it. Null only on a kept act that gave none.
     */
    reason: string | null;
    /**
     * The full commit `before` was read on.
     */
    before_commit: string | null;
    /**
     * The gates at the last round recorded on the branch. Null where none was.
     */
    before: {
      lint: {
        /**
         * Every finding the gate counts, those the baseline accepts included.
         */
        findings: number;
        /**
         * What the gate would fail on. Zero is a passing gate.
         */
        failing: number;
      };
      graph_check: {
        /**
         * Every finding the gate counts, those the baseline accepts included.
         */
        findings: number;
        /**
         * What the gate would fail on. Zero is a passing gate.
         */
        failing: number;
      };
    } | null;
    /**
     * The gates when the act was settled. Null where they could not be read.
     */
    after: {
      lint: {
        /**
         * Every finding the gate counts, those the baseline accepts included.
         */
        findings: number;
        /**
         * What the gate would fail on. Zero is a passing gate.
         */
        failing: number;
      };
      graph_check: {
        /**
         * Every finding the gate counts, those the baseline accepts included.
         */
        findings: number;
        /**
         * What the gate would fail on. Zero is a passing gate.
         */
        failing: number;
      };
    } | null;
    /**
     * The checks whose findings changed between the two readings, by count and with no node named. Null where either reading is missing.
     */
    moved:
      | {
          gate: string;
          check: string;
          arrived: number;
          left: number;
        }[]
      | null;
    /**
     * Settled since the last round recorded on this branch in this checkout. Null where none is recorded.
     */
    since_last: boolean | null;
    /**
     * Settled on the commit this checkout stands on.
     */
    at_head: boolean;
    /**
     * The newest entry for its argv, and not kept. Always false where the argv was withheld.
     */
    failed_last: boolean;
  }[];
  /**
   * `cycle acts` only. What the ledger is, beside its entries.
   */
  acts_ledger?: {
    branch: string;
    /**
     * Whether any ledger is in this clone. A consumer MUST NOT read false as nothing having been tried: a single-branch clone holds none.
     */
    present: boolean;
    /**
     * Entries in another format, or damaged. In no other count.
     */
    unread: number;
    /**
     * Entries the remote-tracking branch does not hold.
     */
    unpushed: number;
    /**
     * The push that shares them. The CLI never runs it. Null where there is no remote.
     */
    push: string | null;
  };
  /**
   * `cycle` only. The UNSETTLED inquiry refs — `phases`' own rows, filtered to the state it publishes. A settled phase and a standing position are both absent, and that filter is the point: a list headed "in flight" holding refs that have landed is the conflation `phases` grew a `state` column to undo.
   */
  in_flight?: {
    /**
     * The phase's name, humanized from its ref.
     */
    name: string;
    /**
     * The git ref, local or remote-tracking.
     */
    ref_name: string;
    /**
     * Author of the ref's tip commit, or `unknown`.
     */
    owner: string;
    /**
     * Date of the first commit unique to this ref, or `—` where git could give none. A row with no readable start date is unmeasured, not fresh.
     */
    started: string;
    /**
     * Commits unique to this ref, against the baseline.
     */
    commits: number;
  }[];
  /**
   * `cycle` only. What a gate would fail on TODAY — not everything the corpus was ever forgiven. `lint`'s findings are read through the baseline ratchet, so a corpus carrying accepted findings is not listed as blocked by them: the gate is green over it, and listing them would tell a reader that a repository doing exactly what it agreed to has things to fix. NOT SPELLED `blocked`, which this schema already gives to `rename` as an array of strings with a different meaning — one property name cannot carry two types, which is the defect `rejected.code` was repaired for. The half is still called *blocked* in the text report; this is what the list holds.
   */
  blocking?: {
    /**
     * Which gate says so. A consumer branches on this to know which command repairs it.
     */
    gate: "lint" | "graph-check";
    /**
     * The check or condition, as that gate names it. `lint`'s check id, or `graph` for a graph-check finding.
     */
    check: string;
    /**
     * The node or file, repo-relative, where there is one.
     */
    node?: string | null;
    /**
     * Why it blocks. For `lint` this distinguishes a finding introduced against the baseline, an entry past its expiry, and a stale entry the run no longer reproduces — three different events with three different repairs.
     */
    detail: string;
    /**
     * What discharges it.
     */
    remedy: string;
  }[];
  /**
   * `cycle` only. What to do next, one act per half, ranked BY THE SERVER. No kuten profile declares a phase order — what one declares is a SET of phase types — so a consumer MUST NOT read this as an order the corpus specified. It is an argument the report makes and states, and it is a list to disagree with.
   */
  next?: {
    /**
     * Which half produced the act — what a reader needs in order to argue with the ranking. Deliberately not a severity or a priority number: the ordering is an argument rather than a measurement, and a number would present it as the second thing.
     */
    source: "blocked" | "owed" | "in_flight" | "practice";
    /**
     * The command or act, as a reader would run or perform it. For an owed clock this is `due`'s own remedy verbatim — nine of the ten clocks are discharged by a person, not by a command this binary runs.
     */
    act: string;
    /**
     * The finding, clock or declaration behind it.
     */
    why: string;
    kind?: ActKind;
    /**
     * The act as words to execute, with the envelope's `root` as the working directory — the command does not repeat it. Present exactly when `kind` is `tool`. Every value this binary emits starts `yidam`.
     */
    argv?: string[];
    /**
     * What the act is about: the nodes a gate's findings name, the ref in flight, the steps a run would invoke, the nodes a clock lists. Empty when the act is about the corpus as a whole.
     */
    targets?: string[];
  }[];
  /**
   * `cycle` only. What this corpus declared its work is aimed at, from its kuten. A corpus holding none is the SUPPORTED state and every repository measured so far is in it; `undeclared` is non-null there and says which of three ways this half is short. A consumer MUST NOT render a null `kuten` as a defect.
   */
  practice?: {
    /**
     * The profile this corpus adopted. Null where it holds none.
     */
    kuten?: string | null;
    /**
     * The revision its decision record names. Null where it holds no record.
     */
    revision?: number | null;
    /**
     * The phase types the profile declares — A SET, NOT A SEQUENCE. Nothing declares an order between them, and a consumer that renders this as steps has invented one.
     */
    phase_types: string[];
    /**
     * The kind of question this practice presses toward. It creates pressure and authors nothing.
     */
    question_pressure?: string | null;
    /**
     * Why this half is short, in words. Non-null in three different cases — no decision record, a record naming a profile this repository does not hold, and a record or profile that did not parse — and they are different facts rather than one absence.
     */
    undeclared?: string | null;
  };
  /**
   * `policy check` only. Every decision the compiled rule set answers, and where its rule came from. The set is what `policy eval --decision` and `policy gate` accept, so a caller that named one wrong can correct without a second call — the reason `check_subject` carries the closed vocabulary in the MCP contract.
   */
  decisions?: {
    /**
     * `family/name`, as `--decision` spells it.
     */
    decision: string;
    /**
     * `local` where `.yidam/policy/` overrides the rule, `inherited` where the compiled-in default answers. RFC-0024's premise is that a corpus may override a built-in guard by package name, so which of the two answered is the first thing a reader needs.
     */
    origin: "local" | "inherited";
    /**
     * The overriding file's path, relative to the corpus root. **Null iff `origin` is `inherited`** — a rule nobody overrode has no file to name, and reporting the binary's own path would be a location nobody can open.
     */
    source: string | null;
  }[];
  /**
   * `policy check` only. Rego builtins a committed policy calls that this build does not carry. Empty is the healthy case and is emitted rather than omitted, because absent and empty are the two answers a consumer must not have to tell apart. A non-empty list makes `ok` false.
   */
  disallowed_builtins?: {
    /**
     * The policy package naming the builtin.
     */
    policy: string;
    /**
     * The builtin as called, e.g. `http.send`.
     */
    call: string;
  }[];
  /**
   * `policy check` only. Whether every rule compiled and named only builtins this build carries. **Not a verdict about the repository** — that is `policy gate`'s `allow` — but `check` exits 1 when this is false, in either format. NOT `passed`, which this contract gives one meaning across `graph-check`, `regen --check`, `index-verify` and `doctor`.
   */
  ok?: boolean;
  /**
   * Three commands, two shapes. `policy eval` and `policy gate`: the decision that was asked, echoed as `family/name`, so a verdict read out of a log says which question produced it. `migrate`: the decision record the change belongs to, and absent for an operation that changes no class.
   */
  decision?: string | MigrateDecision;
  /**
   * `policy eval` and `policy gate`. The verdict. `gate` additionally exits nonzero when this is false; `eval` never does — it answers a question rather than enforcing one, which is RFC-0024's division and the reason somebody can ask why a push was refused without reproducing the refusal.
   */
  allow?: boolean;
  /**
   * `policy eval` and `policy gate`. Every deny rule that fired, with its message. Empty when `allow` is true. Always the explained form in JSON, whatever `--explain` says: that flag shapes the text rendering, and a machine reader that had to ask twice for the rule names would be the surface RFC-0024 wrote `eval` to remove.
   */
  deny?: {
    /**
     * The rule that refused. A Rego rule's own name, or `uncommitted-bundle`, which `policy gate` answers itself for a bundle built over uncommitted edits.
     */
    rule: string;
    /**
     * What it says, as the rule wrote it. Carried verbatim — never reworded here.
     */
    msg: string;
  }[];
  /**
   * `policy test` only. Every `test_*` rule in every `*_test.rego`, in the order they ran. A rule evaluating to `Undefined` is reported as a failure and never as a skip: a body that did not hold asserted nothing, and counting that as a pass is how a suite comes to cover less than it claims.
   */
  tests?: {
    /**
     * The test rule, fully qualified.
     */
    rule: string;
    /**
     * Whether it held. Nested, and unrelated to the envelope-level `passed` this contract reserves for a gate verdict.
     */
    passed: boolean;
    /**
     * Why it did not hold. Null on a pass.
     */
    detail: string | null;
    /**
     * The `family/name` decision this test exercises, or null where the rule names none. A decision no test covers is a rule nobody has checked.
     */
    covers: string | null;
    /**
     * Whether `.yidam/policy/` replaced the rule under test. A failure with this true is counted in `changed_by_override` rather than in `failed`: the corpus changed the rule on purpose, and reporting that as a broken test would make every intentional override look like a defect.
     */
    overridden: boolean;
  }[];
  /**
   * `policy test` only. Tests that held. **NOT `passed`**, and the name is the whole of the reason: this contract gives `passed` one meaning — the gate verdict, a boolean — so a count under that name would be one key carrying two types for two commands. It emitted `passed` until #893, which nothing caught because the command emitted no envelope and no golden read it.
   */
  passing?: number;
  /**
   * `policy test` only. Tests that failed against a rule `.yidam/policy/` replaced. A strict subset of the failures and **not** part of `failed`, so the two never double-count: `failed` is what is broken, this is what the corpus changed on purpose.
   */
  changed_by_override?: number;
  /**
   * `count`, `estimate`, `pack` and `query`: the query as it was given, echoed. A number is only readable against the question it answers, and the consumer holding it — a REGEN block, a report on disk — is rarely the caller that chose the argument. `gather`: the query its file declares, in this corpus's own names. Absent from `query --paths`, which takes two nodes and no query.
   */
  query?: string;
  /**
   * `count`, `query` and `estimate`. How many nodes satisfied the query's final step — the whole traversal, not a projected page: `--limit` bounds what is shown and never what is counted. **On `count`, null and never 0 when `rejected` is present.** A query that could not run has not counted zero of anything, and a consumer that cannot tell a diagnosis from a measurement would publish the diagnosis as a figure. `query` and `estimate` print 0 there, so read `rejected` first.
   */
  matched?: number | null;
  /**
   * On `count`, `query`, `estimate` and `pack`, why the query could not run against this corpus, or null when it ran. Present-and-null rather than absent, so a consumer testing for the key cannot read `accepted` off a binary too old to say. `query --between` carries here only a rejection that holds at every commit, and `query --paths` one about its two nodes. On `neighbors`, why the walk was refused, and absent otherwise: a `--rel` no class declares and no followed link carries, where every class's `edge_policy` is `exhaustive`.
   */
  rejected?: {
    /**
     * Which step of the path the rejection is about, zero-based; null for a rejection about the query as a whole rather than one of its steps.
     */
    step?: number | null;
    /**
     * The rejection's stable identifier — `unknown-class`, `parse`, `unlicensed-hop` and the rest. A plain string rather than an enum on purpose: that vocabulary is frozen in `mcp/tools.json`, and a copy here would be a fourth place to forget.
     */
    code: string;
    /**
     * The diagnosis in prose, naming what was wrong and, where the corpus affords one, the nearest name it does declare.
     */
    message: string;
  } | null;
  /**
   * `derive check` only. The `[derive] paths` globs this repository declares, as written. Empty means none are declared: the report is then empty and the command passes, which is every repository before RFC-0045.
   */
  derive_paths?: string[];
  /**
   * `derive check` only. How many span records the `[[derive.records]]` mappings matched (RFC-0063 §3.5). A consumer holds it above zero, which also fails a CLI too old to emit it.
   */
  records?: number;
  /**
   * `derive check` only. One entry per artifact under `[derive] paths`, sorted by path, then one per span record the `[[derive.records]]` mappings matched, and one per pointer that matched nothing in a file. The command fails when any entry carries an `error` finding; an `info` finding never fails it.
   */
  derivations?: {
    /**
     * The artifact, repository-relative. For a span record, the JSON file holding it.
     */
    path: string;
    /**
     * A span record's pointer with its wildcards filled, such as `/models/3/formulation`, or the pointer as written where it matched nothing. Absent for an artifact.
     */
    record?: string;
    /**
     * The artifact's `claim:`, whitespace collapsed, or null where it states none.
     */
    claim: string | null;
    /**
     * The artifact's `reach:` as written — `public`, `attributed` or `internal` when it is one — or null where it declares none.
     */
    reach: string | null;
    /**
     * The weakest standing over every located span. `open` for an artifact citing nothing, because nothing beneath it licenses more. Null when no cited span could be located, so no standing was read.
     */
    tier: "open" | "inference" | "verified" | null;
    /**
     * Each `cites:` entry, in the artifact's order.
     */
    spans: {
      /**
       * The cited node's corpus key, `class/name`.
       */
      node: string | null;
      /**
       * The span as the artifact quotes it.
       */
      span: string | null;
      /**
       * The weakest claim overlapping the span, or `open` where none does. Null when the span could not be located.
       */
      standing: "open" | "inference" | "verified" | null;
    }[];
    findings: {
      /**
       * Stable id, one of the nine `derive-*` findings RFC-0045 §3.5 names.
       */
      check: string;
      /**
       * `error` for every finding but `derive-refusal-candidate`, which is `info` and proposes a `refuses:` declaration a person decides on.
       */
      severity: "error" | "info";
      /**
       * The cited node the finding is about, where it is about one.
       */
      node?: string;
      /**
       * What was found and the repair. Prose, free to change.
       */
      message: string;
    }[];
  }[];
  /**
   * `record --node <id>` only (#2303). Which calls in `.yidam/record/calls.jsonl` returned one node or asked for it by id, and how many may have returned it and cannot be told. It is a lower bound. A consumer MUST NOT read an empty `calls` as a node nobody read.
   */
  node_calls?: {
    /**
     * The one id searched for: `class/name`, or `pkg::class/name` for a dependency's node. A renamed node's other ids are not searched.
     */
    node: string;
    /**
     * Whether the id names a node. `present`: in the corpus or an installed dependency now. `removed`: not now, and this branch's history has it. `unknown`: neither, so likely a mistyped id. `unchecked`: not now, and history could not say, as in a shallow clone or for a dependency's node.
     */
    state: "present" | "removed" | "unknown" | "unchecked";
    /**
     * The last commit that touched the node's file, when `state` is `removed`. Null otherwise.
     */
    last_commit: string | null;
    /**
     * The file searched, always `.yidam/record/calls.jsonl`.
     */
    path: string;
    /**
     * Whether `.yidam/config.toml` declares `[serve] record = true` now.
     */
    declared: boolean;
    /**
     * Whether the file exists. False means nothing was searched.
     */
    present: boolean;
    /**
     * Calls read from the file.
     */
    searched: number;
    /**
     * Lines that were not a JSON object naming a `tool`. They are in no other count.
     */
    unreadable: number;
    /**
     * The calls that returned the node or asked for it, in the order the file holds them.
     */
    calls: {
      /**
       * When the call ran, in seconds since the epoch.
       */
      at: number | null;
      /**
       * The corpus commit the call was answered from.
       */
      commit: string | null;
      tool: string;
      /**
       * `error` is a call that was refused, so it returned nothing of the node.
       */
      outcome: "ok" | "error";
      /**
       * How many rows the whole answer held, where the line says. Zero is an answer that held nothing.
       */
      results: number | null;
    }[];
    /**
     * Answered calls that may have returned the node, where the record cannot say. A call known to be about another node is not counted, and neither is a refused one.
     */
    unmatched: {
      /**
       * Every tool's together.
       */
      calls: number;
      /**
       * One row per tool, most calls first.
       */
      tools: {
        tool: string;
        calls: number;
        /**
         * Why a line of this tool cannot be told, in prose.
         */
        why: string;
      }[];
    };
    /**
     * Calls counted in `.yidam/consumption.json` that this file does not hold. The committed counts name no call, so they are not searched.
     */
    folded_only: {
      /**
       * How many.
       */
      calls: number;
      /**
       * How many times `retrieve` returned the node in them.
       */
      returned: number;
    };
    /**
     * The sentence saying that this is a lower bound. The same in every report.
     */
    note: string;
  };
  /**
   * `record --fold` only (#1018). What one fold counted from `.yidam/record/calls.jsonl` into the tracked `.yidam/consumption.json`, and the `refresh:` commit that holds it. The file is never truncated: `from` and `to` are the bytes this fold counted, and a line past `to` is the next fold's.
   */
  fold?: {
    /**
     * The file folded from, always `.yidam/record/calls.jsonl`.
     */
    record: string;
    /**
     * The tracked file folded into, always `.yidam/consumption.json`.
     */
    path: string;
    /**
     * Calls this fold counted. Zero when there was nothing new.
     */
    calls: number;
    /**
     * Lines this fold counted as unreadable.
     */
    unreadable: number;
    /**
     * The first byte of the file this fold counted.
     */
    from: number;
    /**
     * One past the last byte this fold counted: the end of the last complete line it read. Equal to `from` when nothing was counted.
     */
    to: number;
    /**
     * The `refresh:` commit this fold authored, or null when there was nothing to write. Not null beside zero `calls` when the fold only replaced an older fold's plain digests with keyed ones.
     */
    commit: {
      sha: string;
      subject: string;
    } | null;
    /**
     * Calls counted in the history after this fold, every fold together.
     */
    total: number;
  };
  /**
   * `record` only (#1019). What `serve --mcp` was asked, read from `.yidam/record/calls.jsonl` — the file `[serve] record` makes a server append one line per `tools/call` to. `declared` and `present` are two fields and not one because an absent file and an empty one are different findings: the first says nothing was recorded, the second that a server kept the record and was asked nothing. A consumer MUST NOT read `calls: 0` with `present: false` as a corpus nobody read.
   */
  consumption?: {
    /**
     * Repo-relative path of the record, always `.yidam/record/calls.jsonl`.
     */
    path: string;
    /**
     * Whether `.yidam/config.toml` declares `[serve] record = true` now. A record can be present and undeclared: it is what was kept while the key was set.
     */
    declared: boolean;
    /**
     * Whether the file exists. False means nothing was recorded, which is not a claim that nothing was asked.
     */
    present: boolean;
    /**
     * Lines read as calls. Excludes `unreadable`. Counts the committed fold and the file past it together (#1018).
     */
    calls: number;
    /**
     * How many of `calls` were read from `.yidam/consumption.json`, the tally `record --fold` commits (#1018), rather than from the file. Zero in a corpus that has never folded. With `present: false` and a nonzero value, the file is gone and the history still says what it held.
     */
    folded: number;
    /**
     * Lines that were not a JSON object naming a `tool` — a torn last line from a killed server is the likeliest. Counted rather than dropped, so a record of N calls is never reported as N−1.
     */
    unreadable: number;
    /**
     * Distinct corpus commits the calls answered from.
     */
    commits: number;
    /**
     * Earliest `at` in the record, seconds since the epoch. Null with no timestamped line.
     */
    first_at: number | null;
    /**
     * Latest `at` in the record, seconds since the epoch. Null with no timestamped line.
     */
    last_at: number | null;
    /**
     * Calls that answered with zero rows and were not rejected — a rejection is a caller's error, not a hole in the corpus. A line with no `rejected` key, from an older writer, counts as not rejected.
     */
    empty: number;
    /**
     * Distinct questions among `empty`, by digest: how many questions came back empty, where `empty` counts how many times.
     */
    empty_questions: number;
    /**
     * Calls whose outcome was `error`.
     */
    errors: number;
    /**
     * One row per tool the record names, busiest first, ties by name.
     */
    tools: {
      tool: string;
      /**
       * The MCP contract's tier for the tool. Null for a name the contract does not carry, which is what a mistyped tool name records as.
       */
      tier: string | null;
      calls: number;
      errors: number;
      empty: number;
      /**
       * Calls served degraded. NULL, not zero, for a tool no line reported the key for: a tool with no degraded path and a tool that never degraded are different facts.
       */
      degraded: number | null;
      /**
       * Calls that reported `degraded` at all. `degraded == reported_degraded` with both non-zero is every call served degraded — the corpus has never answered this tool from semantic search.
       */
      reported_degraded: number;
      /**
       * Median latency in milliseconds, the lower middle on an even count. Null with no line carrying `ms`.
       */
      p50_ms: number | null;
    }[];
    /**
     * Tools the MCP contract carries that no line names, in the contract's order. Every tier is listed, including ones this corpus does not back.
     */
    never_called: string[];
    /**
     * Which of this corpus's nodes `retrieve` has returned, from the `node_ids` record lines carry (#1020) — the consumption side of `lint`'s uncited check. NULL when no answered `retrieve` line carries `node_ids`: an older writer recorded a row count, and the complement of a count is not computable. A consumer MUST NOT read null as every node unreached.
     */
    reach: {
      /**
       * This corpus's own nodes at the working tree. A dependency's are not counted.
       */
      nodes: number;
      /**
       * How many of `nodes` some recorded `retrieve` returned.
       */
      returned: number;
      /**
       * `nodes` no recorded `retrieve` returned, sorted by id.
       */
      unreached: string[];
      /**
       * Answered `retrieve` calls whose line names the nodes it returned.
       */
      calls: number;
      /**
       * Answered `retrieve` calls whose line does not, from an older writer. They are in no count here, so a nonzero value means `unreached` may list a node one of them returned.
       */
      unrecorded: number;
    } | null;
  };
  /**
   * Two commands, two shapes. `cluster status`: the corpus slug whose runs are reported, which is the `yidam.dev/corpus` label, and the `CronWorkflow` named `yidam-<corpus>`. `bench`: the shape of the corpus the goals were asked of; absent under `--scaling`, whose rows each carry their own.
   */
  corpus?: string | BenchShape;
  /**
   * `cluster status` only. The corpus's recent runs, newest first, read from the records Argo keeps on each `Workflow` — never from a log. Operational status: nothing here is committed (#1236).
   */
  runs?: {
    /**
     * The `Workflow`'s name. Null for a run Argo has deleted, seen only through its `CronWorkflow`'s last scheduled time.
     */
    workflow: string | null;
    /**
     * Argo's phase for the run, or `unknown`.
     */
    phase: string;
    /**
     * The cron tick the run was created for. Absent for a run created any other way.
     */
    scheduled?: string;
    /**
     * When Argo started the run.
     */
    started?: string;
    /**
     * When Argo finished the run.
     */
    finished?: string;
    /**
     * Why nothing below the run is known: its `Workflow` is gone, or its node status was offloaded.
     */
    unknown?: string;
    admission: {
      /**
       * `not-asked` is a one-shot `Workflow`, which has no `admit` task.
       */
      state: "admitted" | "not-admitted" | "not-asked" | "running" | "unknown";
      /**
       * The admission record's own reason, or why there is none.
       */
      because: string;
      /**
       * The `due` clocks that were owed, by id.
       */
      owed: string[];
      /**
       * The steps whose receipt did not match the tip.
       */
      stale: string[];
      /**
       * The `propose/*` branches open when admission ran.
       */
      open_proposals?: number;
      /**
       * `[cluster] max_open_proposals`, when declared.
       */
      max_open_proposals?: number;
    };
    /**
     * In the order the workflow runs them.
     */
    steps: {
      /**
       * The capability.
       */
      step: string;
      /**
       * What became of it. `landed` is an operational commit on the branch and `proposed` an epistemic one on `propose/*`; `fresh` and `unchanged` landed nothing because there was nothing to land; `refused` is the lander declining, with its reason; `failed` is a pod that failed without a record; `unknown` is a node whose record is missing, never a guess.
       */
      outcome:
        | "landed"
        | "proposed"
        | "fresh"
        | "unchanged"
        | "refused"
        | "failed"
        | "running"
        | "not-reached"
        | "unknown";
      /**
       * The ref the commit landed on, `main` or `propose/<pin>`.
       */
      target?: string;
      /**
       * The sha that landed. Absent when the ref already held the result.
       */
      commit?: string;
      /**
       * For a proposal, whether its branch is still on the remote. Absent when the refs were not read.
       */
      still_open?: boolean;
      /**
       * The lander's refusal, or what is missing for an outcome that is `failed` or `unknown`.
       */
      reason?: string;
    }[];
    gathers: {
      /**
       * The gather, by name.
       */
      gather: string;
      /**
       * The gather's landing, as its step record names it: `gather/<name>`.
       */
      step?: string;
      /**
       * What became of it, as `steps[].outcome` says it. A gather lands on `propose/*` and has no receipt to be fresh against, so `landed` and `fresh` are a step's alone.
       */
      outcome:
        "proposed" | "unchanged" | "refused" | "failed" | "running" | "not-reached" | "unknown";
      /**
       * The ref the commit landed on, `main` or `propose/<pin>`.
       */
      target?: string;
      /**
       * The sha that landed. Absent when the ref already held the result.
       */
      commit?: string;
      /**
       * For a proposal, whether its branch is still on the remote. Absent when the refs were not read.
       */
      still_open?: boolean;
      /**
       * The lander's refusal, or what is missing for an outcome that is `failed` or `unknown`.
       */
      reason?: string;
      /**
       * Every peer the survey decided on or an asker answered for, by name.
       */
      peers: {
        /**
         * The peer package.
         */
        peer: string;
        /**
         * `gather`'s own outcome word, or `unknown` for an asker that left no record.
         */
        outcome: string;
        /**
         * Why, when the survey or the missing record gives one.
         */
        reason?: string;
      }[];
    }[];
  }[];
  /**
   * `cluster status` only. The branch and the proposal branches on the remote, by `ls-remote`. Null when no `--remote` was given and `[cluster] remote` is unset.
   */
  refs?: {
    /**
     * The remote read.
     */
    remote: string;
    /**
     * The branch runs land on.
     */
    branch: string;
    /**
     * The branch's tip. Null when it is not on the remote or the remote could not be read.
     */
    tip: string | null;
    /**
     * Every `propose/*` branch, without `refs/heads/`.
     */
    proposals: string[];
    /**
     * Why the remote could not be read. The runs are reported regardless.
     */
    unread?: string;
  } | null;
  /**
   * `source check` only. Every source pack the repository holds, authored packs first, each sorted by name (RFC-0048). A vendored pack an authored one of the same name replaces is listed, with `shadowed`, and is not enabled.
   */
  packs?: {
    /**
     * The pack's directory name.
     */
    name: string;
    /**
     * `[pack].version` as written. Null when the manifest did not parse.
     */
    version: string | null;
    /**
     * `authored` is under `.yidam/sources/`; `vendored` is under `.yidam/.vendor/sources/`, copied by `yidam-vendor-update` from a `prelude_sources` pin.
     */
    origin: "authored" | "vendored";
    /**
     * The pack directory, relative to the repository root.
     */
    path: string;
    /**
     * The schemes the manifest declares, sorted. Empty when it did not parse.
     */
    schemes: string[];
    /**
     * Entries in the manifest's `[fixtures]` table.
     */
    fixtures: number;
    /**
     * A vendored pack an authored pack of the same name replaces.
     */
    shadowed: boolean;
  }[];
  /**
   * `source check` only. What is wrong with a pack or a `prelude_sources` pin. Not `findings`, which is `check-diff`'s shape. Any `error` fails the check; `passed` is the verdict, and a consumer MUST NOT recompute it from this list.
   */
  pack_findings?: {
    /**
     * `error` fails the check. `info` does not, and is said for a vendored pack an authored one shadows. Never `warn`.
     */
    severity: "error" | "info";
    /**
     * The pack, or the pin, the finding is about.
     */
    pack: string;
    /**
     * The file to open, relative to the repository root.
     */
    path: string;
    message: string;
  }[];
  /**
   * `source list` only. Whether this build runs a pack's `describe` and `extract`, which needs the `source-transforms` feature.
   */
  transforms_run?: boolean;
  /**
   * `source list` only. Every enabled source pack, authored packs first, each sorted by name (RFC-0048). A shadowed vendored pack, or one whose manifest does not parse, is not enabled and not here. Not `packs`, which is `source check`'s list of every pack held.
   */
  source_packs?: {
    /**
     * The pack's directory name.
     */
    name: string;
    /**
     * `[pack].version`.
     */
    version: string;
    /**
     * As in `packs[].origin`.
     */
    origin: "authored" | "vendored";
    /**
     * The pack directory, relative to the repository root.
     */
    path: string;
    /**
     * `[pack].description`.
     */
    description: string | null;
    /**
     * Each scheme the pack declares, sorted.
     */
    schemes: {
      scheme: string;
      /**
       * The catalog `type:` an entry of this scheme is written with.
       */
      type: string;
      /**
       * Whether the scheme names a `describe` transform.
       */
      describe: boolean;
      /**
       * Whether the scheme names an `extract` transform.
       */
      extract: boolean;
      /**
       * The schemes its `then` leads to.
       */
      then: string[];
    }[];
    /**
     * The scheme `[search]` answers in, or null when the pack declares no search.
     */
    search: string | null;
    /**
     * `[licence]`: the terms the publisher states for everything the pack reads, and the statement it asks a reuser to include (#1682). Null when the pack states none, which says nothing about the terms: they are then on each record. Informational: nothing reads it to decide what may be pushed or published. NOT required: a CLI released before this field emits a report without it.
     */
    licence?: {
      /**
       * The licence's name as the publisher writes it.
       */
      name: string;
      /**
       * Its SPDX identifier, such as `OGL-UK-3.0`.
       */
      id: string;
      /**
       * Where the licence's text is published.
       */
      url: string;
      /**
       * The statement a reuser is asked to include, verbatim.
       */
      attribution: string;
      /**
       * What the licence does not cover, in the publisher's words. Absent when it names nothing.
       */
      exclusions?: string[];
    } | null;
    /**
     * What the pack's `[transport]` asks of the environment, and whether the environment has it. Never a value.
     */
    needs: {
      /**
       * `[transport] contact`. A pack that requires one is not asked without `YIDAM_CONTACT`.
       */
      contact: "required" | "optional";
      /**
       * Whether `YIDAM_CONTACT` is set and not blank.
       */
      contact_set: boolean;
      /**
       * Each `[transport] auth` variable.
       */
      auth: {
        /**
         * The variable's name.
         */
        var: string;
        /**
         * Whether it is set and not blank. Its value is never reported.
         */
        set: boolean;
      }[];
      /**
       * `[transport] blocked`: why the pack says its publisher cannot be asked at all.
       */
      blocked: string | null;
    };
    /**
     * Whether every need is met, so a request to the publisher would be made here.
     */
    ready: boolean;
  }[];
  /**
   * `source list` only. Pack directories whose manifest does not parse, and so are not enabled. `source check` says why.
   */
  unreadable_packs?: string[];
  /**
   * `source search` only. What a pack's `[search]` endpoint answered. Nothing is written.
   */
  search?: {
    pack: string;
    /**
     * The query as given.
     */
    query: string;
    /**
     * The scheme every candidate's identifier is in.
     */
    scheme: string;
    /**
     * The template with `{query}` percent-encoded and `{limit}` bound. Asked only when `answered` is `network`.
     */
    url: string;
    /**
     * `fixture` under `--offline`: the pack's recorded `[search] fixtures` answered, and nothing was asked.
     */
    answered: "network" | "fixture";
    /**
     * In the order the endpoint answered, at most `--limit`. A result with no value at the `id` path is passed over.
     */
    candidates: {
      /**
       * `scheme:local-id`, the value `source add` takes.
       */
      identifier: string;
      /**
       * The result's title as the publisher wrote it.
       */
      title: string | null;
    }[];
  };
  /**
   * `source add` only. One row per identifier, each a draft catalog entry written `obtained: false`. Every identifier resolves or none is written, so a refusal is an error and not a row.
   */
  drafts?: {
    /**
     * The entry's file stem, and its `name:`.
     */
    entry: string;
    /**
     * `.yidam/catalog/<entry>.md`.
     */
    path: string;
    /**
     * False under `--dry-run`.
     */
    written: boolean;
    /**
     * The `catalog:` commit that wrote the entry. Null under `--dry-run`. Operational: it adds a source anchor and says nothing about what the source holds.
     */
    commit: {
      /**
       * Short sha of the commit.
       */
      sha: string;
      /**
       * `catalog: <entry> from <identifier>`.
       */
      subject: string;
    } | null;
    /**
     * The identifier asked for, trimmed.
     */
    identifier: string;
    /**
     * The pack whose scheme resolved it.
     */
    pack: string;
    /**
     * The identifier first, then each one its `then` chain reached. Each is a `kind: identifier` location of the entry.
     */
    locations: {
      identifier: string;
      /**
       * The address the scheme's template binds it to.
       */
      url: string;
      /**
       * Null for the identifier asked for; otherwise the identifier whose describe named it, and the key.
       */
      via: string | null;
    }[];
    /**
     * What the identifier's `describe` made of its answer, or the pack's templates alone and why.
     */
    draft: {
      /**
       * The source's title. The entry's slug and heading come from it.
       */
      name: string | null;
      /**
       * The catalog `type:`. The scheme's own when the transform names none.
       */
      kind: string | null;
      date: string | null;
      description: string | null;
      /**
       * Further identifiers the answer names, as `[key, value]` pairs a `then.from` of `describe.<key>` reads.
       */
      identifiers: string[][];
      /**
       * The draft fields left empty.
       */
      unfilled: string[];
      /**
       * Why no transform filled them, when none ran.
       */
      why: string | null;
      /**
       * The transform that filled the draft.
       */
      by: string | null;
    };
    /**
     * `[defaults] ttl_days`, which the entry is written with.
     */
    ttl_days: number | null;
    /**
     * Where the describe's answer came from. Null when no describe was asked.
     */
    answered: "network" | "fixture" | null;
    /**
     * Why a `then` was not followed, one line each.
     */
    unfollowed: string[];
  }[];
  /**
   * `source import` only. What a BibTeX or CSL-JSON file made: one draft catalog entry per record that could be drafted, and each record that could not, with why. Every entry is on one `catalog:` commit on a proposal branch; the checkout is not touched. The exit is nonzero when any record is refused.
   */
  import?: {
    /**
     * The file, as the command line named it.
     */
    file: string;
    /**
     * `--from`, or what the file's extension, then its first character, says it is.
     */
    from: "bibtex" | "csl-json";
    /**
     * How many records the file holds: `entries` and `refused` together.
     */
    records: number;
    /**
     * One row per record drafted, in the file's order.
     */
    entries: {
      /**
       * The record's key, as the file spells it.
       */
      key: string;
      /**
       * The entry's file stem and `name:`: the key, as a slug.
       */
      entry: string;
      /**
       * `.yidam/catalog/<entry>.md`.
       */
      path: string;
      /**
       * The catalog type the record's type maps to.
       */
      type: string;
      /**
       * The `doi:` identifier, a `kind: identifier` location. Null when the record has no DOI.
       */
      identifier: string | null;
      /**
       * The pack whose scheme resolved the identifier. Null when there is none, or no enabled pack declares `doi`.
       */
      pack: string | null;
      /**
       * The record's URL, a `kind: url` location. Null when it has none, or it is the DOI's own address.
       */
      url: string | null;
    }[];
    /**
     * One row per record not written, in the file's order.
     */
    refused: {
      key: string;
      /**
       * The line the record starts on. Null for CSL-JSON.
       */
      line: number | null;
      /**
       * Why: no key, no title, DOI or URL, an unmapped type, a key or DOI on two records, a DOI its scheme refuses, or an entry already in the catalog.
       */
      reason: string;
    }[];
    /**
     * `propose/import/<file stem>/<short HEAD>`: where the entries are, or would be under `--dry-run`. Null when no record was drafted.
     */
    branch: string | null;
    /**
     * The `catalog:` commit this run wrote. Null under `--dry-run`, when nothing was drafted, and when the branch already held these entries.
     */
    commit: {
      sha: string;
      /**
       * `catalog: <n> entries from <file name>`.
       */
      subject: string;
    } | null;
    /**
     * The branch already held exactly these entries, so nothing moved.
     */
    unchanged: boolean;
  };
  /**
   * `import notes` only. What a folder of Markdown notes made: one draft node of `class` per note that could be drafted, an `untyped-wikilink` edge per link that resolved, each link that resolved to nothing, and each note that could not be drafted, with why. Every node is on one `migrate:` commit on a proposal branch; the checkout is not touched. The exit is nonzero when any note is refused.
   */
  notes?: {
    /**
     * The folder, as the command line named it.
     */
    dir: string;
    /**
     * `--class`: the class every node is drafted as.
     */
    class: string;
    /**
     * The relationship every edge is written with. No ontology declares it, so `lint` names each edge as one to type.
     */
    relationship: "untyped-wikilink";
    /**
     * How many `.md` notes the folder holds, at any depth: `nodes` and `refused` together.
     */
    found: number;
    /**
     * One row per note drafted, in path order.
     */
    nodes: {
      /**
       * The note, relative to the folder.
       */
      note: string;
      /**
       * The node's file stem: the note's file stem, as a slug.
       */
      node: string;
      /**
       * `.yidam/corpus/<class>/<node>.yml`.
       */
      path: string;
      /**
       * The node's `label:`: the note's file stem, as written.
       */
      label: string;
      /**
       * Each edge's target, as the node's `links:` writes it, in the order the note first links it.
       */
      edges: string[];
      /**
       * The keys of the note's frontmatter. Frontmatter is not carried into the node, so this is what the node leaves behind.
       */
      frontmatter: string[];
    }[];
    /**
     * One row per note not written, in path order.
     */
    refused: {
      /**
       * The note, relative to the folder.
       */
      note: string;
      /**
       * The note's line the reason is about. Null when the reason is about its name or its bytes.
       */
      line: number | null;
      /**
       * Why: a name with no letter or digit, a name two notes or an existing node share, frontmatter that does not parse, an embed, an evidence tag, a link that names more than one node, or text that is not UTF-8.
       */
      reason: string;
    }[];
    /**
     * One row per link that names no note in the import and no node. Its text stays in the body, and it gives no edge.
     */
    dangling: {
      /**
       * The note, relative to the folder.
       */
      note: string;
      /**
       * The note's line the link is on.
       */
      line: number;
      /**
       * The link's target, as the note wrote it.
       */
      link: string;
      /**
       * Why it resolved to nothing: no such note or node, or a note this import refused.
       */
      reason: string;
    }[];
    /**
     * Files under the folder that are not `.md`, relative to it. Not read. A file or folder whose name starts with `.` is not listed.
     */
    skipped: string[];
    /**
     * `propose/import/<folder name>/<short HEAD>`: where the nodes are, or would be under `--dry-run`. Null when no note was drafted.
     */
    branch: string | null;
    /**
     * The `migrate:` commit this run wrote. Null under `--dry-run`, when nothing was drafted, and when the branch already held these nodes.
     */
    commit: {
      sha: string;
      /**
       * `migrate: <n> notes from <folder name> as draft <class> nodes`.
       */
      subject: string;
    } | null;
    /**
     * The branch already held exactly these nodes, so nothing moved.
     */
    unchanged: boolean;
  };
  /**
   * Which shape the report is. `query` has three: `query`, `series` under `--between`, and `paths` under `--paths`. `gather` and `dispatch` each have one, named for the command.
   */
  kind?: ("query" | "series" | "paths") | "gather" | "dispatch";
  /**
   * `query`, `estimate` and `pack`. The corpora the answer is about: `local` for this repository alone, `across` when `query --across` asked its installed dependencies too. Stated rather than left to infer from qualified ids, since a corpus with no dependency answers `across` with the rows a local run gives.
   */
  scope?: ("local" | "across") | "local";
  /**
   * `query`, `estimate` and `pack`. Why the answer is empty. Null when it is not, and null when `rejected` says the query never ran.
   */
  absence?: {
    /**
     * The step where the answer became empty; 0 is the entry.
     */
    step: number;
    /**
     * The reason's stable identifier: `class-unpopulated`, `predicate-unsatisfied`, `no-edge-from-here` and the rest. Frozen in `mcp/tools.json`, as `rejected.code` is.
     */
    code: string;
    message: string;
    /**
     * The denominator the message is about: the instances of an entry step's classes, or the nodes that reached the step before a hop.
     */
    instances: number;
    /**
     * Installed packages that hold what this corpus does not, and could answer with `--across`. Empty when none does.
     */
    elsewhere: string[];
  } | null;
  /**
   * `query`, `estimate` and `pack`. Notes about steps that ran anyway. Never affects the exit status.
   */
  diagnostics?: QueryDiagnostic[];
  cost?: QueryCost;
  /**
   * `query` and `pack`. What a `~` anchor did, or null when the query has none.
   */
  anchor?: {
    /**
     * The step that anchored. Always 0: an anchor is an entry.
     */
    step: number;
    /**
     * The text after `~`.
     */
    text: string;
    /**
     * The most entries each corpus contributes.
     */
    k: number;
    /**
     * What `k` counts, so `entries` can hold more than `k` on a query that spans corpora.
     */
    k_per: "corpus";
    /**
     * Whether the anchor was resolved some other way than by the index asked for.
     */
    degraded: boolean;
    /**
     * Null exactly when `degraded` is false.
     */
    degraded_reason: string | null;
    /**
     * What to do about it. Null exactly when `degraded` is false.
     */
    repair: string | null;
    /**
     * The nodes the walk entered at: this repository's first, then each dependency's, each corpus's best first.
     */
    entries: {
      /**
       * Qualified as `<package>::<id>` when a dependency holds it.
       */
      node: string;
      /**
       * Null for this repository, and the package's name for a dependency.
       */
      origin: string | null;
      score: number;
    }[];
  } | null;
  /**
   * Two commands, two shapes, told apart by their required fields: a step of `query`'s path has `class`, and a step of `run`'s plan has `step`. `query --between` and `--paths` have none.
   */
  steps?: (QueryStep | RunStep)[];
  /**
   * `query` only. The commit `--at` asked about, or null for the working tree.
   */
  at?: {
    /**
     * The revision as given: `HEAD~5`, `v0.2.0`, a sha.
     */
    rev: string;
    commit: string;
    /**
     * The committer's date, ISO-8601.
     */
    date: string;
  } | null;
  /**
   * `query` only. The nodes that satisfied the final step, capped by `--limit`. Empty when `rejected` is present.
   */
  results?: QueryRow[];
  /**
   * `query` only. How many entries of `results`, or under `--paths` of `paths`, came back.
   */
  returned?: number;
  /**
   * `query` only. True when the corpus declares no class, so the class names in the query were not checked.
   */
  unschematised?: boolean;
  /**
   * `query --between` only. One row for each commit in `range` that touched the corpus, oldest first.
   */
  series?: QuerySeriesRow[];
  /**
   * `query --paths` only. The bound the search ran under.
   */
  max_hops?: number;
  /**
   * `query --paths` only. Class paths that run and return the target, fewest hops first, capped by `--limit`.
   */
  paths?: {
    /**
     * The path in the query language, runnable as it is.
     */
    query: string;
    hops: number;
    /**
     * How many chains of nodes within the bound follow this path.
     */
    chains: number;
    /**
     * Up to three of those chains, as node ids from the source to the target.
     */
    evidence: string[][];
    /**
     * How many nodes `query` returns for this path. One near the class's population says something about the ontology and little about the two nodes.
     */
    matched: number;
  }[];
  /**
   * `query --paths` only. Class paths found within the bound, runnable or not.
   */
  found?: number;
  /**
   * `query --paths` only. Class paths past `--limit`. They were not run, so nothing says whether they would.
   */
  unchecked?: number;
  /**
   * `query --paths` only. Whether every simple chain within `max_hops` was enumerated.
   */
  complete?: boolean;
  /**
   * `query --paths` only. Hops on the shortest connection at any depth, or null when the two nodes are not connected.
   */
  nearest?: number | null;
  /**
   * `estimate` only. The `--limit` every entry of `projections` was priced at. The pack ignores it.
   */
  limit?: number;
  /**
   * `estimate` only. What `query` would cost its caller, once for each of several `--select`s, cheapest first.
   */
  projections?: {
    /**
     * The `--select` it priced.
     */
    select: string;
    /**
     * Rows that would come back: `matched`, capped at `limit`.
     */
    rows: number;
    /**
     * The exact serialized length of those rows.
     */
    chars: number;
    tokens: number;
    /**
     * Whether it fits `budget`. Null when no budget was given.
     */
    fits: boolean | null;
  }[];
  /**
   * `estimate` only. What `pack` would run to over the same query, with no budget.
   */
  pack?: {
    /**
     * The whole match set: a pack has no `--limit`.
     */
    nodes: number;
    chars: number;
    tokens: number;
    /**
     * Whether it fits `budget`. Null when no budget was given.
     */
    fits: boolean | null;
  };
  /**
   * `estimate` only. How every `tokens` in this report was computed.
   */
  basis?: string;
  /**
   * Two shapes. An integer in `bench`, the token budget its flat arm was given, and in `estimate`, the budget each quote was priced against, null when none was given. An object in `pack`.
   */
  budget?: (number | null) | PackBudget;
  /**
   * `pack` only. Nodes the query matched, before any budget. `written` and `omitted` sum to it.
   */
  reachable?: number;
  /**
   * `pack` only. Written nodes whose description was dropped to fit.
   */
  elided?: number;
  /**
   * `pack` only. Reachable nodes with no section at all.
   */
  omitted?: number;
  /**
   * `pack` only. `omitted`, by class name. It says what kind of node was dropped, which the total does not.
   */
  omitted_by_class?: {
    [k: string]: number;
  };
  /**
   * `pack` only. The pack itself, to hand to a model. Its layout is not part of this contract. Empty on a rejection.
   */
  text?: string;
  /**
   * `bench` only. The goal set's own name for the corpus it was written against. Absent under `--scaling`.
   */
  goal_set?: string;
  /**
   * `bench` only. What answered every arm that resolves text. `keyword` only under `--keyword`, and never comparable with an `index` run. Absent under `--scaling`.
   */
  retrieval?: "index" | "keyword";
  /**
   * `bench` only. What the run is worth: `regression-guard` for one corpus and its goal set, `baseline` for `--scaling`. Neither is evidence for the claim measured. Absent under `--write`.
   */
  standing?: "regression-guard" | "baseline";
  /**
   * `bench` only. Why it is worth that.
   */
  standing_reason?: string;
  /**
   * `bench` only. Each goal, and what every arm did with it. Absent under `--scaling`.
   */
  goals?: {
    id: string;
    question: string;
    /**
     * As the goal set writes it. An open vocabulary.
     */
    kind: string;
    /**
     * The path length the goal set declares, or null where no path expresses the goal.
     */
    hops: number | null;
    /**
     * The goal set's own argument for the goal.
     */
    why: string;
    /**
     * The node ids that answer it.
     */
    expect: string[];
    /**
     * Those of `expect` the corpus does not have. No arm can return one, so each lowers every arm's recall. Empty where the corpus has them all.
     */
    expect_missing: string[];
    /**
     * The absence code a negative goal expects, or null on a goal with an answer.
     */
    expect_absent: string | null;
    counts_toward_ratio: boolean;
    /**
     * The goal set's own note that the goal was not registered beforehand, or null.
     */
    added_after: string | null;
    flat: BenchFlatArm;
    full_scan: BenchArm;
    anchored: BenchAnchoredArm;
  }[];
  /**
   * Two commands, two shapes. `migrate`: one line naming the change. `bench`: the means over the goals; absent under `--scaling`.
   */
  summary?: string | BenchSummary;
  /**
   * `bench --scaling` only. The parameters the synthetic corpora were generated from.
   */
  config?: {
    version: number;
    /**
     * Where the parameters came from.
     */
    source: string;
    mean_out_degree: number;
    node_chars: number;
    class_shares: number[];
    sizes: number[];
    goals_per_size: number;
    max_hops: number;
    seed: number;
  };
  /**
   * `bench --scaling` only. Why the flat arm is not in `rows`.
   */
  flat_excluded_because?: string;
  /**
   * `bench --scaling` only. One row for each corpus size.
   */
  rows?: {
    corpus: BenchShape;
    goals: number;
    /**
     * Mean size of an expected answer.
     */
    mean_expected: number;
    /**
     * Mean length of a generated path.
     */
    mean_hops: number;
    full_scan: BenchArm;
    focused_scan: BenchArm;
    anchored: BenchArm;
  }[];
  /**
   * `bench --scaling --write` only. The mean number of edges a generated node declares.
   */
  mean_out_degree?: number;
  /**
   * `bench --scaling --write` only. The seed every corpus was generated from.
   */
  seed?: number;
  /**
   * `bench --scaling --write` only. The corpora written, each with the arguments to measure a command over it.
   */
  corpora?: {
    /**
     * What the corpus is for: `table`, `schema`, `size`, `history`, `check` or `journey`.
     */
    set: string;
    name: string;
    nodes: number;
    classes: number;
    /**
     * Edges a class may declare. It declares those its nodes use.
     */
    edges_per_class: number;
    relationships: number;
    sources: number;
    /**
     * The least a node file holds.
     */
    node_chars: number;
    commits: number;
    /**
     * The directory it was written to.
     */
    dir: string;
    edges: number;
    mean_node_chars: number;
    /**
     * A one-hop query to measure `query` with.
     */
    query: string;
    /**
     * How many nodes that query must return.
     */
    query_results: number;
    /**
     * A node to measure `show` with.
     */
    node: string;
  }[];
  /**
   * `cohort` only. How many of the paths given were read as derived repositories.
   */
  read?: number;
  /**
   * `cohort` only. One row for each repository read.
   */
  members?: {
    /**
     * `A`, `B` and on, by length of history. Never a name.
     */
    letter: string;
    /**
     * The path as given. Only with `--paths`, and absent otherwise.
     */
    path?: string;
    /**
     * Authored commits: the maturity every other figure is read against.
     */
    authored: number;
    nodes: number;
    open_questions: number;
    /**
     * What the member's own prelude can be held to.
     */
    vintage: {
      /**
       * Whether the vendored vocabulary carries the `phase` verb.
       */
      has_phase_verb: boolean;
      /**
       * Whether the vendored vocabulary says it is closed.
       */
      vocabulary_is_closed: boolean;
      /**
       * Whether a vendored `GRAPH.md` was found.
       */
      graph_present: boolean;
    };
    /**
     * The ends of its health series, as `replay` reads it. Null when there is none.
     */
    series: {
      rows: number;
      first_date: string;
      first_nodes: number;
      first_orphans: number;
      last_date: string;
      last_nodes: number;
      last_orphans: number;
    } | null;
    /**
     * Two counts at the last corpus commit: classes that behave as they declare, then classes that declare. A measurement and never a verdict.
     *
     * @minItems 2
     * @maxItems 2
     */
    declaring_classes_met: [number, number] | null;
    upstream: {
      /**
       * Commits that cite the template's tracker.
       */
      citing_commits: number;
      /**
       * Distinct issues they cite.
       */
      issues: number;
    };
    /**
     * One for each entry of `norms`.
     */
    readings: {
      norm: string;
      verdict: "conforming" | "divergent" | "vintage" | "unmeasurable";
      /**
       * The count behind the verdict, in the norm's own units.
       */
      evidence: string;
      /**
       * Why git could not be asked. Present only where it failed, and the verdict is then `unmeasurable`.
       */
      unread?: string;
    }[];
  }[];
  /**
   * `cohort` only. Statistics that might not move with a repository's age, fitted from these members and replayed over their histories. A measurement and never a norm.
   */
  accretion?: {
    /**
     * The members whose heads the bands were fitted from, by letter.
     */
    fitted_from: string[];
    /**
     * Members left out of the fit.
     */
    excluded: {
      letter: string;
      reason: string;
    }[];
    /**
     * The youngest and the oldest head, in authored commits: the range each history is read over. Null when none was fitted.
     *
     * @minItems 2
     * @maxItems 2
     */
    ages: [number, number] | null;
    candidates: {
      id: string;
      reads: string;
      /**
       * Each fitted member's value at its head.
       */
      fit: {
        letter: string;
        value: number;
      }[];
      /**
       * Members it could not be measured on at their heads.
       */
      unfitted: string[];
      /**
       * The least and the greatest of `fit`, rounded outward to two places. Null when fewer than two members were fitted.
       *
       * @minItems 2
       * @maxItems 2
       */
      band: [number, number] | null;
      /**
       * Every member's history read back through the band.
       */
      replay: {
        letter: string;
        /**
         * Points in the age range it could be measured at.
         */
        read: number;
        outside: number;
        /**
         * The first point outside the band: authored commits, then the value. Null when there is none.
         *
         * @minItems 2
         * @maxItems 2
         */
        first_exit: [number, number] | null;
        /**
         * Spearman's rank correlation of age and value. Null under three points, or when either is constant.
         */
        rho: number | null;
      }[];
      /**
       * True when no member left the band. Null when there was no band.
       */
      survives: boolean | null;
    }[];
  };
  /**
   * `dispatch`: the question the seats were asked, by the name of its resolution. `gather`: the question its file states.
   */
  question?: string;
  /**
   * `dispatch` only. `independence:` over the seats that ran, as `lint` would derive it from their rows. Null when no seat ran.
   */
  independence?: {
    /**
     * Never `unrecorded`, which a record may say of its seats: a seat whose row leaves a column blank is refused here and does not run.
     */
    value: "distinct-seats" | "shared-configuration";
    because: string;
  } | null;
  /**
   * `dispatch`, `gather`, `run` and `phase run`. Whether `--dry-run` was given, and so nothing was written.
   */
  dry_run?: boolean;
  /**
   * `gather` only. The name of the file under `.yidam/gathers/`.
   */
  gather?: string;
  /**
   * `gather` only. Every peer named or installed, and how asking it went.
   */
  peers?: GatherPeer[];
  /**
   * `gather` only. The citations gathered, from every peer that answered.
   */
  cites?: GatherCite[];
  /**
   * `gather` only. Keys that peers answered differently.
   */
  disagreements?: {
    /**
     * The key the peers answered under.
     */
    key: string;
    /**
     * Every cited answer under that key.
     */
    answers: GatherCite[];
  }[];
  /**
   * `migrate` only. The operation, named as its subcommand is and as its migration record names it.
   */
  operation?:
    | "class-rename"
    | "property-rename"
    | "property-retype"
    | "value-rename"
    | "edge-retarget"
    | "promote"
    | "move-property"
    | "move-edge"
    | "remove-property"
    | "remove-edge"
    | "split"
    | "merge"
    | "retire"
    | "references"
    | "findings"
    | "routes"
    | "scaffold"
    | "locations"
    | "pins"
    | "used-by";
  /**
   * `migrate` only. Repository-relative paths of the files it creates: the nodes a promotion writes and the class it drafts, or a decision record. Absent when it creates none.
   */
  created?: string[];
  /**
   * `migrate` only. What it deletes and writes nowhere else, by the file it came from. Each item is the source text, comments and spelling included. Absent when it deletes nothing.
   */
  removed?: {
    [k: string]: string[];
  };
  /**
   * `migrate move-property --keep` only. Instances that kept their value, and why each had nowhere to send it. Absent when none did.
   */
  kept?: MigrateViolation[];
  /**
   * `migrate references` only. References lifted out of evidence tags. Absent when there are none.
   */
  lifted?: {
    /**
     * Repository-relative.
     */
    node: string;
    /**
     * The line of the tag it came out of.
     */
    line: number;
    /**
     * As written into `references:`.
     */
    reference: string;
    /**
     * Whether the reference was the tag's whole detail, so the tag was cut to its bare standing.
     */
    detail_cleared: boolean;
  }[];
  /**
   * `migrate references` only. How many evidence-tag details name nothing addressable. A count and not a list, because most are correct as they are. Absent when it is 0.
   */
  prose_details?: number;
  /**
   * `migrate findings` only. How many paragraphs an author has reworded past recognition. Absent when it is 0.
   */
  prose_findings?: number;
  /**
   * `migrate routes` only. The reading list it replaces and the block it writes.
   */
  routes?: {
    /**
     * Always `AGENTS.md`.
     */
    file: string;
    /**
     * The first line of the list it replaces, 1-based. 0 when it replaces none.
     */
    line: number;
    /**
     * How many lines that list spans.
     */
    lines: number;
    /**
     * Each bullet replaced, its continuation lines joined to it.
     */
    replaced: string[];
    /**
     * The block, markers included: what is written, or what to paste where it was refused.
     */
    block: string;
    /**
     * The file already carries the block, so there is nothing to do.
     */
    already: boolean;
  };
  /**
   * `migrate scaffold` only. The files it marks, and what goes inside each region.
   */
  scaffold?: {
    files: {
      /**
       * Repository-relative.
       */
      file: string;
      /**
       * It already carries its region.
       */
      already: boolean;
      /**
       * It does not exist.
       */
      absent: boolean;
      /**
       * It holds none of the template's content, so none of it is the re-vendor's.
       */
      owned: boolean;
      /**
       * What goes inside the new region: job names, or headings.
       */
      wrapped: string[];
    }[];
  };
  /**
   * `migrate used-by` only. Names a deleted `used-by` list claimed and nothing cites. Absent when there are none.
   */
  claimed?: {
    /**
     * Repository-relative path of the catalog entry.
     */
    entry: string;
    /**
     * What its deleted list named that does not cite it.
     */
    names: string[];
  }[];
  /**
   * `phase start`, `phase run` and `phase settle`. The phase's slug: the last segment of its ref, and the stem of its record.
   */
  phase?: string;
  /**
   * `phase start`, `phase run` and `phase settle`. The type declared when the phase opened. One of the kuten's where the repository holds one, and free text where it holds none.
   */
  type?: string;
  /**
   * `phase start` only. The `scaffold:` commit that carries the phase record.
   */
  commit?: string;
  /**
   * `phase start` only. The state the phase's inputs were recorded at.
   */
  input?: {
    /**
     * The baseline commit the phase branched from.
     */
    commit: string;
    /**
     * The baseline's name: `main`, `master` or an elector's `ma/<name>`. It is what `phase settle` settles onto. Absent where the phase began on a branch that is not a baseline.
     */
    baseline?: string;
    /**
     * The digest of `.yidam/capabilities.toml` at `commit`, or of nothing where there is none.
     */
    manifest_sha256: string;
    /**
     * The digest of `.yidam/config.toml`, or of nothing where there is none.
     */
    config_sha256: string;
    /**
     * The kuten the repository declared. Absent where it declared none.
     */
    kuten?: string;
    /**
     * That kuten's revision.
     */
    kuten_revision?: number;
  };
  /**
   * `phase run` only. The steps it resolved, in order.
   */
  plan?: string[];
  /**
   * `phase run` only. Steps this invocation recorded, and none that an earlier one had.
   */
  completed?: {
    step: string;
    /**
     * As `run` reports it.
     */
    outcome: "ran" | "skipped";
    /**
     * The commit the step landed. Absent where it changed nothing.
     */
    commit?: string;
  }[];
  /**
   * `phase run` and `phase settle`. Steps of the plan the phase has not got through. In `phase run`, non-empty only under `--dry-run`: a step that fails stops the command with no report.
   */
  remaining?: string[];
  /**
   * `phase run` only. Steps an earlier invocation had recorded, which this one did not start its plan at.
   */
  resumed?: number;
  /**
   * `phase run` only. Steps the manifest declares that this plan leaves out. `[]` when there are none.
   */
  refused?: {
    step: string;
    because: string;
  }[];
  /**
   * `phase run` and `phase settle`. The kuten moved under this phase. Absent where it did not.
   */
  revision_skew?: {
    /**
     * The kuten's revision when the phase opened.
     */
    recorded: number | null;
    /**
     * Its revision now.
     */
    held: number | null;
  };
  /**
   * `phase settle` only. The branch the phase settles onto, which is the one it was opened from: `main`, `master` or an elector's `ma/<name>`.
   */
  baseline?: string;
  /**
   * `phase settle` only. How many commits are on the phase's branch and not on the baseline.
   */
  commits?: number;
  /**
   * `phase settle` only. Repository-relative paths the phase changed against the baseline. Its own record is not one, and neither is a file whose only change is inside its REGEN blocks: `regen.staged` lists what this run refreshed.
   */
  outputs?: string[];
  /**
   * `phase settle` only. Whether the phase has what `PHASES.md` asks for before a merge. It can be true with no `outputs`, where the record holds a step that ran and changed no file.
   */
  ready?: boolean;
  /**
   * `phase settle` only. Every reason the phase is not ready. `[]` exactly when `ready` is true. NOT required: a CLI released before this field does not emit it.
   */
  not_ready?: {
    /**
     * A word to match on. `no-commits`: the branch holds no commit its baseline lacks. `nothing-produced`: `outputs` is empty and no step ran. `steps-remaining`: see `remaining`. `regen-failed`: see `regen.failed`. `blocks-read-uncommitted`: a REGEN block depends on files that are not committed, which `regen.dirty` names where they were found. `blocks-stale-over-edits`: a block is stale, here or on the commit at `HEAD`, and the tracked files in `regen.dirty` differ from `HEAD`. `blocks-stale-after-refresh`: a refresh did not clear `regen.stale`. `blocks-unclaimed`: see `regen.unclaimed`. `blocks-not-checked`: git's directory cannot be written, so the commit could not be checked out and no block was compared.
     */
    reason:
      | "no-commits"
      | "nothing-produced"
      | "steps-remaining"
      | "regen-failed"
      | "blocks-read-uncommitted"
      | "blocks-stale-over-edits"
      | "blocks-stale-after-refresh"
      | "blocks-unclaimed"
      | "blocks-not-checked";
    /**
     * The same, as a sentence for a person. Its wording is free to change.
     */
    because: string;
  }[];
  /**
   * `phase settle` only. Files staged or changed here that are neither the commit's nor a refresh in `regen.staged`. `--merge` refuses while there is one, so this can hold files when `ready` is true. `[]` when there are none, which does not promise that `--merge` succeeds: it also refuses a baseline that has moved on, and one checked out in another worktree. NOT required: a CLI released before this field does not emit it.
   */
  merge_refuses?: {
    /**
     * Repository-relative path.
     */
    file: string;
    /**
     * A word to match on. `staged-change`: staged, and it differs from the commit outside every REGEN block. `staged-block`: staged, and it differs only inside its REGEN blocks, but not as a refresh would. Where `regen.failed` is present, or `not_ready` holds `blocks-not-checked`, nothing was compared, and it can be a refresh. `unstaged-change`: edited and not staged.
     */
    reason: "staged-change" | "staged-block" | "unstaged-change";
    /**
     * How it differs, as a sentence for a person. Its wording is free to change.
     */
    because: string;
  }[];
  /**
   * `phase settle` only. What it did about the REGEN blocks, and what it could not do.
   */
  regen?: {
    /**
     * Every block is current and has a generator, after what this step refreshed. `ready` needs it.
     */
    passed: boolean;
    /**
     * Blocks still stale, stale on the commit where an edit here hides it, or committed with what a file that is not committed says. `not_ready[].reason` tells the cases apart.
     */
    stale: {
      /**
       * The file holding the block. As its generator opened it, so it follows how `--root` was spelled: `README.md` from inside the repository, `../other/README.md` from outside it. `unclaimed[].file` is always repository-relative.
       */
      file: string;
      /**
       * The generator its marker names.
       */
      generator: string;
    }[];
    /**
     * Blocks no generator writes, so no refresh can clear them.
     */
    unclaimed: {
      /**
       * Repository-relative path of the file holding the block.
       */
      file: string;
      /**
       * The generator its marker names.
       */
      generator: string;
    }[];
    /**
     * Files staged and not yet committed whose only difference from `HEAD` is what `regen` writes there. A file staged with any other change is not listed, and `--merge` refuses it.
     */
    staged: string[];
    /**
     * Tracked files that differ from `HEAD`, where a stale block was found over them. Or files no commit holds that change what `regen` writes: each one that does, or all of those that could where no one file does alone. Empty where the file could not be found. Nothing was refreshed.
     */
    dirty: string[];
    /**
     * What a generator said when it refused what it read, so that no block could be compared. `stale`, `staged` and `dirty` are then empty because nothing answered them. Absent where every generator ran.
     */
    failed?: string;
  };
  /**
   * `phase settle` only. Whether the phase built around a gap in the template, and whether it said so. `ready` does not read it.
   */
  upstream?: {
    /**
     * The template's `owner/repo`.
     */
    repository: string;
    /**
     * Files the phase added outside every directory `directories.md` lays out.
     */
    unlaid: string[];
    /**
     * Upstream issues the phase's commits cite, by number.
     */
    cited: number[];
    /**
     * An issue body to file. Absent unless `unlaid` holds something and `cited` nothing.
     */
    draft?: string;
  };
  /**
   * `phase settle --merge` only. What was written. Absent otherwise.
   */
  merged?: {
    /**
     * Always null. The merge carries the refreshed blocks, so no commit comes before it.
     */
    regen: string | null;
    /**
     * The merge commit, now the tip of the baseline.
     */
    merge: string;
    /**
     * The subject it carries.
     */
    subject: string;
    /**
     * Whether the checkout was moved to the baseline.
     */
    switched: boolean;
    /**
     * Whether the phase's branch was deleted.
     */
    deleted: boolean;
  };
  /**
   * `run` only. The step that was asked for, or null where the whole manifest was.
   */
  requested?: string | null;
  /**
   * `run` only. The commit the plan was resolved against, before any step ran.
   */
  input_commit?: string;
  /**
   * `run` only. How many steps were invoked.
   */
  ran?: number;
  /**
   * `run` only. How many steps landed a commit. Fewer than `ran` where a step reproduced what was already there.
   */
  committed?: number;
  /**
   * In `migrate` and `phase start`, a string: the repository-relative path of the record written, which `migrate` leaves empty until it applies. In a `cluster` command, the object it hands to the next pod. That object is not flattened into the envelope, because it has a `format_version` of its own.
   */
  record?:
    | string
    | ClusterPin
    | ClusterStep
    | ClusterColumn
    | ClusterLanding
    | ClusterSweep
    | ClusterAdmission
    | ClusterSurvey
    | ClusterAnswer;
  /**
   * `tonpa split --dry-run` only. What moving the named classes into a new corpus would cross (RFC-0100 §1.1). An edge is a `links:` entry that lands on an instance, as `query` and `graph-check` read one.
   */
  cut?: {
    /**
     * Whether anything was written. Always false: only the dry run is built.
     */
    applied: boolean;
    /**
     * `--as` as given: which side depends on the other.
     */
    as: "dependent" | "dependency";
    /**
     * `--into` as given. Absent where it was not.
     */
    into?: string;
    /**
     * Whether `into` exists already, which a split refuses. Absent with `into`.
     */
    into_exists?: boolean;
    /**
     * The classes named, and their instances.
     */
    moved: {
      /**
       * Instances on this side.
       */
      nodes: number;
      /**
       * One entry for each class on this side, by name. A class with no instance is listed.
       *
       * Items: One class.
       */
      classes: {
        /**
         * The class, as its file stem names it.
         */
        class: string;
        /**
         * Its instances.
         */
        nodes: number;
        /**
         * Crossing edges its instances author.
         */
        leaving: number;
        /**
         * Crossing edges that land on its instances.
         */
        arriving: number;
      }[];
    };
    /**
     * Every other class. A directory of instances with no class file is listed here.
     */
    stays: {
      /**
       * Instances on this side.
       */
      nodes: number;
      /**
       * One entry for each class on this side, by name. A class with no instance is listed.
       *
       * Items: One class.
       */
      classes: {
        /**
         * The class, as its file stem names it.
         */
        class: string;
        /**
         * Its instances.
         */
        nodes: number;
        /**
         * Crossing edges its instances author.
         */
        leaving: number;
        /**
         * Crossing edges that land on its instances.
         */
        arriving: number;
      }[];
    };
    /**
     * Links that land on an instance.
     */
    edges: {
      /**
       * Every such link in the corpus.
       */
      total: number;
      /**
       * Both ends move.
       */
      within_moved: number;
      /**
       * Both ends stay.
       */
      within_stays: number;
      /**
       * One end moves and the other stays.
       */
      crossing: number;
      /**
       * Crossing edges a moved node authors.
       */
      out_of_moved: number;
      /**
       * Crossing edges a staying node authors.
       */
      into_moved: number;
      /**
       * The crossing edges by relationship, in name order.
       *
       * Items: One relationship.
       */
      by_relationship: {
        /**
         * As the link writes it. Empty where a link names none.
         */
        relationship: string;
        /**
         * Authored by a moved node.
         */
        out_of_moved: number;
        /**
         * Authored by a staying node.
         */
        into_moved: number;
      }[];
    };
    /**
     * Catalog entries by which side cites them. A citation is what `catalog-uncited` counts as one.
     */
    sources: {
      /**
       * Entries a moved node and a staying node both cite, repository-relative.
       */
      both: string[];
      /**
       * Entries only moved nodes cite.
       */
      moved_only: string[];
      /**
       * Entries only staying nodes cite.
       */
      stays_only: number;
      /**
       * Entries no node cites.
       */
      uncited: number;
    };
    /**
     * Each class edge declaration whose `target` is a class on the other side.
     *
     * Items: One declaration.
     */
    declarations: {
      /**
       * The class that declares it.
       */
      class: string;
      /**
       * The relationship declared.
       */
      relationship: string;
      /**
       * The class it names.
       */
      target: string;
      /**
       * `out` or `in`, as written. `out` where the declaration writes none.
       */
      direction: string;
      /**
       * The side the declaring class is on.
       */
      side: "moved" | "stays";
    }[];
    /**
     * Files outside the corpus directory that name a moved node. Read as text: a mention is a moved node's `<class>/<name>` with nothing joined to either end, with or without `.yml`.
     */
    names: {
      /**
       * Decision records, `.yidam/decisions/`.
       *
       * Items: One file.
       */
      decisions: {
        /**
         * Repository-relative.
         */
        file: string;
        /**
         * The moved nodes it names, as `<class>/<name>`, each once.
         */
        nodes: string[];
      }[];
      /**
       * Skills, `.yidam/skills/`.
       *
       * Items: One file.
       */
      skills: {
        /**
         * Repository-relative.
         */
        file: string;
        /**
         * The moved nodes it names, as `<class>/<name>`, each once.
         */
        nodes: string[];
      }[];
      /**
       * Bench sets, `.yidam/bench/`.
       *
       * Items: One file.
       */
      questions: {
        /**
         * Repository-relative.
         */
        file: string;
        /**
         * The moved nodes it names, as `<class>/<name>`, each once.
         */
        nodes: string[];
      }[];
      /**
       * Bindings and collations, `.yidam/intersections/`.
       *
       * Items: One file.
       */
      bindings: {
        /**
         * Repository-relative.
         */
        file: string;
        /**
         * The moved nodes it names, as `<class>/<name>`, each once.
         */
        nodes: string[];
        /**
         * The moved classes a `classes` table of the binding names. Absent where it names none.
         */
        classes?: string[];
      }[];
    };
    /**
     * Which side would hold the seams under `as`, and what that costs (RFC-0100 §1.3).
     */
    seams: {
      /**
       * The `--as` this cost is for.
       */
      as: "dependent" | "dependency";
      /**
       * The corpus that would write every seam: `new` under `dependent`, `origin` under `dependency`.
       */
      holder: "new" | "origin";
      /**
       * Crossing edges the holder already authors. Each becomes a seam as written.
       */
      as_written: number;
      /**
       * Crossing edges the other side authors. Each is rewritten from the far end, and the node that wrote it loses the link.
       */
      rewritten: number;
      /**
       * `rewritten` over `edges.crossing`, to four places. 0 where nothing crosses.
       */
      rewritten_share: number;
      /**
       * The same cut under the other `--as`.
       */
      other: {
        /**
         * The `--as` this cost is for.
         */
        as: "dependent" | "dependency";
        /**
         * The corpus that would write every seam: `new` under `dependent`, `origin` under `dependency`.
         */
        holder: "new" | "origin";
        /**
         * Crossing edges the holder already authors. Each becomes a seam as written.
         */
        as_written: number;
        /**
         * Crossing edges the other side authors. Each is rewritten from the far end, and the node that wrote it loses the link.
         */
        rewritten: number;
        /**
         * `rewritten` over `edges.crossing`, to four places. 0 where nothing crosses.
         */
        rewritten_share: number;
      };
    };
  };
  /**
   * `serve --list` only. The per-user directory the announcements were read from (RFC-0104).
   */
  directory?: string;
  /**
   * `serve --list` only. The announced servers that answered `/healthz` as themselves. A program that wants running servers reads this list and nothing else.
   */
  servers?: {
    /**
     * Always `running`: the server answered, and named the instance its file holds.
     */
    state: "running";
    /**
     * The version of the announcement file. A reader lists a newer one as `unread`.
     */
    format: number;
    /**
     * 128 random bits as hex, made for one run of the server and derived from nothing. `/healthz` answers it in the `Yidam-Instance` header.
     */
    instance: string;
    /**
     * The server's process id. Reported, and never used as proof that the server is up.
     */
    pid: number;
    /**
     * When the endpoint began to answer, UTC, as `2026-12-28T14:03:11Z`.
     */
    started: string;
    /**
     * The MCP endpoint, as a URL a program on this machine can connect to.
     */
    endpoint: string;
    /**
     * The address `--bind` asked for. `endpoint` names loopback where this is `0.0.0.0` or `::`.
     */
    bind: string;
    /**
     * The port the server holds.
     */
    port: number;
    /**
     * `none`, `token` or `oauth`: what a caller of the endpoint must present. Never the token, nor anything it can be derived from.
     */
    auth: string;
    /**
     * The release of the binary that is serving.
     */
    version: string;
    /**
     * The MCP contract version that binary speaks.
     */
    contract: string;
    /**
     * The corpora the server serves. One today.
     */
    corpora: {
      /**
       * The checkout served, or null under `--bundle`.
       */
      root: string | null;
      /**
       * The handshake's `corpus.domain`.
       */
      domain: string;
      /**
       * What `--bundle` was given, or null for a checkout.
       */
      bundle: string | null;
    }[];
  }[];
  /**
   * `serve --list` only. Every other announcement file, and what became of it.
   */
  not_running?: {
    /**
     * `stale`: the connection was refused, or the answer named another instance or none, so the server is gone and its file was removed. `unanswered`: no answer in time, so nothing is known and the file was left. `unread`: a newer format or not an announcement, and the file was left.
     */
    state: "stale" | "unanswered" | "unread";
    /**
     * True when this reader removed the file, which it does for a `stale` entry and no other. Absent otherwise.
     */
    removed?: boolean;
    /**
     * The file, for an `unread` entry. Absent otherwise.
     */
    path?: string;
    /**
     * The version of the announcement file. A reader lists a newer one as `unread`.
     */
    format?: number;
    /**
     * 128 random bits as hex, made for one run of the server and derived from nothing. `/healthz` answers it in the `Yidam-Instance` header.
     */
    instance?: string;
    /**
     * The server's process id. Reported, and never used as proof that the server is up.
     */
    pid?: number;
    /**
     * When the endpoint began to answer, UTC, as `2026-12-28T14:03:11Z`.
     */
    started?: string;
    /**
     * The MCP endpoint, as a URL a program on this machine can connect to.
     */
    endpoint?: string;
    /**
     * The address `--bind` asked for. `endpoint` names loopback where this is `0.0.0.0` or `::`.
     */
    bind?: string;
    /**
     * The port the server holds.
     */
    port?: number;
    /**
     * `none`, `token` or `oauth`: what a caller of the endpoint must present. Never the token, nor anything it can be derived from.
     */
    auth?: string;
    /**
     * The release of the binary that is serving.
     */
    version?: string;
    /**
     * The MCP contract version that binary speaks.
     */
    contract?: string;
    /**
     * The corpora the server serves. One today.
     */
    corpora?: {
      /**
       * The checkout served, or null under `--bundle`.
       */
      root: string | null;
      /**
       * The handshake's `corpus.domain`.
       */
      domain: string;
      /**
       * What `--bundle` was given, or null for a checkout.
       */
      bundle: string | null;
    }[];
  }[];
  /**
   * The commit of yidam this repository is pinned to, against what its origin has.
   */
  vendor?: {
    /**
     * The pin as `.yidam.toml` records it.
     */
    pin: {
      /**
       * The repository yidam was vendored from.
       */
      origin: string | null;
      /**
       * The pinned commit.
       */
      commit: string | null;
      /**
       * The date of the pinned commit.
       */
      committed: string | null;
      /**
       * The release at the pinned commit, or null where the pin names none.
       */
      release: string | null;
    };
    /**
     * What the pin was compared with. Null where the origin did not answer.
     */
    against: {
      /**
       * The `--ref` given, else the newest `cli/v*` release, else `HEAD` where the origin has no release.
       */
      ref: string;
      /**
       * The commit it names. Null where only a clone could resolve it and there was none.
       */
      commit: string | null;
    } | null;
    /**
     * Where the ref stands. `up-to-date`: it is the pin. `newer`: it contains the pin. `ahead`: the pin contains it. `diverged`: neither contains the other. `pin-not-held`: the origin lacks the pinned commit. `not-fetched`: the origin answered and could not be cloned. `unreachable`: it did not answer.
     */
    state:
      | "up-to-date"
      | "newer"
      | "ahead"
      | "diverged"
      | "pin-not-held"
      | "not-fetched"
      | "unreachable";
    /**
     * Commits the ref has that the pin does not. Null unless `newer` or `diverged`.
     */
    behind: number | null;
    /**
     * Commits the pin has that the ref does not. Null unless `diverged`.
     */
    left_behind: number | null;
    /**
     * How many days old the pinned commit is. Null unless `newer` or `diverged`.
     */
    pin_days: number | null;
    /**
     * Prelude files that differ between the two. Null unless `newer` or `diverged`.
     */
    prelude_files: number | null;
    /**
     * What the move does to the closed commit vocabulary. Null where it does nothing, or was not compared.
     */
    verbs: {
      /**
       * Verbs the ref has and the pin does not.
       */
      added: string[];
      /**
       * Verbs the pin has and the ref does not.
       */
      removed: string[];
    } | null;
    /**
     * The command that adopts the ref. Null where there is nothing to adopt.
     */
    adopt: string | null;
  };
}
export interface ALintCheck {
  id: CheckId;
  /**
   * `lint` only.
   */
  title: string;
  /**
   * `lint` only. The severity the check is DECLARED at — not necessarily the severity of its findings, which is `violations[].severity` below. A consumer filtering gate-relevant findings on this field drops every escalated one: `missing-property` is declared `warn` and gates the properties a class marked `required: true`, and any corpus-state check can escalate on age. This said 'Only `error` gates, and only `error` is ever baselined' until #650, which contradicted the field 30 lines down and is how the consumers named there came to read the wrong one.
   */
  severity: "error" | "warn" | "info";
  /**
   * `lint` only. Why the check exists.
   */
  rationale: string;
  /**
   * `lint` only. Whether `[lint] escalate_after` can reach this check's findings AT ALL. Escalation needs two things at once — a threshold the corpus declared, and a finding carrying `age` — so a check that dates none of its findings is unreachable by every value of the threshold, and most checks here are. That went unstated until #774, when a derived corpus declined to arm `escalate_after` because the bulk of its findings were a shape no value of it could ever have escalated. Read it here rather than inferring it from `violations[].age`: a check that found nothing emits no violations and is still the kind of check that ages. True does NOT mean anything escalated — that is `violations[].severity` — only that this check is in the population the threshold acts on.
   */
  escalation_eligible: boolean;
  /**
   * `lint` only. Every finding the check raised, including none — a check that vanishes when it passes cannot be told from one that never ran.
   */
  violations: {
    /**
     * The violation's identity, exactly as the baseline compares it. Unaffected by `span`.
     */
    node: string;
    detail: string;
    /**
     * Whether the committed baseline already records this violation. ONLY MEANINGFUL WHEN severity IS error — the baseline records error-severity violations and nothing else, so a warn or info violation is always false here. Read this together with `severity`, never alone.
     */
    in_baseline: boolean;
    /**
     * This violation's effective severity, and the one that decides whether it GATES. Normally the check's, and not always: `Check::severity_of` returns the finding's own override or an age escalation before falling back to the check's level, so `missing-property` is declared `warn` and raises the one property a class marked `required: true` to `error`. Read it here and never from the check — that is also what `in_baseline` above means by 'together with `severity`'. A consumer that reads the check's level renders the one finding whose whole purpose is to gate as advisory: that is what the VS Code extension, the web editor and the LSP each did until #655, undetected because no fixture held a violation whose severity was not its check's. `reports/basic` now does. This field went undeclared until #645 because the contract gate compared only the envelope's top level; a client older than that MAY find it absent, and MUST then fall back to the check's severity, which is what that binary's own gate used.
     */
    severity: "error" | "warn" | "info";
    /**
     * How long a corpus-state finding has held. Present only on the checks that measure it; absent is the normal case and means the finding has no age, not that it is new.
     */
    age?: {
      /**
       * Full sha of the commit at which the condition began, so a consumer can `git show` it.
       */
      first_commit: string;
      /**
       * The `YYYY-MM-DD` of that commit — the same day the text report prints.
       */
      first_day: string;
      /**
       * Corpus-touching commits it has held for, counting the one at HEAD. Commits rather than days, deliberately: a day count is a function of when the report was run, so the same corpus answers differently tomorrow and no consumer can cache or pin it.
       */
      commits: number;
    };
    span?: Span;
    /**
     * The one correct repair, as edits to make together, where the check knows it (#2539). `yidam lint --fix` makes these same edits. Absent on almost every finding, and absence says only that no single edit follows from the tree. Unlike `span` this is exact, so an applier MUST check that the text it is editing is the text this report was computed from.
     *
     * @minItems 1
     */
    fix?: [
      {
        /**
         * The file to edit, relative to `root`.
         */
        path: string;
        /**
         * What to replace. Always within one line.
         */
        range: {
          start: FixPosition;
          end: FixPosition;
        };
        /**
         * The text the range held when the report was computed. An applier that finds anything else there MUST NOT make the edit. Agreement is about the range alone: the rest of the line may still have changed.
         */
        found: string;
        /**
         * The text to put there.
         */
        replacement: string;
      },
      ...{
        /**
         * The file to edit, relative to `root`.
         */
        path: string;
        /**
         * What to replace. Always within one line.
         */
        range: {
          start: FixPosition;
          end: FixPosition;
        };
        /**
         * The text the range held when the report was computed. An applier that finds anything else there MUST NOT make the edit. Agreement is about the range alone: the rest of the line may still have changed.
         */
        found: string;
        /**
         * The text to put there.
         */
        replacement: string;
      }[],
    ];
  }[];
}
/**
 * Best-effort location. Output-only and never part of the violation's identity: a line number in the baseline's comparison would make it churn on every edit above a violation. Absent is a normal outcome — anchor at line 1.
 */
export interface Span {
  line: number;
}
/**
 * One end of a repair's range. The end position is excluded.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "fix_position".
 */
export interface FixPosition {
  /**
   * 1-based, as `span.line` is.
   */
  line: number;
  /**
   * 0-based offset into the line, in UTF-8 bytes. An editor that counts UTF-16 code units converts.
   */
  byte: number;
}
export interface ADoctorCheck {
  id: CheckId;
  /**
   * `doctor` only. The question in the form a person would ask it.
   */
  question: string;
  /**
   * `doctor` only. `declined` is a check whose only open offers this repository declined under `[doctor.declined]`, each against a decision record it holds (RFC-0066): not actionable, and `--strict` does not fail on it. `warn` is actionable and a normal state to be in, and does not affect the exit code without `--strict`; `fail` is wrong now and exits nonzero; `skipped` is not answerable, almost always because the repository check already failed and there is nothing to answer about. A consumer MUST NOT read `skipped` as `ok`. Every question `doctor` asks is reported on both paths, so a `skipped` check is how the answerable set stays the same shape — one check was absent from the unanswerable path rather than skipped on it until #656, and no fixture emitted this value at all, which left renaming it here undetectable.
   */
  verdict: "ok" | "warn" | "fail" | "skipped" | "declined";
  /**
   * `doctor` only. What was actually found.
   */
  detail: string;
  /**
   * `doctor` only. The command or edit that resolves this finding. **Null on `ok` and on `skipped`** — a verdict with no finding has nothing to resolve — and null-iff-actionable is held by construction rather than by agreement: the constructors for those two verdicts take no remedy. It was NOT an invariant until #656, when the prelude and policy checks each named one alongside `verdict: ok`. The text renderer suppressed them and the JSON did not, so the same green check reached a person with nothing to do and a consumer with an action against it. Advice worth reading on a healthy check goes in `detail`, which is rendered on every line — that is where the prelude check's pointer at the one networked command now lives.
   */
  remedy: string | null;
  /**
   * `doctor` only. The upgrade offers this check raises, each with the release that first made it and where it stands (RFC-0066). Absent on a check that carries none. An offer is a convention a release made available, not a defect: `open` warns, `declined` is a decline against a held record, `unhonoured` is a decline whose record is not held and still warns, `adopted` is taken up.
   */
  offers?: {
    /**
     * The offer id — the key `[doctor.declined]` takes, which is not the check id.
     */
    id: string;
    /**
     * The release tag that first made the offer, such as `cli/v0.17.0`.
     */
    since: string;
    state: "open" | "declined" | "unhonoured" | "adopted";
    /**
     * The decision record a decline resolved to, repo-relative. Present only on `declined`.
     */
    record?: string;
  }[];
}
/**
 * `cohort` only. A path given that is not a derived repository.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "cohort_skipped".
 */
export interface CohortSkipped {
  /**
   * The path as given. Only with `--paths`, and absent otherwise.
   */
  path?: string;
  /**
   * Why it is not a derived repository. A path in it is redacted without `--paths`.
   */
  reason: string;
}
/**
 * `query --paths` only. A class path that was found and could not be offered.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "query_withheld".
 */
export interface QueryWithheld {
  /**
   * The path as it would be written. It does not run as it is.
   */
  query: string;
  chains: number;
  /**
   * `rejected.code` when `query` refused the path. Null when it ran and missed the target, which is a defect in the command.
   */
  code: string | null;
  reason: string;
}
/**
 * A best-effort source location, declared once. Output-only wherever it appears and never part of anything's identity: a line number inside a violation's identity would make the baseline churn on every edit above it. Absent is a normal outcome — anchor at line 1.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "span".
 */
export interface Span1 {
  line: number;
}
/**
 * `migrate findings` only. One `propose` paragraph lifted into a record.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "migrate_finding".
 */
export interface MigrateFinding {
  /**
   * Repository-relative path of the node or catalog entry.
   */
  node: string;
  /**
   * The line the paragraph started on.
   */
  line: number;
  /**
   * The check it carried.
   */
  check: string;
  /**
   * The id of the record written.
   */
  id: string;
}
/**
 * `vocabulary --check` only. One subject line checked the way `lint --commits` checks a committed one — but before the commit exists. Absent when `--check` was not given.
 */
export interface AVocabularyCheckSubjectLine {
  /**
   * The first line, trimmed. Only the subject is checked.
   */
  text: string;
  /**
   * Everything before the first `: `, exactly as `classify_commit` reads it. Empty when there is no such separator.
   */
  verb: string;
  /**
   * How `classify_commit` files a commit, declared once. Total by construction: operational verbs are the explicitly marked case and every other verb is epistemic, which the Dafny spec proves — so this enum is closed and a third member would be a change to that proof, not to a report.
   */
  kind: "epistemic" | "operational";
  /**
   * Whether `verb` is in the closed vocabulary. Not the verdict: `violations` is. A subject git wraps — `Revert "…"`, `fixup! …` — has no `verb` of its own and is judged by the subject inside the wrapper, and a generated merge subject or a commit staging only `[object]` paths is not judged at all, so either can read `false` here with no violations.
   */
  recognized: boolean;
  violations: {
    /**
     * `scope-suffix` is separate from `unrecognized-verb` deliberately: it has a known cause and a known double cost, and saying so is the difference between a squiggle that teaches and one that scolds.
     */
    rule: "scope-suffix" | "unrecognized-verb" | "no-verb";
    /**
     * Read from the `unrecognized-verb` lint check rather than restated — all three rules are sub-cases of it. A consumer MUST render at this severity and not escalate: a squiggle stricter than the gate is an editor asserting a verdict nobody agreed to.
     */
    severity: "warn";
    message: string;
  }[];
}
/**
 * `intersect run` only. The corpus the binding reads, and the version it was read at.
 */
export interface AnIntersectSubjectCorpus {
  /**
   * `.` for the repository's own corpus, otherwise the dependency's name.
   */
  corpus: string;
  /**
   * `local` for the repository's own corpus, `unpinned` for a path dependency or for a fetched one with no lock entry, otherwise the locked commit or sha256.
   */
  pin: string;
}
/**
 * `intersect collate` only. The role every seat was read against, and the corpus that carries it. Listed once, since every seat was read through the same files (RFC-0086 §8).
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_collate_template".
 */
export interface IntersectCollateTemplate {
  /**
   * `.` for the host's own corpus, otherwise the dependency's name.
   */
  corpus: string;
  /**
   * The role: `.yidam/roles/<role>/` in the template's corpus.
   */
  role: string;
  /**
   * As a layer's `pin`: `local`, `unpinned`, or the locked commit or sha256.
   */
  pin: string;
  files: IntersectFile[];
}
/**
 * One role file the evaluation read, and its content hash. With the pins, enough to say which bytes the rows were computed from.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_file".
 */
export interface IntersectFile {
  /**
   * Relative to the role's corpus root.
   */
  path: string;
  sha256: string;
}
/**
 * `intersect diff` only. One seat of the binding, read at both commits (RFC-0085 §2): the binding file itself, the subject, and each layer in the binding's order.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_diff_seat".
 */
export interface IntersectDiffSeat {
  seat: "binding" | "subject" | "layer";
  /**
   * A layer's name. Absent for the binding and the subject.
   */
  name?: string;
  /**
   * `.` for the host's own corpus, otherwise the dependency's name. Absent for the binding.
   */
  corpus?: string;
  /**
   * A layer's role. Absent for the binding and the subject.
   */
  role?: string;
  /**
   * Whether the seat differs between the two commits: the binding's bytes; for a local seat the host's corpus, and a local layer's role files with it; for a dependency seat its pin. A pinned path seat whose pin moved is read at each pin. A fetched bundle whose pin moved is refused, so a bundle seat reports none.
   */
  moved: boolean;
  /**
   * A dependency seat's pin at each commit, as each commit's tonpa.lock names it: the locked commit of a pinned path, or the sha256 of a fetched bundle. Absent for a local seat, which is read at the commit itself.
   */
  pin?: {
    base: string;
    head: string;
  };
}
/**
 * `intersect collate` only. One seat of the collation, in the file's order.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_collate_seat".
 */
export interface IntersectCollateSeat {
  /**
   * The seat's `name` in the collation, or its corpus where it gives none. Every other `seat` field in the report is this name.
   */
  seat: string;
  /**
   * `.` for the host's own corpus, otherwise the dependency's name.
   */
  corpus: string;
  /**
   * As a subject's `pin`: `local`, `unpinned`, or the locked commit or sha256. Absent on a seat whose corpus could not be opened.
   */
  pin?: string;
  /**
   * `failed`: the seat could not be read, every cell of it is withheld, and a failure names it.
   */
  status: "read" | "failed";
}
/**
 * `dispatch` only. One seat, and what became of the run asked of it. An optional field is absent where the run did not get that far.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "dispatch_seat".
 */
export interface DispatchSeat {
  seat: string;
  /**
   * The seat's own branch, `ma/<seat>`.
   */
  branch: string;
  /**
   * `proposed`: its position is on a proposal branch. `unchanged`: that branch, or the seat, already holds exactly this. `dry-run`: it ran and nothing was written. `refused`: it was not run. `failed`: it ran, and exited nonzero, wrote outside its declaration, or wrote no position.
   */
  outcome: "proposed" | "unchanged" | "dry-run" | "refused" | "failed";
  /**
   * Why it was refused or failed.
   */
  reason?: string;
  /**
   * The seat's tip the run was read from, abbreviated.
   */
  tip?: string;
  model?: string;
  version?: string;
  /**
   * The digest of the argv and configuration files it ran under.
   */
  config?: string;
  /**
   * `open`, or `revise` where the seat already held a position on the question.
   */
  verb?: string;
  /**
   * Where the position was written, repository-relative.
   */
  position?: string;
  /**
   * The proposal branch, where one was written or already held this.
   */
  proposal?: string;
  commit?: string;
  /**
   * What the elector wrote on stderr, where it wrote anything.
   */
  stderr?: string;
}
/**
 * The rule corpus a binding reads its norms from, through one role. A binding's layers are listed in the order it declares them, which is the report's order and decides nothing else.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_layer".
 */
export interface IntersectLayer {
  /**
   * The layer's `name` in the binding, or its corpus where it gives none. Every other `layer` field in the report is this name.
   */
  name: string;
  /**
   * The layer's dependency name, or `.` for the host's own corpus.
   */
  corpus: string;
  /**
   * The role: `.yidam/roles/<role>/` in the layer.
   */
  role: string;
  /**
   * `local` for the host's own corpus, `unpinned` for a live path dependency, otherwise the locked commit of a pinned path dependency or the locked sha256 of a fetched bundle (RFC-0079 §11).
   */
  pin: string;
  files: IntersectFile[];
}
/**
 * `intersect diff` only. One layer's change, seen through its binding, in the binding's order.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_diff_layer".
 */
export interface IntersectDiffLayer {
  /**
   * The layer's name, as `seats[].name` gives it.
   */
  name: string;
  nodes: IntersectDiffNodes;
  links: IntersectDiffLinks;
  /**
   * Each bound property of a node bound at both commits whose value differs, one row per property. A property the binding does not map is never listed, and nor is a label or a description.
   */
  values: IntersectDiffValue[];
}
/**
 * The subject nodes the layer binds at each commit, joined on identity (RFC-0085 §3): a node is the same node at both when its `class/name` is, or when its `moved-from:` resolves to a node that was at `base` and is not at `head`, and no other node claims it. A node is bound at a commit when its class is one the layer binds there.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_diff_nodes".
 */
export interface IntersectDiffNodes {
  entered: {
    /**
     * `class/name` at `head`.
     */
    node: string;
    /**
     * `added`: no node at `base` is this node. `bound`: it was a node at `base`, of a class the layer did not bind there.
     */
    reason: "added" | "bound";
  }[];
  left: {
    /**
     * `class/name` at `base`.
     */
    node: string;
    /**
     * `removed`: no node at `head` is this node. `unbound`: it is a node at `head`, of a class the layer does not bind there.
     */
    reason: "removed" | "unbound";
  }[];
  /**
   * Items: A node bound at both commits under two paths: a resolved move.
   */
  moved: {
    /**
     * `class/name` at `base`.
     */
    from: string;
    /**
     * `class/name` at `head`.
     */
    to: string;
  }[];
  /**
   * Nodes bound at both commits, the moved ones included.
   */
  carried: number;
  /**
   * Items: A `moved-from:` on a node that entered this layer and pairs nothing. The node is listed under `entered` as well.
   */
  unresolved_moves: {
    /**
     * `class/name` at `head` of the node carrying the line.
     */
    node: string;
    /**
     * The `class/name` the line resolves to.
     */
    moved_from: string;
    /**
     * `not-at-base`: the named node is not at `base`, which a move of two hops inside the range also gives. `still-at-head`: the named node is still at `head`, so this is a copy. `claimed-twice`: another node that entered names it too.
     */
    reason: "not-at-base" | "still-at-head" | "claimed-twice";
  }[];
}
/**
 * The bound links the layer keeps at each commit, joined on identity (RFC-0085 §5). A bound link is over a bound relationship and lands on a bound node, and is written in the role's relationship name and the role's direction. Two links are the same link when their relationship and both ends are the same node, so a link whose only change is a renamed end is not listed.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_diff_links".
 */
export interface IntersectDiffLinks {
  /**
   * Kept at `base` and not at `head`, with both ends named as `base` names them.
   */
  lost: IntersectDiffLinkLost[];
  /**
   * Kept at `head` and not at `base`, with both ends named as `head` names them.
   */
  gained: IntersectDiffLinkGained[];
}
/**
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_diff_link_lost".
 */
export interface IntersectDiffLinkLost {
  /**
   * The role's name for the relationship.
   */
  relationship: string;
  /**
   * `class/name` of the end the role writes the relationship on.
   */
  from: string;
  /**
   * `class/name` of the other end.
   */
  to: string;
  /**
   * `endpoint-left`: an end is no longer bound. `link-removed`: both ends are bound at both commits and the `links:` entry is gone. `relationship-unbound`: the binding no longer binds the relationship.
   */
  reason: "endpoint-left" | "link-removed" | "relationship-unbound";
}
/**
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_diff_link_gained".
 */
export interface IntersectDiffLinkGained {
  /**
   * The role's name for the relationship.
   */
  relationship: string;
  /**
   * `class/name` of the end the role writes the relationship on.
   */
  from: string;
  /**
   * `class/name` of the other end.
   */
  to: string;
  /**
   * `endpoint-entered`: an end is newly bound. `link-added`: both ends are bound at both commits and the `links:` entry is new. `relationship-bound`: the binding now binds the relationship.
   */
  reason: "endpoint-entered" | "link-added" | "relationship-bound";
}
/**
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_diff_value".
 */
export interface IntersectDiffValue {
  /**
   * `class/name` at `head`.
   */
  node: string;
  /**
   * `class/name` at `base`. Present only when the node moved.
   */
  was?: string;
  /**
   * The role's term: `<role class>.<role property>`.
   */
  term: string;
  /**
   * The value at `base`, or null when the node carried none.
   */
  before: {
    [k: string]: unknown;
  };
  /**
   * The value at `head`, or null when the node carries none.
   */
  after: {
    [k: string]: unknown;
  };
}
/**
 * One norm and the subject nodes its translated `selects` returned.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_norm".
 */
export interface IntersectNorm {
  /**
   * The layer's name.
   */
  layer: string;
  norm: string;
  /**
   * `aligned`: every term the query names is bound. `partial`: a predicate property is unbound, so the combinations that need it were dropped and `unasked` names them. `unaligned`: a class or relationship is unbound, so the query was not run and `applies_to` is empty.
   */
  alignment: "aligned" | "partial" | "unaligned";
  /**
   * `partial` only: the subject classes a predicate could not be put to, since the property it names has no binding there. Absent otherwise.
   */
  unasked?: string[];
  /**
   * Subject node ids, sorted. A consumer MUST NOT read an empty list on an `unaligned` norm as the norm selecting nothing.
   */
  applies_to: string[];
  /**
   * The parameters the role declares that this norm holds a value for, sorted by name: what its `measures` script is passed. Written in every build, whether or not this one evaluated the script. Absent when the norm holds none.
   */
  parameters?: IntersectParameter[];
  /**
   * One row per node in `applies_to`, sorted, where the norm names a `judges` module and it obeyed the law. Absent on a norm with no `judges` module, and on one whose module failed: that norm is under `failures`.
   */
  verdicts?: IntersectNormVerdict[];
  /**
   * Sorted by node and then name, where the norm names a `measures` script and it obeyed the law. A selected node the script said nothing of has no row. Absent on a norm with no `measures` script, on one whose script failed (that norm is under `failures`), and on one this binary declined.
   */
  quantities?: IntersectNormQuantity[];
  /**
   * The script's own summary, sorted by name. Absent when it is empty.
   */
  summary?: IntersectSummary[];
  /**
   * Why this binary did not evaluate the norm's `measures` script: it was built without the `calculators-gluon` feature, and the sentence names it. Not a failure, and it changes no exit code. Absent where the script was evaluated. A consumer MUST NOT read a declined norm as one with no quantities.
   */
  declined?: string;
}
/**
 * One parameter a norm holds (RFC-0087 §2): a property its role declares under `[norms.parameters]`, and the number the norm's node holds for it. Its `measures` script reads it on each selected node's signal row, beside `selected`.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_parameter".
 */
export interface IntersectParameter {
  /**
   * The parameter's name, which is also the name of the property on the norm's node.
   */
  name: string;
  /**
   * An integer or a finite decimal. The first version carries numbers only.
   */
  value: number;
}
/**
 * What a norm's `judges` module said of one node the norm selected (RFC-0079 §6).
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_verdict".
 */
export interface IntersectVerdict {
  /**
   * The node id, in the subject's own names.
   */
  node: string;
  /**
   * `violated` is a finding about the subject. It fails a command in one case: `intersect run`, where the binding sets `fail_on_violated` and the verdict is not `preempted_by` another. `violations` then lists it.
   */
  verdict: "satisfied" | "violated" | "undetermined";
}
/**
 * A verdict, or a quantity, the host follows over this one: the `by` side of a `[[precedence]]` entry, judging, or measuring, the same node.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_preemption".
 */
export interface IntersectPreemption {
  /**
   * The `by` side's layer name.
   */
  layer: string;
  /**
   * The `by` side's norm, which also has a verdict on this node, where this row is a verdict, or a quantity, where this row is a quantity.
   */
  norm: string;
  /**
   * The node in the host's own corpus that the entry names as its reason.
   */
  because: string;
}
/**
 * One named quantity a norm's `measures` script gave a node the norm selected (RFC-0079 §7).
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_quantity".
 */
export interface IntersectQuantity {
  /**
   * The node id, in the subject's own names.
   */
  node: string;
  /**
   * The quantity's name. It is the norm's own: it is written under the norm and is not a corpus-wide signal name.
   */
  name: string;
  /**
   * Text, an integer, a number or a flag. A text that named a node is written as that node's id, in the subject's own names.
   */
  value: string | number | boolean;
}
/**
 * One entry of a `measures` script's summary: about the norm's whole selection and no one node.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_summary".
 */
export interface IntersectSummary {
  name: string;
  /**
   * Text, an integer, a number or a flag. A text that named a node is written as that node's id, in the subject's own names.
   */
  value: string | number | boolean;
}
/**
 * `intersect diff` only. One norm's transitions: what it said at `base`, what it says at `head`, joined on identity (RFC-0085 §6). Every row is about one node, named at `head`, or at `base` if it left. A norm that failed at either commit is not listed: its failure is under `failures`.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_diff_norm".
 */
export interface IntersectDiffNorm {
  /**
   * The layer's name.
   */
  layer: string;
  norm: string;
  applies: {
    /**
     * Nodes the norm applies to at `head` and not at `base`. The reason is the `base` side's.
     */
    entered: IntersectDiffApplied[];
    /**
     * Nodes the norm applies to at `base` and not at `head`. The reason is the `head` side's.
     */
    left: IntersectDiffApplied[];
    /**
     * Nodes the norm applies to at both commits, moved nodes included.
     */
    carried: number;
  };
  /**
   * Each node whose verdict differs. Absent where the norm gave verdicts at neither commit.
   */
  verdicts?: {
    node: string;
    /**
     * `class/name` at `base`, for a node that moved. Absent otherwise.
     */
    was?: string;
    /**
     * The verdict at `base`, or null where the norm gave the node none.
     */
    from: "satisfied" | "violated" | "undetermined" | null;
    /**
     * The verdict at `head`, or null where the norm gives the node none.
     */
    to: "satisfied" | "violated" | "undetermined" | null;
    /**
     * Present where `from` or `to` is null: why that side has no verdict.
     */
    reason?: "absent" | "not-selected" | "not-evaluated";
  }[];
  /**
   * The nodes whose verdict is the same at both commits. Present with `verdicts`.
   */
  unchanged?: number;
  /**
   * Each named quantity that differs. Absent where the norm gave quantities at neither commit, which a build without `calculators-gluon` gives.
   */
  quantities?: {
    node: string;
    /**
     * `class/name` at `base`, for a node that moved. Absent otherwise.
     */
    was?: string;
    name: string;
    /**
     * The value at `base`, or null where there is none.
     */
    before: string | number | boolean | null;
    /**
     * The value at `head`, or null where there is none.
     */
    after: string | number | boolean | null;
    /**
     * Present where `before` or `after` is null: why that side has no value.
     */
    reason?: "absent" | "not-selected" | "not-evaluated" | "no-value";
  }[];
  /**
   * Present only when the norm's alignment differs.
   */
  alignment?: {
    /**
     * `aligned`, `partial` or `unaligned` at `base`, or null where the norm does not exist there.
     */
    from: string | null;
    /**
     * As `from`, at `head`.
     */
    to: string | null;
  };
}
/**
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_diff_applied".
 */
export interface IntersectDiffApplied {
  /**
   * `class/name` at `head`, or at `base` for a node that left.
   */
  node: string;
  /**
   * `class/name` at `base`, for a node that moved. Absent otherwise.
   */
  was?: string;
  /**
   * Why the norm did not apply to the node at the other commit.
   */
  reason: "absent" | "not-selected" | "not-evaluated";
}
/**
 * `intersect collate` only. One norm of the template, with a cell for every seat in the collation's order.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_collate_norm".
 */
export interface IntersectCollateNorm {
  norm: string;
  cells: IntersectCollateCell[];
}
/**
 * `intersect collate` only. What one norm says of one seat: `intersect run`'s norm row with `seat` where that row has `layer`, and `counts` added. A withheld cell carries `withheld` and nothing else, and an `unaligned` cell its alignment and nothing else: a norm not asked is never a zero.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_collate_cell".
 */
export interface IntersectCollateCell {
  seat: string;
  /**
   * `seat`: the seat could not be read. `rule`: the norm could not be evaluated for this seat. A failure names either. Absent on a cell that was evaluated or not asked.
   */
  withheld?: "seat" | "rule";
  /**
   * As a norm row's `alignment`, for this seat's maps.
   */
  alignment?: "aligned" | "partial" | "unaligned";
  /**
   * `partial` only: the seat's classes a predicate could not be put to, since the property it names has no binding there.
   */
  unasked?: string[];
  counts?: IntersectCollateCounts;
  /**
   * This seat's node ids, sorted. An id names one node only beside its `seat`.
   */
  applies_to?: string[];
  parameters?: IntersectParameter[];
  verdicts?: IntersectVerdict[];
  quantities?: IntersectQuantity[];
  /**
   * About this seat alone. No number is computed across seats.
   */
  summary?: IntersectSummary[];
  declined?: string;
}
/**
 * `intersect collate` only. What an evaluated cell counts, beside the names it counts.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_collate_counts".
 */
export interface IntersectCollateCounts {
  /**
   * The number of nodes in `applies_to`.
   */
  applies: number;
  /**
   * Where the norm has a `judges` module that obeyed the law: its verdicts of each kind. Absent otherwise.
   */
  satisfied?: number;
  violated?: number;
  undetermined?: number;
}
/**
 * `cohort` only. How one norm stands across the members.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "cohort_norm".
 */
export interface CohortNorm {
  norm: string;
  /**
   * The prelude document that states it, relative to `yidam/prelude/`.
   */
  document: string;
  /**
   * What is measured, in one line.
   */
  reads: string;
  held: number;
  lost: number;
  /**
   * Members whose prelude could not have produced the rule. Never counted in `lost`.
   */
  vintage: number;
  /**
   * Members the question could not be asked of.
   */
  unmeasurable: number;
  /**
   * Members git could not be asked about. Counted in no other field here.
   */
  unread: number;
}
/**
 * Something the binding leaves unanswered. A gap fails `intersect check` and not `intersect run`.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_gap".
 */
export interface IntersectGap {
  /**
   * Listed in this order (RFC-0079 §9).
   */
  kind:
    "unbound-term" | "unaligned-norm" | "missing-property" | "unbound-subject-class" | "empty-norm";
  /**
   * The layer's name.
   */
  layer: string;
  /**
   * The role term at issue, or null when the gap is not about one.
   */
  term: string | null;
  /**
   * The subject class at issue, or null when the gap is not about one.
   */
  subject_class: string | null;
  /**
   * The norms the gap affects, sorted.
   */
  norms: string[];
  /**
   * `missing-property` only: the selected nodes that carry no value for the property. Absent otherwise.
   */
  nodes?: string[];
}
/**
 * `intersect collate` only. RFC-0079's gap, in one seat's maps, with `seat` where that one has `layer`. A gap does not fail `intersect collate`, and fails `intersect check`.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_collate_gap".
 */
export interface IntersectCollateGap {
  seat: string;
  kind:
    "unbound-term" | "unaligned-norm" | "missing-property" | "unbound-subject-class" | "empty-norm";
  term: string | null;
  /**
   * The seat's class at issue, or null.
   */
  subject_class: string | null;
  norms: string[];
  /**
   * `missing-property` only.
   */
  nodes?: string[];
}
/**
 * `intersect diff` only. The gaps at each commit, joined: a gap is the same gap when its kind, layer, term and subject class are, and its node is the same node where it names one. An `empty-norm` or `unaligned-norm` gap is the same gap only when its norm is the same too, by name (RFC-0085 §6). Where that norm failed at either commit, its gap is in none of the three: the failure is under `failures`. Nor is a `missing-property` gap found at one commit only, where a norm in its `norms` failed at the other and no norm that did not fail there selects the node: that failure's `withheld` lists it.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_diff_gaps".
 */
export interface IntersectDiffGaps {
  /**
   * Gaps at `head` and not at `base`.
   */
  opened: IntersectDiffGap[];
  /**
   * Gaps at `base` and not at `head`.
   */
  closed: IntersectDiffGap[];
  carried: number;
}
/**
 * One gap at one commit. A `missing-property` gap is one row per node.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_diff_gap".
 */
export interface IntersectDiffGap {
  kind:
    "unbound-term" | "unaligned-norm" | "missing-property" | "unbound-subject-class" | "empty-norm";
  layer: string;
  term: string | null;
  /**
   * At `head`'s name where the class was renamed between the commits.
   */
  subject_class: string | null;
  /**
   * `missing-property` only: the node, at `head`, or at `base` if it left.
   */
  node?: string;
  /**
   * `class/name` at `base`, for a node that moved. Absent otherwise.
   */
  was?: string;
  /**
   * The norms the gap affects, at the commit the row is listed from. For `empty-norm` and `unaligned-norm`, the one norm the gap is about.
   */
  norms: string[];
}
/**
 * A norm that could not be evaluated: refused by the role's own check, or, translated, by the subject's; or a norm's `judges` module that failed, which gives no verdict on any node; or its `measures` script that failed, which gives no quantity (RFC-0079 §6 to §8). A failure fails both commands.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_norm_failure".
 */
export interface IntersectNormFailure {
  /**
   * The norm node's id in the rule corpus.
   */
  norm: string;
  /**
   * The query that was refused: the norm's `selects` as written, or its translation into the subject's terms. For a `judges` module or a `measures` script that failed, the file's path in the rule corpus.
   */
  query: string;
  /**
   * The query checker's refusal code, or a judge's or a measure's: `does-not-compile`, `wrong-package`, `denied-builtin`, `evaluation-failed`, `not-a-set`, `token-outside-selection`, `verdict-in-both`, `malformed-row`, `token-collision`, `test-failed` or `intersection-not-equivariant`.
   */
  code: string;
  message: string;
  /**
   * The rule that failed: `data.norm.violated` or `data.norm.satisfied`, or the path of the test that failed. Absent where no one rule did.
   */
  rule?: string;
  /**
   * `intersection-not-equivariant` only: the variation whose verdicts or quantities differed from the baseline's. `tokens`: a second seed. `order`: the second order. `unbound-nodes`: nodes of a class the binding does not bind, added beside every bound node.
   */
  variation?: "tokens" | "order" | "unbound-nodes";
  /**
   * `intersection-not-equivariant` only: the first node id, in the subject's own names, whose verdict or quantity differed, or `summary` where a measure's summary did.
   */
  row?: string;
}
/**
 * One `missing-property` gap in a failure's `withheld`, for one node. The shape is `intersect_diff_gap`'s, and no other kind is listed here.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_diff_withheld_gap".
 */
export interface IntersectDiffWithheldGap {
  kind: "missing-property";
  layer: string;
  /**
   * `class.property`, in the role's names.
   */
  term: string;
  /**
   * At `head`'s name where the class was renamed between the commits.
   */
  subject_class: string;
  /**
   * The node, at `head`, or at `base` if it left.
   */
  node: string;
  /**
   * `class/name` at `base`, for a node that moved. Absent otherwise.
   */
  was?: string;
  /**
   * The norms that found a gap of this term and class, at the commit it was found at.
   */
  norms: string[];
}
/**
 * `intersect collate` only. A seat that could not be read, code `seat-not-read`, whose every cell is withheld; or a norm that could not be evaluated for one seat, as `intersect run` reports it, whose one cell is withheld. Either fails the command.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_collate_failure".
 */
export interface IntersectCollateFailure {
  seat: string;
  /**
   * The norm whose cell is withheld. Absent where the whole seat was.
   */
  norm?: string;
  /**
   * As a run's failure's `query`. Absent where the whole seat was withheld.
   */
  query?: string;
  /**
   * `seat-not-read`, or a code a run's failure carries.
   */
  code: string;
  message: string;
  rule?: string;
  variation?: "tokens" | "order" | "unbound-nodes";
  row?: string;
}
/**
 * A subject node that norms of more than one layer select, with no `[[precedence]]` entry between them (RFC-0079 §10). Listed and not judged: whether the norms disagree is not something the binary can know. An overlap fails neither command.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_overlap".
 */
export interface IntersectOverlap {
  /**
   * The node id, in the subject's own names.
   */
  node: string;
  /**
   * The norms that select the node with no precedence between them and a norm of another layer, in the report's order.
   */
  norms: IntersectNormRef[];
}
/**
 * One norm of one layer.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_norm_ref".
 */
export interface IntersectNormRef {
  /**
   * The layer's name.
   */
  layer: string;
  /**
   * The norm's node id in the layer's corpus.
   */
  norm: string;
}
/**
 * One `violated` verdict that fails the run, because its binding sets `fail_on_violated` (RFC-0079, the fifth amendment).
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_violation".
 */
export interface IntersectViolation {
  /**
   * The layer's name.
   */
  layer: string;
  /**
   * The norm's node id in the layer's corpus.
   */
  norm: string;
  /**
   * The node it judged, in the subject's own names.
   */
  node: string;
}
/**
 * `migrate` only. One instance, and what the migration left in it.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "migrate_violation".
 */
export interface MigrateViolation {
  /**
   * Repository-relative path of the instance.
   */
  node: string;
  detail: string;
}
/**
 * `gather` only. What was committed, and where.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "gather_landed".
 */
export interface GatherLanded {
  branch: string;
  /**
   * Short shas, oldest first. Empty when `unchanged`.
   */
  commits: string[];
  /**
   * Repository-relative paths of the question nodes.
   */
  nodes: string[];
  /**
   * Repository-relative paths of the receipts, one for each peer that answered or said nothing.
   */
  receipts: string[];
  /**
   * The branch or HEAD already held exactly this, so nothing was written.
   */
  unchanged: boolean;
}
/**
 * One role in the repository's rule corpus, its norms checked against the role's own fixtures.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_role".
 */
export interface IntersectRole {
  /**
   * Always `.`: `intersect check` reads the roles of the corpus it runs in.
   */
  corpus: string;
  role: string;
  /**
   * The role's own description, from `role.toml`.
   */
  description: string;
  files: IntersectFile[];
  norms: {
    norm: string;
    /**
     * As `norms[].parameters`: what the norm's script is passed over each fixture.
     */
    parameters?: IntersectParameter[];
    fixtures: {
      /**
       * The fixture file's stem.
       */
      fixture: string;
      /**
       * Fixture node ids the norm selected, sorted.
       */
      applies_to: string[];
      /**
       * As `norms[].verdicts`, for the fixture.
       */
      verdicts?: IntersectVerdict[];
      /**
       * As `norms[].quantities`, for the fixture.
       */
      quantities?: IntersectQuantity[];
      /**
       * As `norms[].summary`, for the fixture.
       */
      summary?: IntersectSummary[];
      /**
       * As `norms[].declined`, for the fixture.
       */
      declined?: string;
    }[];
  }[];
  failures: IntersectRoleFailure[];
}
/**
 * One binding evaluated: the shape `intersect run` emits at the top level, and each item of `intersect check`'s `intersections`.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_run".
 */
export interface IntersectRun {
  /**
   * The binding's name: `.yidam/intersections/<name>.toml`.
   */
  intersection: string;
  subject: IntersectSubject;
  layers: IntersectLayer[];
  norms: IntersectNorm[];
  gaps: IntersectGap[];
  failures: IntersectFailure[];
  overlaps: IntersectOverlap[];
}
/**
 * The corpus the binding reads, and the version it was read at.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_subject".
 */
export interface IntersectSubject {
  /**
   * `.` for the repository's own corpus, otherwise the dependency's name.
   */
  corpus: string;
  /**
   * `local` for the repository's own corpus, `unpinned` for a path dependency or for a fetched one with no lock entry, otherwise the locked commit or sha256.
   */
  pin: string;
}
/**
 * One collation evaluated: the shape `intersect collate` emits at the top level, and each item of `intersect check`'s `collations`.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "intersect_collation".
 */
export interface IntersectCollation {
  collation: string;
  template: IntersectCollateTemplate;
  seats: IntersectCollateSeat[];
  norms: IntersectCollateNorm[];
  gaps: IntersectCollateGap[];
  failures: IntersectCollateFailure[];
}
/**
 * Links from the artifact into `.yidam/`.
 */
export interface CouplingLinks {
  /**
   * Every relative markdown link read in this direction.
   */
  total: number;
  /**
   * The ones whose target is not on disk. Each is also a `lint` finding: `broken-object-link` for artifact → corpus, `broken-prose-link` for corpus → artifact. A consumer that wants the locations reads `lint`, not this count.
   */
  dead: number;
}
/**
 * Links from corpus records into the artifact.
 */
export interface CouplingLinks1 {
  /**
   * Every relative markdown link read in this direction.
   */
  total: number;
  /**
   * The ones whose target is not on disk. Each is also a `lint` finding: `broken-object-link` for artifact → corpus, `broken-prose-link` for corpus → artifact. A consumer that wants the locations reads `lint`, not this count.
   */
  dead: number;
}
/**
 * Instance nodes under `.yidam/corpus/`.
 */
export interface CouplingReach {
  /**
   * Records of this kind the corpus holds.
   */
  total: number;
  /**
   * Records the artifact links to at least once.
   */
  cited: number;
  /**
   * Records that link into the artifact at least once.
   */
  citing: number;
  /**
   * Records nothing in the artifact links to, repository-relative and sorted. Where to look, NOT a list of defects: most records have no reason to be cited by code, and a consumer MUST NOT count these as findings.
   */
  uncited: string[];
}
/**
 * Decision records under `.yidam/decisions/`.
 */
export interface CouplingReach1 {
  /**
   * Records of this kind the corpus holds.
   */
  total: number;
  /**
   * Records the artifact links to at least once.
   */
  cited: number;
  /**
   * Records that link into the artifact at least once.
   */
  citing: number;
  /**
   * Records nothing in the artifact links to, repository-relative and sorted. Where to look, NOT a list of defects: most records have no reason to be cited by code, and a consumer MUST NOT count these as findings.
   */
  uncited: string[];
}
/**
 * Catalog entries under `.yidam/catalog/`.
 */
export interface CouplingReach2 {
  /**
   * Records of this kind the corpus holds.
   */
  total: number;
  /**
   * Records the artifact links to at least once.
   */
  cited: number;
  /**
   * Records that link into the artifact at least once.
   */
  citing: number;
  /**
   * Records nothing in the artifact links to, repository-relative and sorted. Where to look, NOT a list of defects: most records have no reason to be cited by code, and a consumer MUST NOT count these as findings.
   */
  uncited: string[];
}
/**
 * `migrate` only. The decision record a class change belongs to.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "migrate_decision".
 */
export interface MigrateDecision {
  id: string;
  /**
   * Repository-relative.
   */
  file: string;
  /**
   * Whether this migration writes it. False for one that already exists.
   */
  drafted: boolean;
}
/**
 * `bench` only. What a corpus can show, whatever the arms did.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "bench_shape".
 */
export interface BenchShape {
  nodes: number;
  classes: number;
  smallest_class: string;
  smallest_class_size: number;
  /**
   * `nodes` over `smallest_class_size`: the most a class predicate alone could narrow this corpus.
   */
  narrowing_ceiling: number;
  /**
   * Whether that ceiling reaches the low end of the range the paper claims.
   */
  ceiling_reaches_claim: boolean;
}
/**
 * A note about a query step that ran anyway.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "query_diagnostic".
 */
export interface QueryDiagnostic {
  /**
   * `warn`: something is probably wrong and the step ran anyway. `info`: something was decided that the caller could not otherwise see. An error is not a diagnostic; it is `rejected`.
   */
  level: "warn" | "info";
  /**
   * The step it is about, zero-based.
   */
  step: number;
  /**
   * The diagnostic's stable identifier, such as `narrowed` or `undeclared-relationship`. A plain string for the reason `rejected.code` is one: `mcp/tools.json` freezes that vocabulary.
   */
  code: string;
  message: string;
}
/**
 * What a query cost the binary that ran it.
 */
export interface QueryCost {
  /**
   * The length of the path asked for.
   */
  steps: number;
  edges_walked: number;
  /**
   * Nodes the walk evaluated, and not the ones it loaded.
   */
  nodes_read: number;
  /**
   * The serialized length of the rows, so the cost of the answer and not of the walk.
   */
  chars: number;
  /**
   * `chars` over 4.
   */
  tokens: number;
  /**
   * How many nodes the corpora asked hold.
   */
  corpus_nodes: number;
}
/**
 * `query` only. One step of the path, parsed.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "query_step".
 */
export interface QueryStep {
  /**
   * As written, `*` included.
   */
  class: string;
  /**
   * The text after `~`, or null.
   */
  anchor: string | null;
  /**
   * Each predicate, spelled back.
   */
  predicates: string[];
  /**
   * The classes the step may match, once `*` has been narrowed.
   */
  classes: string[];
  /**
   * The hop that leaves this step, or null on the last.
   */
  hop: {
    relationship: string;
    direction: "out" | "in";
  } | null;
}
/**
 * `run` only. One step of the plan, and what was done about it.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "run_step".
 */
export interface RunStep {
  /**
   * The capability's name in `.yidam/capabilities.toml`.
   */
  step: string;
  /**
   * The capability's kind. `connector` and `featurizer` are kinds a manifest may declare and this binary does not invoke: a plan that holds one is refused before any step is reported, so no row has them.
   */
  kind: "calculator";
  /**
   * The verb its commits lead with.
   */
  verb: string;
  /**
   * Where its commits go, decided by its verb: the invoking branch, or `propose/<head>`.
   */
  route: "branch" | "proposal";
  /**
   * The steps it declares it waits for.
   */
  after: string[];
  /**
   * Whether its committed result stands. `unknown` only under `--dry-run`, for a step whose inputs an earlier step would write.
   */
  freshness: "fresh" | "stale" | "unknown";
  /**
   * Why it has that freshness.
   */
  because: string;
  /**
   * `planned` only under `--dry-run`.
   */
  outcome: "ran" | "skipped" | "planned";
  /**
   * The commit its inputs were read from. Null for a step `--dry-run` could not give a tree.
   */
  input_commit: string | null;
  /**
   * How many files its `reads` resolved to.
   */
  inputs: number;
  /**
   * What it produced, as repository-relative paths.
   */
  outputs: string[];
  /**
   * Repository-relative path of its receipt.
   */
  receipt: string;
  /**
   * The commit it landed, or null when it changed nothing.
   */
  committed: {
    /**
     * The ref that moved.
     */
    branch: string;
    commit: string;
    subject: string;
  } | null;
  /**
   * The note written in place of a commit, where it reproduced its committed receipt (RFC-0052). Null otherwise.
   */
  noted: {
    /**
     * Always `refs/notes/yidam-runs`.
     */
    notes_ref: string;
    /**
     * The receipt the note is on, abbreviated.
     */
    receipt_blob: string;
    /**
     * The notes commit, abbreviated.
     */
    commit: string;
  } | null;
  /**
   * Whether it ran and produced the bytes already committed.
   */
  unchanged_outputs: boolean;
  /**
   * What the step wrote on stderr, or null.
   */
  step_stderr: string | null;
}
/**
 * One matched node, holding the fields `--select` named: `node`, `class` and `label` unless it named others. A field the node does not have is null.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "query_row".
 */
export interface QueryRow {
  /**
   * The node's id, corpus-relative. Qualified as `<package>::<id>` when a dependency holds it.
   */
  node?: string;
  /**
   * Null for this repository's own node, and the package's name for a dependency's. On every row, whatever was selected.
   */
  origin: string | null;
  class?: string;
  label?: string | null;
  description?: string | null;
  /**
   * The node's file, whole, as of the commit the query read.
   */
  body?: string;
  /**
   * `properties.<name>`, for each property selected. Scalars are one string, a list of them joined with `, `. A value that holds a mapping, such as a `quotation`, is carried as written.
   */
  [k: string]:
    | string
    | (
        | string
        | number
        | boolean
        | unknown[]
        | {
            /**
             * A key of the corpus's own.
             */
            [k: string]: string | number | boolean | unknown[] | {} | null;
          }
        | null
      )[]
    | {
        /**
         * A key of the corpus's own.
         */
        [k: string]: string | number | boolean | unknown[] | {} | null;
      }
    | null
    | undefined;
}
/**
 * `query --between` only. The answer at one commit.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "query_series_row".
 */
export interface QuerySeriesRow {
  commit: string;
  /**
   * The committer's date, ISO-8601.
   */
  date: string;
  /**
   * Why the query could not run at this commit, or null when it ran. The shape of `rejected` at the top of the report.
   */
  rejected: {
    step: number | null;
    code: string;
    message: string;
  } | null;
  diagnostics: QueryDiagnostic[];
  results: QueryRow[];
  matched: number;
  returned: number;
  cost: QueryCost1;
  /**
   * As `unschematised` at the top of a `query` report, for this commit.
   */
  unschematised: boolean;
  /**
   * Whether the matched set differs from the row before. Read from the whole set, so one node lost and another gained is a change.
   */
  changed: boolean;
}
/**
 * What a query cost the binary that ran it.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "query_cost".
 */
export interface QueryCost1 {
  /**
   * The length of the path asked for.
   */
  steps: number;
  edges_walked: number;
  /**
   * Nodes the walk evaluated, and not the ones it loaded.
   */
  nodes_read: number;
  /**
   * The serialized length of the rows, so the cost of the answer and not of the walk.
   */
  chars: number;
  /**
   * `chars` over 4.
   */
  tokens: number;
  /**
   * How many nodes the corpora asked hold.
   */
  corpus_nodes: number;
}
/**
 * `pack` only. What the pack cost, and what it was allowed to.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "pack_budget".
 */
export interface PackBudget {
  /**
   * What was asked for. Null when the pack was unbounded.
   */
  tokens: number | null;
  /**
   * What the pack runs to.
   */
  used: number;
  chars: number;
  /**
   * How both figures were computed.
   */
  basis: string;
  /**
   * True when `used` exceeds `tokens`, which happens only where the budget cannot hold the pack's own account of what it left out.
   */
  over_budget: boolean;
}
/**
 * `bench` only. One arm's result, on one goal or as the mean of a size.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "bench_arm".
 */
export interface BenchArm {
  /**
   * The arm's name: `flat`, `full-scan`, `focused-scan` or `anchored`.
   */
  arm: string;
  ran: boolean;
  /**
   * Why the arm did not run, or null when it did.
   */
  unavailable_reason: string | null;
  /**
   * Node ids it returned, in rank order, capped. `candidates` is never capped.
   */
  returned: string[];
  /**
   * The expected nodes among them.
   */
  hits: string[];
  /**
   * How many nodes the agent had to consider: precision's denominator.
   */
  candidates: number | null;
  precision: number | null;
  recall: number | null;
  /**
   * Nodes an agent would have to read to use the answer.
   */
  nodes_read: number | null;
  /**
   * Those nodes' text, at 4 characters to a token.
   */
  tokens: number | null;
  /**
   * Nodes the engine touched to find the answer. Null for an arm where that is what the agent read.
   */
  traversal_nodes_read: number | null;
}
/**
 * `bench` only. The means over the goals. A mean is null where its arm ran on none.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "bench_summary".
 */
export interface BenchSummary {
  /**
   * Goals both arms could express, which carry the comparison.
   */
  compared: number;
  /**
   * Goals one arm could not express.
   */
  reported_only: number;
  /**
   * Goals that were not registered beforehand. Counted, and not left out of the means.
   */
  added_after: number;
  flat_mean_precision: number | null;
  flat_mean_recall: number | null;
  full_scan_mean_precision: number | null;
  full_scan_mean_recall: number | null;
  anchored_mean_precision: number | null;
  anchored_mean_recall: number | null;
  /**
   * The negative goals, which are in none of the means. Null when the goal set has none.
   */
  negative: {
    goals: number;
    anchored_passed: number;
    flat_passed: number;
    /**
     * Goals where the flat arm had no verdict.
     */
    flat_not_applicable: number;
  } | null;
}
/**
 * `gather` only. One peer, and how asking it went.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "gather_peer_outcome".
 */
export interface GatherPeerOutcome {
  package: string;
  outcome: GatherOutcome;
  /**
   * Why, where the outcome does not say it all.
   */
  reason?: string;
  matched: number;
  cited: number;
  /**
   * Matched nodes whose answer could not be quoted word for word, and so were not cited.
   */
  unquotable: string[];
}
/**
 * One citation into a peer, in RFC-0019's shape. It has no tag: a peer's standing is the peer's to record.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "gather_cite".
 */
export interface GatherCite {
  package: string;
  node: string;
  /**
   * The commit the peer's bundle was built from.
   */
  commit: string;
  /**
   * The words quoted from the node.
   */
  span: string;
}
/**
 * `cluster pin`, and `next` in `cluster land`. The corpus a step reads: a branch, its tip, and where the bytes are.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "cluster_pin".
 */
export interface ClusterPin {
  /**
   * The version of this record, which is not the envelope's `format_version`.
   */
  format_version: number;
  branch: string;
  /**
   * The branch's tip.
   */
  sha: string;
  /**
   * The vault digest of a git bundle whose `refs/heads/<branch>` is `sha`.
   */
  bundle: string;
}
/**
 * `cluster step` and `cluster gather`. What a pod built, for the lander.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "cluster_step".
 */
export interface ClusterStep {
  /**
   * The version of this record, which is not the envelope's `format_version`.
   */
  format_version: number;
  step: string;
  /**
   * `ran`: it built a commit. `fresh`: its committed receipt matches the input state, so it was not invoked, which only `cluster step` says. `unchanged`: it ran and built the tree already there.
   */
  outcome: ("ran" | "fresh" | "unchanged") | ("ran" | "unchanged");
  /**
   * The commit built. Null unless `outcome` is `ran`.
   */
  sha: string | null;
  class: CommitKind | "epistemic";
  verb: string;
  /**
   * Where the receipt is in that commit's tree.
   */
  receipt: string;
  /**
   * The pinned commit it ran against, which is the commit's parent.
   */
  input: string;
  /**
   * The vault digest of a bundle that carries the commit. Null unless `outcome` is `ran`.
   */
  bundle: string | null;
}
/**
 * `cluster step --seat` only. One seat of a collation, read on its own.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "cluster_column".
 */
export interface ClusterColumn {
  /**
   * The version of this record, which is not the envelope's `format_version`.
   */
  format_version: number;
  /**
   * `intersect/<collation>`.
   */
  step: string;
  seat: string;
  /**
   * The pinned commit the seat was read at.
   */
  input: string;
  /**
   * The vault digest of the seat's column.
   */
  column: string;
}
/**
 * `cluster land` only. What moved, and the pin the next step reads.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "cluster_landing".
 */
export interface ClusterLanding {
  /**
   * The version of this record, which is not the envelope's `format_version`.
   */
  format_version: number;
  step: string;
  /**
   * The commit that landed: the step's, or its copy on the moved tip. Null when nothing did.
   */
  landed: string | null;
  /**
   * The ref it landed on: the branch for an operational commit, `propose/<input>` for an epistemic one. Null when nothing landed.
   */
  target: string | null;
  class: CommitKind;
  /**
   * Whether the ref had moved, so the commit was rebuilt on its tip.
   */
  reparented: boolean;
  /**
   * How many tries the ref write took.
   */
  attempts: number;
  next: ClusterPin;
}
/**
 * `cluster land --drafts` only. What became of each draft a server left in the vault.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "cluster_sweep".
 */
export interface ClusterSweep {
  /**
   * The version of this record, which is not the envelope's `format_version`.
   */
  format_version: number;
  /**
   * Drafts decided.
   */
  settled: {
    /**
     * The version of this record, which is not the envelope's `format_version`.
     */
    format_version: number;
    /**
     * The draft's id.
     */
    draft: string;
    outcome: "landed" | "refused";
    /**
     * The branch it stands on. Null where it was refused.
     */
    target: string | null;
    commit: string | null;
    /**
     * Why it was refused. Null where it landed.
     */
    reason: string | null;
  }[];
  /**
   * Drafts nothing was decided about.
   */
  left: {
    draft: string;
    because: string;
    /**
     * Whether something failed, as opposed to the draft waiting its turn.
     */
    fault: boolean;
  }[];
  /**
   * What stopped the whole sweep, or null.
   */
  fault: string | null;
}
/**
 * `cluster admit` only. Whether a run may start, and what decided it.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "cluster_admission".
 */
export interface ClusterAdmission {
  /**
   * The version of this record, which is not the envelope's `format_version`.
   */
  format_version: number;
  admitted: boolean;
  because: string;
  /**
   * `due` clocks past their interval, by id.
   */
  owed: string[];
  /**
   * Steps whose committed receipt does not match the input state.
   */
  stale: string[];
  open_proposals: number;
  /**
   * `[cluster] max_open_proposals`, or null where the corpus sets none.
   */
  max_open_proposals: number | null;
}
/**
 * `cluster survey` only. Who a gather will ask, and in what words.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "cluster_survey".
 */
export interface ClusterSurvey {
  /**
   * The version of this record, which is not the envelope's `format_version`.
   */
  format_version: number;
  gather: string;
  /**
   * The pinned commit the plan was read from.
   */
  input: string;
  /**
   * The vault digest of the pin's bundle.
   */
  bundle: string;
  /**
   * How many entries `asks` holds.
   */
  asking: number;
  /**
   * One for each peer to ask.
   */
  asks: {
    gather: string;
    peer: string;
    /**
     * The commit every citation into the peer carries.
     */
    pin: string;
    /**
     * Where the peer's bundle is, and what it must hash to. Absent for a peer with no lock entry.
     */
    lock?: {
      url: string;
      sha256: string;
    };
    /**
     * The query, in the peer's own names.
     */
    query: string;
    /**
     * The class it lands on.
     */
    class: string;
    /**
     * The property its answer is read from.
     */
    answer: string;
    /**
     * The property its key is read from. Absent where the gather names none.
     */
    key?: string;
    /**
     * More queries for the same peer, where a class of the query maps to several of the peer's. Absent when there are none.
     */
    also?: {
      /**
       * The query, in the peer's own names.
       */
      query: string;
      /**
       * The class it lands on.
       */
      class: string;
      /**
       * The property its answer is read from.
       */
      answer: string;
      /**
       * The property its key is read from. Absent where the gather names none.
       */
      key?: string;
    }[];
  }[];
  /**
   * Peers decided without asking.
   */
  peers: ClusterSurveyPeer[];
}
/**
 * `cluster survey` only. One peer the plan does not ask, and why.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "cluster_survey_peer".
 */
export interface ClusterSurveyPeer {
  package: string;
  /**
   * As `gather` says it of a peer it does not ask. `cluster ask` says how each of the rest went.
   */
  outcome: "unaligned" | "refused" | "missing" | "undeclared";
  /**
   * Why, where the outcome does not say it all.
   */
  reason?: string;
  matched: number;
  cited: number;
  /**
   * Matched nodes whose answer could not be quoted word for word, and so were not cited.
   */
  unquotable: string[];
}
/**
 * `cluster ask` only. How asking one peer went.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "cluster_answer".
 */
export interface ClusterAnswer {
  /**
   * The version of this record, which is not the envelope's `format_version`.
   */
  format_version: number;
  gather: string;
  peer: string;
  /**
   * As `gather` says it of a peer it asks. A peer that is missing or not named is never handed to an asker: `cluster survey` says so.
   */
  outcome: "answered" | "empty" | "unaligned" | "refused";
  /**
   * The vault digest of the full record, which `cluster gather` reads.
   */
  record: string;
  /**
   * Where the peer's bundle came from. Absent when the ask was refused before one was needed.
   */
  source?: "vault" | "fetched";
}
/**
 * Links counted in one direction across the boundary between a corpus and the artifact `[object] paths` declares.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "coupling_links".
 */
export interface CouplingLinks2 {
  /**
   * Every relative markdown link read in this direction.
   */
  total: number;
  /**
   * The ones whose target is not on disk. Each is also a `lint` finding: `broken-object-link` for artifact → corpus, `broken-prose-link` for corpus → artifact. A consumer that wants the locations reads `lint`, not this count.
   */
  dead: number;
}
/**
 * How far one kind of corpus record reaches across the boundary.
 *
 * This interface was referenced by `YidamReportEnvelope`'s JSON-Schema
 * via the `definition` "coupling_reach".
 */
export interface CouplingReach3 {
  /**
   * Records of this kind the corpus holds.
   */
  total: number;
  /**
   * Records the artifact links to at least once.
   */
  cited: number;
  /**
   * Records that link into the artifact at least once.
   */
  citing: number;
  /**
   * Records nothing in the artifact links to, repository-relative and sorted. Where to look, NOT a list of defects: most records have no reason to be cited by code, and a consumer MUST NOT count these as findings.
   */
  uncited: string[];
}
