# No resolution concludes below quorum.
#
# The rule for the article beside it, sealed by the genesis commit: `yidam lint` reads this
# file as that commit holds it. `input.sangha` is `yidam sangha --format json`.
#
# A quorum is more than half the registered seats. Seats are counted and not tips, so a record
# naming two commits of one branch has read one seat.
package constitution.no_resolution_below_quorum

deny contains msg if {
	some r in input.sangha.resolutions
	seats := {split(tip, "@")[0] | some tip in r.tips}
	registered := count(input.sangha.electors)
	2 * count(seats) <= registered
	msg := sprintf(
		"%s reads %d of %d registered seat(s), and a quorum is more than half",
		[r.file, count(seats), registered],
	)
}
