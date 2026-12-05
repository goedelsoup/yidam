package norm

import rego.v1

# The owners that hold an asset. An asset is held by the owner whose `holds` link names it.
holders(asset) := {o.id |
	some o in input.nodes
	o.class == "owner"
	some l in o.links
	l.relationship == "holds"
	l.to == asset
}

satisfied contains id if {
	some id in input.selected
	count(holders(id)) == 1
}

violated contains id if {
	some id in input.selected
	count(holders(id)) != 1
}
