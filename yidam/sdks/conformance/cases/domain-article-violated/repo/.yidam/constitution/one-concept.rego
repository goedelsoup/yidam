package constitution.one_concept

concepts := [n | some n in input.nodes; n.class == "concept"]

deny contains sprintf("the corpus holds %d concepts, and this article allows one", [count(concepts)]) if count(concepts) > 1
