package constitution.unproven

deny contains "a concept named orphan stands alone" if {
	some n in input.nodes
	n.id == "orphan"
}
