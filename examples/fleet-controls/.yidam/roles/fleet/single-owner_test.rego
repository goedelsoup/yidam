package norm_test

import rego.v1

fleet := {
	"selected": ["a1", "a2", "a3"],
	"nodes": [
		{"id": "a1", "class": "asset", "properties": {}, "links": []},
		{"id": "a2", "class": "asset", "properties": {}, "links": []},
		{"id": "a3", "class": "asset", "properties": {}, "links": []},
		{"id": "o1", "class": "owner", "properties": {}, "links": [
			{"relationship": "holds", "to": "a1"},
			{"relationship": "holds", "to": "a3"},
		]},
		{"id": "o2", "class": "owner", "properties": {}, "links": [{"relationship": "holds", "to": "a3"}]},
	],
}

test_an_asset_with_one_holder_is_satisfied if {
	"a1" in data.norm.satisfied with input as fleet
}

test_an_asset_nobody_holds_is_violated if {
	"a2" in data.norm.violated with input as fleet
}

test_an_asset_two_owners_hold_is_violated if {
	"a3" in data.norm.violated with input as fleet
}
