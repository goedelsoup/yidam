### `[[precedence]]` marks a quantity as it marks a verdict

A binding's `[[precedence]]` now reaches quantities too ([RFC-0087](rfcs/0087-a-formula-reads-its-parameters-from-its-norm.md)).
Where both sides measure one node, the `over` side's quantity rows there gain `preempted_by`.
Matching is by node, not by quantity name. A verdict marks no quantity, and a quantity no verdict.

No row is removed and no value changes.
A binding with precedence between two measured layers gains the field in its report and its landed record.
A consumer that compares reports byte for byte sees it, and a landed record lands once more.
