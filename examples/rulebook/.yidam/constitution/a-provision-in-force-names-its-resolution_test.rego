# The cases for the rule beside this file. `yidam lint` runs them from the genesis commit.
package constitution.a_provision_in_force_names_its_resolution_test

import data.constitution.a_provision_in_force_names_its_resolution as article

motion := {"file": "resolution/m.yml", "class": "resolution", "properties": {}, "links": []}

provision(properties, links) := {
	"file": "provision/p.yml",
	"class": "provision",
	"properties": properties,
	"links": links,
}

adoption := [{"relationship": "adopted-by", "to": "resolution/m.yml"}]

test_in_force_and_adopted_passes if {
	count(article.deny) == 0 with input as {"nodes": [motion, provision({}, adoption)]}
}

test_in_force_and_not_adopted_is_refused if {
	some msg in article.deny with input as {"nodes": [motion, provision({}, [])]}
	contains(msg, "provision/p.yml is in force")
}

test_a_replaced_wording_is_not_asked if {
	count(article.deny) == 0 with input as {"nodes": [provision({"in_force_until": "2025-05-13"}, [])]}
}

test_another_link_to_the_motion_is_not_adoption if {
	links := [{"relationship": "raises", "to": "resolution/m.yml"}]
	count(article.deny) == 1 with input as {"nodes": [motion, provision({}, links)]}
}
