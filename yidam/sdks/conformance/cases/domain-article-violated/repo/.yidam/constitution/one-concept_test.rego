package constitution.one_concept_test

import data.constitution.one_concept

test_two_concepts_are_refused if {
	count(one_concept.deny) > 0 with input as {"nodes": [{"file": "a.yml", "class": "concept"}, {"file": "b.yml", "class": "concept"}]}
}

test_one_concept_is_allowed if {
	count(one_concept.deny) == 0 with input as {"nodes": [{"file": "a.yml", "class": "concept"}]}
}
