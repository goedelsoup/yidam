package constitution.violated_test

import data.constitution.violated

test_two_concepts_are_denied if {
	count(violated.deny) == 1 with input as {"nodes": [{"class": "concept"}, {"class": "concept"}]}
}

test_one_concept_is_allowed if {
	count(violated.deny) == 0 with input as {"nodes": [{"class": "concept"}]}
}
