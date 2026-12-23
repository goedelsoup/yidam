# A provision in force names the resolution that adopted it.
#
# The rule for the article beside it, sealed by the genesis commit: `yidam lint` reads this
# file as that commit holds it. Each entry of `input.nodes` has a `file`, a `class`, its
# `properties` and its `links`, and a link's `to` is the `file` of the node it reaches.
package constitution.a_provision_in_force_names_its_resolution

deny contains msg if {
	some p in input.nodes
	p.class == "provision"
	not p.properties.in_force_until
	not adopted(p)
	msg := sprintf("%s is in force and names no resolution that adopted it", [p.file])
}

adopted(p) if {
	some l in p.links
	l.relationship == "adopted-by"
	some r in input.nodes
	r.class == "resolution"
	r.file == l.to
}
