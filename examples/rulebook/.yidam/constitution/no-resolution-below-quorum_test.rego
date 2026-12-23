# The cases for the rule beside this file. `yidam lint` runs them from the genesis commit.
package constitution.no_resolution_below_quorum_test

import data.constitution.no_resolution_below_quorum as article

electors := [{"name": "a"}, {"name": "b"}, {"name": "c"}]

record(tips) := {"sangha": {
	"electors": electors,
	"resolutions": [{"file": "resolutions/r.md", "tips": tips}],
}}

test_two_of_three_seats_pass if {
	count(article.deny) == 0 with input as record(["ma/a@1", "ma/b@2"])
}

test_one_of_three_seats_is_refused if {
	some msg in article.deny with input as record(["ma/a@1"])
	contains(msg, "reads 1 of 3 registered seat(s)")
}

test_two_tips_of_one_seat_are_one_seat if {
	count(article.deny) == 1 with input as record(["ma/a@1", "ma/a@2"])
}

test_no_tips_is_refused if {
	count(article.deny) == 1 with input as record([])
}
